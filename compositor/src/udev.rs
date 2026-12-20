//! The real session: Glyde owns the screen, keyboard and mouse (chosen at the login
//! screen, or started from a text console). The login session (libseat) hands out the devices;
//! the first GPU drives the screens (one of them leads, others show the same picture); libinput reads keyboards, mice, touchpads.
//! Ctrl+Alt+F1..F12 switch to the text consoles, as everywhere on Linux.

use std::os::unix::fs::MetadataExt;

use smithay::{
    backend::{
        allocator::{
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
            Fourcc,
        },
        drm::{
            compositor::{DrmCompositor, FrameFlags},
            exporter::gbm::GbmFramebufferExporter,
            DrmDevice, DrmDeviceFd, DrmEvent, DrmNode, NodeType,
        },
        egl::{EGLContext, EGLDisplay},
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            element::utils::{Relocate, RelocateRenderElement, RescaleRenderElement},
            gles::GlesRenderer,
            ImportDma,
        },
        session::{libseat::LibSeatSession, Event as SessionEvent, Session},
        udev::{all_gpus, primary_gpu, UdevBackend, UdevEvent},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::EventLoop,
        drm::control::{connector, crtc, Device as ControlDevice, ModeTypeFlags},
        input::Libinput,
        rustix::fs::OFlags,
    },
    utils::{DeviceFd, Physical, Point, Size, Transform},
    wayland::dmabuf::DmabufFeedbackBuilder,
};

use crate::Desk;

pub type Compositor =
    DrmCompositor<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;

pub struct Udev {
    pub session: LibSeatSession,
    pub renderer: GlesRenderer,
    drm: DrmDevice,
    fd: DrmDeviceFd,
    gbm: GbmDevice<DrmDeviceFd>,
    render_node: Option<DrmNode>,
    /// the first leads: the desktop has its size and pace
    heads: Vec<Head>,
    libinput: Libinput,
    /// the screen is switched off (quiet for a while); the next key or touch wakes it
    pub screen_off: bool,
}

type DrmMode = smithay::reexports::drm::control::Mode;

/// A screen being drawn to.
struct Head {
    conn: connector::Handle,
    crtc: crtc::Handle,
    mode: DrmMode,
    compositor: Compositor,
    /// its size as the drawing knows it
    _output: Output,
    /// a frame is on its way to the screen: wait for its VBlank before drawing the next
    flip_pending: bool,
    /// a frame was left out meanwhile
    missed: bool,
    /// frames refused in a row (the screens are being switched)
    refused: u32,
}

/// A connected screen.
struct Screen {
    conn: connector::Handle,
    name: String,
    built_in: bool,
    modes: Vec<DrmMode>,
}

impl Screen {
    fn preferred(&self) -> DrmMode {
        *self.modes.iter().find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED)).unwrap_or(&self.modes[0])
    }
    /// To show a picture of this size: the same size when it can (about 60 Hz), else its own.
    fn mode_for(&self, size: (u16, u16)) -> DrmMode {
        let off = |m: &&DrmMode| (m.vrefresh() as i32 - 60).abs();
        self.modes.iter().filter(|m| m.size() == size).min_by_key(off).copied().unwrap_or_else(|| self.preferred())
    }
}

/// `ask`: look at the cables now (takes a moment), not at what was known.
fn connected(fd: &DrmDeviceFd, ask: bool) -> Vec<Screen> {
    let Ok(res) = fd.resource_handles() else { return Vec::new() };
    let mut list: Vec<Screen> = res
        .connectors()
        .iter()
        .filter_map(|c| fd.get_connector(*c, ask).ok())
        .filter(|c| c.state() == connector::State::Connected && !c.modes().is_empty())
        .map(|c| Screen {
            conn: c.handle(),
            name: match c.interface() {
                connector::Interface::HDMIA | connector::Interface::HDMIB => "HDMI".into(),
                connector::Interface::DisplayPort => "DisplayPort".into(),
                i => format!("{i:?}"),
            },
            built_in: matches!(c.interface(), connector::Interface::EmbeddedDisplayPort | connector::Interface::LVDS | connector::Interface::DSI),
            modes: c.modes().to_vec(),
        })
        .collect();
    list.sort_by_key(|s| !s.built_in);
    list
}

