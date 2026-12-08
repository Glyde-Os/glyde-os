//! wlr-screencopy: other programs may take a picture of the screen. Screenshot tools (grim)
//! use it, and so does hyprlock (for its background). The picture is drawn off-screen from the
//! same elements as the screen, so while the screen is locked it shows only the lock.

use std::sync::atomic::{AtomicBool, Ordering};

use smithay::{
    reexports::{
        wayland_protocols_wlr::screencopy::v1::server::{
            zwlr_screencopy_frame_v1::{self, Flags, ZwlrScreencopyFrameV1},
            zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
        },
        wayland_server::{
            protocol::{wl_buffer::WlBuffer, wl_shm},
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
        },
    },
    utils::{Logical, Rectangle},
    wayland::shm::with_buffer_contents_mut,
};

use crate::Desk;

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<Desk, ZwlrScreencopyManagerV1, _>(3, ());
}

pub struct FrameData {
    region: Rectangle<i32, Logical>,
    cursor: bool,
    used: AtomicBool,
}

impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for Desk {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        manager: New<ZwlrScreencopyManagerV1>,
        _: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(manager, ());
    }

    /// Sandboxed apps (Flatpak) never see it: no pictures of the screen behind your back.
    fn can_view(client: Client, _: &()) -> bool {
        crate::state::trusted(&client)
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for Desk {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        _: &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        // the picture is in pixels; a region is asked for in logical units
        let screen = Rectangle::from_size((state.pixels.w, state.pixels.h).into());
        let (frame, cursor, region) = match request {
            zwlr_screencopy_manager_v1::Request::CaptureOutput { frame, overlay_cursor, .. } => {
                (frame, overlay_cursor != 0, screen)
            }
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion { frame, overlay_cursor, x, y, width, height, .. } => {
                let r = state.px().rect(Rectangle::new((x, y).into(), (width, height).into()));
                (frame, overlay_cursor != 0, r.intersection(screen).unwrap_or_default())
            }
            _ => return,
        };
        let frame = data_init.init(frame, FrameData { region, cursor, used: AtomicBool::new(false) });
        if region.size.w <= 0 || region.size.h <= 0 {
            frame.failed();
            return;
        }
        let (w, h) = (region.size.w as u32, region.size.h as u32);
        frame.buffer(wl_shm::Format::Xrgb8888, w, h, w * 4);
        if frame.version() >= 3 {
            frame.buffer_done();
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, FrameData> for Desk {
    fn request(
        state: &mut Self,
        _: &Client,
        frame: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        data: &FrameData,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let (buffer, damage) = match request {
            zwlr_screencopy_frame_v1::Request::Copy { buffer } => (buffer, false),
            zwlr_screencopy_frame_v1::Request::CopyWithDamage { buffer } => (buffer, true),
            _ => return,
        };
        if data.used.swap(true, Ordering::SeqCst) {
            frame.post_error(zwlr_screencopy_frame_v1::Error::AlreadyUsed, "frame already used");
            return;
        }
        match state.copy_screen(&buffer, data.region, data.cursor) {
            Ok(()) => {
                frame.flags(Flags::empty());
                if damage {
                    frame.damage(0, 0, data.region.size.w as u32, data.region.size.h as u32);
                }
                let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
                // Safety: a valid timespec to fill
                unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
                let secs = ts.tv_sec as u64;
                frame.ready((secs >> 32) as u32, secs as u32, ts.tv_nsec as u32);
            }
            Err(e) => {
                tracing::info!("screencopy: {e}");
                frame.failed();
            }
        }
    }
}

impl Desk {
    fn copy_screen(&mut self, buffer: &WlBuffer, region: Rectangle<i32, Logical>, cursor: bool) -> Result<(), String> {
        let mut elements = self.build_elements().ok_or("no renderer")?;
        if cursor && self.draw_cursor && !self.touch.last {
            if let Some(c) = self.cursor_element() {
                elements.insert(0, c);
            }
        }
        let size = (self.pixels.w, self.pixels.h).into();
        let backend = self.backend.as_mut().ok_or("no renderer")?;
        let rgba = crate::shot::capture(backend.renderer(), &elements, size, region).map_err(|e| e.to_string())?;
        let (w, h) = (region.size.w as usize, region.size.h as usize);
        with_buffer_contents_mut(buffer, |ptr, len, info| {
            if info.width as usize != w || info.height as usize != h || info.stride < (w * 4) as i32 {
                return Err("buffer has the wrong size".to_string());
            }
            if !matches!(info.format, wl_shm::Format::Xrgb8888 | wl_shm::Format::Argb8888) {
                return Err("buffer has the wrong format".to_string());
            }
            let stride = info.stride as usize;
            let offset = info.offset as usize;
            if offset + stride * h > len || rgba.len() < w * h * 4 {
                return Err("buffer too small".to_string());
            }
            // Safety: the pool is mapped for `len` bytes, and we stay inside it
            let out = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
            for y in 0..h {
                let row = &mut out[offset + y * stride..offset + y * stride + w * 4];
                for (x, px) in row.chunks_exact_mut(4).enumerate() {
                    let i = (y * w + x) * 4;
                    // RGBA bytes in, BGRX (wl_shm XRGB8888, little-endian) out
                    px[0] = rgba[i + 2];
                    px[1] = rgba[i + 1];
                    px[2] = rgba[i];
                    px[3] = 255;
                }
            }
            Ok(())
        })
        .map_err(|e| format!("not a shared-memory buffer: {e:?}"))?
    }
}
