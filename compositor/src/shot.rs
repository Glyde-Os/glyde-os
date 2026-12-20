//! Developer screenshots (`glyde msg shot <path>`): the next frame is also drawn into an off-screen texture and saved there as a PPM image.
//! (Reading the window's own framebuffer broke its EGL surface, so it never touches it.)

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            damage::OutputDamageTracker,
            element::RenderElement,
            gles::{GlesRenderer, GlesTexture},
            Bind, ExportMem, Offscreen,
        },
    },
    utils::{Logical, Rectangle, Size, Transform},
};

use crate::cockpit::bg;

/// Draw `elements` off-screen and read the picture back: RGBA bytes, `region` of the screen.
pub fn capture<E: RenderElement<GlesRenderer>>(
    renderer: &mut GlesRenderer,
    elements: &[E],
    size: Size<i32, Logical>,
    region: Rectangle<i32, Logical>,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let (w, h) = (size.w, size.h);
    let mut tex: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, (w, h).into())?;
    let mut fb = renderer.bind(&mut tex)?;
    let mut damage = OutputDamageTracker::new((w, h), 1.0, Transform::Normal);
    damage.render_output(renderer, &mut fb, 0, elements, bg())?;
    let r = Rectangle::new((region.loc.x, region.loc.y).into(), (region.size.w, region.size.h).into());
    let mapping = renderer.copy_framebuffer(&fb, r, Fourcc::Abgr8888)?;
    Ok(renderer.map_texture(&mapping)?.to_vec())
}

pub fn take<E: RenderElement<GlesRenderer>>(renderer: &mut GlesRenderer, elements: &[E], size: Size<i32, Logical>, path: &str) {
    let (w, h) = (size.w, size.h);
    let result = capture(renderer, elements, size, Rectangle::from_size(size));
    match result {
        Ok(px) => {
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            for p in px.chunks_exact(4) {
                out.extend_from_slice(&p[..3]);
            }
            if let Err(e) = std::fs::write(path, out) {
                tracing::warn!("screenshot not saved: {e}");
            }
        }
        Err(e) => tracing::warn!("screenshot failed: {e}"),
    }
}

impl crate::Desk {
    /// Print: the whole screen as a PNG in ~/Pictures/Screenshots (and on the clipboard).
    pub fn screenshot(&mut self) {
        let Some(elements) = self.build_elements() else { return };
        // (the elements are in pixels)
        let size = (self.pixels.w, self.pixels.h).into();
        let Some(backend) = self.backend.as_mut() else { return };
        let rgba = match capture(backend.renderer(), &elements, size, Rectangle::from_size(size)) {
            Ok(px) => px,
            Err(e) => return self.say(&format!("Screenshot failed: {e}")),
        };
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
        let dir = home.join("Pictures/Screenshots");
        let name = std::process::Command::new("date")
            .arg("+Screenshot %Y-%m-%d %H-%M-%S.png")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Screenshot.png".into());
        let path = dir.join(name);
        let (w, h) = (size.w as u32, size.h as u32);
        let env_socket = self.socket_name.clone();
        // encoding takes a moment: off the main thread
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&dir);
            let Some(mut img) = image::RgbaImage::from_raw(w, h, rgba) else { return };
            for p in img.pixels_mut() {
                p.0[3] = 255;
            }
            if let Err(e) = img.save(&path) {
                tracing::warn!("screenshot not saved: {e}");
                return;
            }
            tracing::info!("screenshot: {}", path.display());
            if let Ok(f) = std::fs::File::open(&path) {
                let _ = std::process::Command::new("wl-copy")
                    .args(["--type", "image/png"])
                    .env("WAYLAND_DISPLAY", env_socket)
                    .stdin(f)
                    .status();
            }
        });
        self.chrome.sweep();
        self.say("Screenshot saved in Pictures/Screenshots");
    }
}