/// Which screen leads (an index), and which show the same.
fn plan(n: usize, first_built_in: bool, wish: &str, lid_closed: bool) -> (usize, Vec<usize>) {
    match n {
        0 | 1 => (0, Vec::new()),
        // a closed laptop's own screen can't be seen
        _ if lid_closed && first_built_in => (1, (2..n).collect()),
        _ => match wish {
            "this" => (0, Vec::new()),
            "other" => (1, (2..n).collect()),
            _ => (0, (1..n).collect()),
        },
    }
}

impl Udev {
    fn head(&mut self, screen: &Screen, mode: DrmMode) -> Result<Head, Box<dyn std::error::Error>> {
        let res = self.fd.resource_handles()?;
        let info = self.fd.get_connector(screen.conn, false)?;
        let used: Vec<crtc::Handle> = self.heads.iter().map(|h| h.crtc).collect();
        let crtc = info
            .encoders()
            .iter()
            .filter_map(|e| self.fd.get_encoder(*e).ok())
            .flat_map(|e| res.filter_crtcs(e.possible_crtcs()))
            .find(|c| !used.contains(c))
            .ok_or("no free crtc")?;
        let surface = self.drm.create_surface(crtc, mode, &[screen.conn])?;
        let output = shadow(mode);
        let compositor = DrmCompositor::new(
            &output,
            surface,
            None,
            GbmAllocator::new(self.gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT),
            GbmFramebufferExporter::new(self.gbm.clone(), self.render_node),
            [Fourcc::Argb8888, Fourcc::Xrgb8888],
            self.renderer.dmabuf_formats(),
            self.drm.cursor_size(),
            Some(self.gbm.clone()),
        )?;
        tracing::info!("screen: {} {}x{}@{}", screen.name, mode.size().0, mode.size().1, mode.vrefresh());
        Ok(Head { conn: screen.conn, crtc, mode, compositor, _output: output, flip_pending: false, missed: false, refused: 0 })
    }

    /// A frame was refused: worth another try soon (but not for ever).
    pub fn try_again(&self) -> bool {
        self.heads.iter().any(|h| !h.flip_pending && (1..40).contains(&h.refused))
    }

    /// The desktop's frame is on its way.
    pub fn busy(&self) -> bool {
        self.heads.first().is_some_and(|h| h.flip_pending)
    }
}

/// A screen's width and height in mm, as it says (0: not known).
fn screen_mm(fd: &DrmDeviceFd, conn: connector::Handle) -> (i32, i32) {
    fd.get_connector(conn, false).ok().and_then(|c| c.size()).map(|(w, h)| (w as i32, h as i32)).unwrap_or((0, 0))
}

pub type Mirrored<'a> = RelocateRenderElement<RescaleRenderElement<&'a crate::render::CockpitElement>>;

/// The same picture on a screen of another size: as large as it fits, in the middle.
pub fn mirrored(elements: &[crate::render::CockpitElement], from: Size<i32, Physical>, to: Size<i32, Physical>) -> Vec<Mirrored<'_>> {
    let (w, h) = (to.w as f64, to.h as f64);
    let s = (w / from.w as f64).min(h / from.h as f64);
    let gap = |room: f64, of: i32| ((room - of as f64 * s) / 2.0).round() as i32;
    let at = Point::<i32, Physical>::from((gap(w, from.w), gap(h, from.h)));
    elements
        .iter()
        .map(|e| RelocateRenderElement::from_element(RescaleRenderElement::from_element(e, (0, 0).into(), s), at, Relocate::Relative))
        .collect()
}

/// An output of a screen's size, for its own drawing (apps know only the leading one).
fn shadow(mode: DrmMode) -> Output {
    let o = Output::new(
        "mirror".into(),
        PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: "Glyde".into(), model: "Mirror".into() },
    );
    o.change_current_state(Some(Mode::from(mode)), Some(Transform::Normal), None, Some((0, 0).into()));
    o
}

impl Desk {
    /// A cable came or went, the lid moved, or the user chose: the screens that should be on are.
    /// What can't be done is left as it was: there is always a picture.
    pub fn screens_changed(&mut self, ask: bool) {
        let (wish, lid) = (self.config.screens.clone(), self.lid_closed);
        let Some(output) = self.output.clone() else { return };
        let Some(crate::render::Backend::Udev(u)) = self.backend.as_mut() else { return };
        if !u.session.is_active() {
            return;
        }
        let list = connected(&u.fd, ask);
        if list.is_empty() {
            return;
        }
        let (lead, mirrors) = plan(list.len(), list[0].built_in, &wish, lid);
        let before: Vec<connector::Handle> = u.heads.iter().map(|h| h.conn).collect();
        let mut resized = None;
        let lead_mm = screen_mm(&u.fd, list[lead].conn);
        if u.heads.first().map(|h| h.conn) != Some(list[lead].conn) {
            // it may be showing the same picture now
            u.heads.retain(|h| h.conn != list[lead].conn);
            let mode = list[lead].preferred();
            match u.head(&list[lead], mode) {
                Ok(h) => {
                    u.heads.insert(0, h);
                    resized = Some(mode);
                }
                Err(e) => tracing::warn!("screen {}: {e}", list[lead].name),
            }
        }
        let first = u.heads.first().map(|h| (h.conn, h.mode.size()));
        let Some((lead_conn, size)) = first else { return };
        let wanted: Vec<&Screen> = mirrors.into_iter().map(|i| &list[i]).filter(|s| s.conn != lead_conn).collect();
        let keep = |h: &Head| h.conn == lead_conn || wanted.iter().any(|s| s.conn == h.conn);
        u.heads.retain(keep);
        for s in wanted {
            if u.heads.iter().any(|h| h.conn == s.conn) {
                continue;
            }
            let mode = s.mode_for(size);
            match u.head(s, mode) {
                Ok(h) => u.heads.push(h),
                Err(e) => tracing::warn!("screen {}: {e}", s.name),
            }
        }
        let after: Vec<connector::Handle> = u.heads.iter().map(|h| h.conn).collect();
        if let Some(mode) = resized {
            let m = Mode::from(mode);
            output.change_current_state(Some(m), None, None, None);
            output.set_preferred(m);
            let (w, h) = mode.size();
            self.screen_mm = lead_mm;
            self.set_screen((w as i32, h as i32).into());
            let size = self.layout.size;
            self.pointer_to(((size.w / 2) as f64, (size.h / 2) as f64).into(), 0);
        }
        if before != after {
            tracing::info!("{} of {} screens on", after.len(), list.len());
            if list.len() > 1 {
                self.say(match (after.len(), after[0] == list[0].conn) {
                    (1, true) if list[0].built_in => "The picture is on the laptop",
                    (1, _) => "The picture is on the other screen",
                    _ => "Both screens show the same picture",
                });
            }
            self.needs_redraw = true;
            self.schedule_render();
        }
    }

    /// The key with the two screens, and the setting.
    pub fn set_screens(&mut self, wish: &str) {
        self.config.screens = wish.into();
        self.config.save();
        self.screens_changed(false);
    }

    pub fn next_screens(&mut self) {
        let Some(crate::render::Backend::Udev(u)) = self.backend.as_ref() else { return };
        if connected(&u.fd, true).len() < 2 {
            return self.say("No other screen is plugged in");
        }
        let next = match self.config.screens.as_str() {
            "mirror" => "other",
            "other" => "this",
            _ => "mirror",
        };
        self.set_screens(next);
    }
}

pub fn init_udev(event_loop: &mut EventLoop<Desk>, state: &mut Desk) -> Result<(), Box<dyn std::error::Error>> {
    let (mut session, notifier) = LibSeatSession::new().map_err(|e| format!("no login session (libseat): {e}"))?;
    let seat = session.seat();

    // the GPU
    let path = primary_gpu(&seat)?
        .or_else(|| all_gpus(&seat).ok().and_then(|g| g.into_iter().next()))
        .ok_or("no GPU found")?;
    tracing::info!("gpu: {}", path.display());
    let fd = session.open(&path, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK)?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (drm, drm_notifier) = DrmDevice::new(fd.clone(), true)?;
    let gbm = GbmDevice::new(fd.clone())?;
    // Safety: the GBM device lives as long as the display (both are kept in Udev)
    let egl = unsafe { EGLDisplay::new(gbm.clone())? };
    let context = EGLContext::new(&egl)?;
    // Safety: the context is used only from this thread
    let renderer = unsafe { GlesRenderer::new(context)? };

    // GPU buffers from apps: the renderer's formats, and which GPU it is
    let formats = renderer.dmabuf_formats();
    let render_node = DrmNode::from_file(&fd)
        .ok()
        .and_then(|n| n.node_with_type(NodeType::Render).and_then(Result::ok).or(Some(n)));
    let dev = render_node
        .map(|n| n.dev_id())
        .or_else(|| std::fs::metadata(&path).ok().map(|m| m.rdev()));
    let feedback = dev.and_then(|d| DmabufFeedbackBuilder::new(d, formats.clone()).build().ok());
    state.dmabuf_global = Some(match &feedback {
        Some(fb) => state.dmabuf_state.create_global_with_default_feedback::<Desk>(&state.display_handle, fb),
        None => state.dmabuf_state.create_global::<Desk>(&state.display_handle, formats.clone()),
    });

    // the screen that leads; the others follow when all is set up
    let list = connected(&fd, true);
    if list.is_empty() {
        return Err("no connected screen".into());
    }
    let (lead, _) = plan(list.len(), list[0].built_in, &state.config.screens, false);
    let drm_mode = list[lead].preferred();
    let mode = Mode::from(drm_mode);
    let (mw, mh) = fd.get_connector(list[lead].conn, false).ok().and_then(|c| c.size()).unwrap_or((0, 0));
    let output = Output::new(
        "screen".into(),
        PhysicalProperties { size: (mw as i32, mh as i32).into(), subpixel: Subpixel::Unknown, make: "Glyde".into(), model: "Screen".into() },
    );
    let _global = output.create_global::<Desk>(&state.display_handle);
    output.change_current_state(Some(mode), Some(Transform::Normal), None, Some((0, 0).into()));
    output.set_preferred(mode);
    state.space.map_output(&output, (0, 0));

    let mut libinput = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
    let mut u = Udev { session, renderer, drm, fd: fd.clone(), gbm, render_node, heads: Vec::new(), libinput: libinput.clone(), screen_off: false };
    // (the first in the list when the wished one doesn't start)
    let (head, drm_mode) = match u.head(&list[lead], drm_mode) {
        Ok(h) => (h, drm_mode),
        Err(e) if lead != 0 => {
            tracing::warn!("screen {}: {e}", list[lead].name);
            let mode = list[0].preferred();
            output.change_current_state(Some(Mode::from(mode)), None, None, None);
            (u.head(&list[0], mode)?, mode)
        }
        Err(e) => return Err(e),
    };
    u.heads.push(head);

    // keyboards, mice, touchpads
    libinput.udev_assign_seat(&seat).map_err(|_| "libinput: no seat")?;
    let input = LibinputInputBackend::new(libinput.clone());
    event_loop.handle().insert_source(input, |mut event, _, state| {
        if let smithay::backend::input::InputEvent::DeviceAdded { device } = &mut event {
            // touchpads: tap to click, as people expect from a laptop
            let _ = device.config_tap_set_enabled(true);
            let _ = device.config_tap_set_drag_enabled(true);
            // a keyboard: its Caps Lock and Num Lock lights show what they are now, and follow along
            if device.has_capability(smithay::reexports::input::DeviceCapability::Keyboard) {
                if let Some(k) = state.seat.get_keyboard() {
                    device.led_update(k.led_state().into());
                }
                state.keyboards.push(device.clone());
            }
        }
        if let smithay::backend::input::InputEvent::DeviceRemoved { device } = &event {
            state.keyboards.retain(|k| k != device);
        }
        state.process_input_event(event);
    })?;

    // the screen took the frame: draw the next one if something changed
    event_loop.handle().insert_source(drm_notifier, |event, _, state| match event {
        DrmEvent::VBlank(crtc) => {
            let mut leads = false;
            if let Some(crate::render::Backend::Udev(u)) = state.backend.as_mut() {
                if let Some(i) = u.heads.iter().position(|h| h.crtc == crtc) {
                    let h = &mut u.heads[i];
                    let _ = h.compositor.frame_submitted();
                    h.flip_pending = false;
                    leads = i == 0;
                    state.needs_redraw |= std::mem::take(&mut h.missed);
                }
            }
            if leads {
                state.perf.flipped();
                state.ignition_screen();
                state.frame_done();
            }
        }
        DrmEvent::Error(e) => tracing::warn!("drm: {e}"),
    })?;

    // switching to a text console and back
    event_loop.handle().insert_source(notifier, |event, _, state| {
        let Some(crate::render::Backend::Udev(u)) = state.backend.as_mut() else { return };
        match event {
            SessionEvent::PauseSession => {
                tracing::info!("session paused");
                u.libinput.suspend();
                u.drm.pause();
            }
            SessionEvent::ActivateSession => {
                tracing::info!("session back");
                if u.libinput.resume().is_err() {
                    tracing::warn!("libinput did not resume");
                }
                if let Err(e) = u.drm.activate(false) {
                    tracing::warn!("drm activate: {e}");
                }
                for h in &mut u.heads {
                    let _ = h.compositor.reset_state();
                    h.flip_pending = false;
                }
                state.needs_redraw = true;
                state.render();
                // a cable may have come or gone meanwhile
                state.screens_changed(true);
            }
        }
    })?;

    state.output = Some(output);
    state.draw_cursor = true;
    state.backend = Some(crate::render::Backend::Udev(Box::new(u)));
    let (w, h) = drm_mode.size();
    state.screen_mm = (mw as i32, mh as i32);
    state.set_screen((w as i32, h as i32).into());
    // pointer starts in the middle
    let size = state.layout.size;
    state.pointer_to(((size.w / 2) as f64, (size.h / 2) as f64).into(), 0);
    state.render();

    // cables
    let gpu = std::fs::metadata(&path).ok().map(|m| m.rdev());
    match UdevBackend::new(&seat) {
        Ok(b) => {
            let _ = event_loop.handle().insert_source(b, move |event, _, state| match event {
                UdevEvent::Changed { device_id } if Some(device_id) == gpu => state.screens_changed(true),
                _ => {}
            });
        }
        Err(e) => tracing::warn!("no news of screens: {e}"),
    }
    state.screens_changed(false);
    Ok(())
}

impl Udev {
    /// Draw a frame and send it to the screens. Returns false when nothing changed on the leading one.
    pub fn draw(&mut self, elements: &[crate::render::CockpitElement]) -> bool {
        if self.busy() || !self.session.is_active() {
            return false;
        }
        let mut drawn = false;
        let size: Size<i32, Physical> = match self.heads.first() {
            Some(h) => (h.mode.size().0 as i32, h.mode.size().1 as i32).into(),
            None => return false,
        };
        for (i, h) in self.heads.iter_mut().enumerate() {
            if h.flip_pending {
                h.missed = true;
                continue;
            }
            let on = if i == 0 {
                h.show(&mut self.renderer, elements, FrameFlags::DEFAULT)
            } else {
                let same = mirrored(elements, size, (h.mode.size().0 as i32, h.mode.size().1 as i32).into());
                h.show(&mut self.renderer, &same, FrameFlags::empty())
            };
            if i == 0 {
                drawn = on;
            }
        }
        drawn
    }

    /// Switch the screens off (the backlight too). Drawing switches them on again.
    pub fn blank(&mut self) {
        if self.screen_off || !self.session.is_active() {
            return;
        }
        for h in &mut self.heads {
            match h.compositor.clear() {
                Ok(()) => {
                    h.flip_pending = false;
                    self.screen_off = true;
                }
                Err(e) => tracing::warn!("screen off: {e}"),
            }
        }
        if self.screen_off {
            tracing::info!("screen off");
        }
    }

    /// Ctrl+Alt+Fn
    pub fn change_vt(&mut self, vt: i32) {
        if let Err(e) = self.session.change_vt(vt) {
            tracing::warn!("change to console {vt}: {e}");
        }
    }
}

impl Head {
    /// False when nothing changed.
    fn show<E>(&mut self, renderer: &mut GlesRenderer, elements: &[E], flags: FrameFlags) -> bool
    where
        E: smithay::backend::renderer::element::RenderElement<GlesRenderer>,
    {
        match self.compositor.render_frame::<_, _>(renderer, elements, crate::cockpit::bg(), flags) {
            Ok(result) if !result.is_empty => match self.compositor.queue_frame(()) {
                Ok(()) => {
                    self.flip_pending = true;
                    self.refused = 0;
                    true
                }
                Err(e) => {
                    self.refused += 1;
                    if self.refused <= 3 {
                        tracing::warn!("queue frame: {e}");
                    }
                    false
                }
            },
            Ok(_) => false,
            Err(e) => {
                tracing::warn!("render frame: {e}");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::plan;

    #[test]
    fn screens() {
        assert_eq!(plan(1, true, "other", false), (0, vec![]));
        assert_eq!(plan(2, true, "mirror", false), (0, vec![1]));
        assert_eq!(plan(2, true, "other", false), (1, vec![]));
        assert_eq!(plan(3, true, "this", false), (0, vec![]));
        // lid closed: the other screen, whatever was chosen; alone, nothing changes
        assert_eq!(plan(2, true, "this", true), (1, vec![]));
        assert_eq!(plan(1, true, "mirror", true), (0, vec![]));
        assert_eq!(plan(2, false, "mirror", true), (0, vec![1]));
    }
}
