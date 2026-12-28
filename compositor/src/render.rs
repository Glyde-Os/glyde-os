use std::time::Duration;

use smithay::{
    backend::renderer::{
        element::{
            memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            solid::{SolidColorBuffer, SolidColorRenderElement},
            surface::WaylandSurfaceRenderElement,
            texture::{TextureBuffer, TextureRenderElement},
            utils::RescaleRenderElement,
            AsRenderElements, Element, Kind,
        },
        gles::{element::PixelShaderElement, GlesRenderer, GlesTexture},
    },
    utils::{Point, Rectangle, Scale},
};

use crate::{
    cockpit::{self, Draw, Rect, Rgba},
    Desk,
};

/// Where frames go: a window inside another desktop, or the screen itself.
pub enum Backend {
    Winit(smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>),
    Udev(Box<crate::udev::Udev>),
}

impl Backend {
    pub fn renderer(&mut self) -> &mut GlesRenderer {
        match self {
            Backend::Winit(b) => b.renderer(),
            Backend::Udev(u) => &mut u.renderer,
        }
    }
}

smithay::backend::renderer::element::render_elements! {
    pub CockpitElement<=GlesRenderer>;
    Surface=WaylandSurfaceRenderElement<GlesRenderer>,
    Solid=SolidColorRenderElement,
    Texture=MemoryRenderBufferRenderElement<GlesRenderer>,
    Thumb=RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>,
    Wall=TextureRenderElement<GlesTexture>,
    Road=smithay::backend::renderer::gles::element::PixelShaderElement,
}

/// A colour block, reusing buffers from `pool` (unchanged blocks then cause no damage).
fn solid(pool: &mut Vec<SolidColorBuffer>, used: &mut usize, rect: Rect, color: Rgba, alpha: f32, out: &mut Vec<CockpitElement>) {
    if rect.size.w <= 0 || rect.size.h <= 0 {
        return;
    }
    if pool.len() <= *used {
        pool.push(SolidColorBuffer::new((1, 1), cockpit::bg()));
    }
    let buf = &mut pool[*used];
    *used += 1;
    buf.update(rect.size, color);
    out.push(CockpitElement::Solid(SolidColorRenderElement::from_buffer(
        buf,
        (rect.loc.x, rect.loc.y),
        1.0,
        alpha,
        Kind::Unspecified,
    )));
}

pub(crate) fn texture(renderer: &mut GlesRenderer, buf: &MemoryRenderBuffer, x: i32, y: i32, alpha: f32, out: &mut Vec<CockpitElement>) {
    let at = Point::from((x as f64, y as f64));
    let alpha = (alpha < 1.0).then_some(alpha);
    match MemoryRenderBufferRenderElement::from_buffer(renderer, at, buf, alpha, None, None, Kind::Unspecified) {
        Ok(e) => out.push(CockpitElement::Texture(e)),
        Err(e) => tracing::warn!("texture: {e:?}"),
    }
}

/// An app's own picture at `at` (pixels), `s` times its logical size: apps lay out in logical
/// units and draw their buffers at the scale they were told, so this is sharp.
fn scaled_window(
    renderer: &mut GlesRenderer,
    window: &smithay::desktop::Window,
    at: Point<i32, smithay::utils::Physical>,
    s: f64,
    alpha: f32,
    out: &mut Vec<CockpitElement>,
) {
    let full: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = window.render_elements(renderer, at, Scale::from(1.0), alpha);
    if (s - 1.0).abs() < 1e-6 {
        out.extend(full.into_iter().map(CockpitElement::Surface));
    } else {
        out.extend(full.into_iter().map(|e| CockpitElement::Thumb(RescaleRenderElement::from_element(e, at, s))));
    }
}

/// Top-left corners of the four r×r corner pieces of `rect`, in shapes::CORNERS order.
fn corner_spots(rect: Rect, r: i32) -> [(i32, i32); 4] {
    let (x, y, w, h) = (rect.loc.x, rect.loc.y, rect.size.w, rect.size.h);
    [(x, y), (x + w - r, y), (x, y + h - r), (x + w - r, y + h - r)]
}

/// How long an app takes to glide into its seat, and from how far below.
const GLIDE: std::time::Duration = std::time::Duration::from_millis(260);
const GLIDE_FROM: f32 = 28.0;

/// How far along the glide is, 0..1, easing out (fast, then settling).
fn glide(since: std::time::Duration) -> f32 {
    let p = (since.as_secs_f32() / GLIDE.as_secs_f32()).clamp(0.0, 1.0);
    1.0 - (1.0 - p).powi(3)
}

/// A picture filling `r` (pixels), all of it: without saying so, Smithay takes a piece of the
/// texture as large as `r`, which is only right when they are the same size (at 100 %).
fn picture(buf: &TextureBuffer<GlesTexture>, r: Rect, a: f32) -> TextureRenderElement<GlesTexture> {
    let at = Point::from((r.loc.x as f64, r.loc.y as f64));
    let own = TextureRenderElement::from_texture_buffer(at, buf, None, None, None, Kind::Unspecified).geometry(1.0.into()).size;
    let all = Rectangle::from_size((own.w as f64, own.h as f64).into());
    TextureRenderElement::from_texture_buffer(at, buf, (a < 1.0).then_some(a), Some(all), Some(r.size), Kind::Unspecified)
}

impl Desk {
    /// Everything on screen this frame, front to back.
    pub fn build_elements(&mut self) -> Option<Vec<CockpitElement>> {
        if self.lock.on {
            return self.locked_elements();
        }
        self.upload_wallpaper();
        self.upload_icons();
        self.art.frame();
        // the dashboard's shaders: over a picture too (once; nothing when the GPU can't)
        self.compile_road();
        // apps still gliding in: drawn again until they sit
        // (one that never draws is let be after a while)
        self.arrivals.retain(|(_, added, drawn)| match drawn {
            Some(t) => t.elapsed() < GLIDE,
            None => added.elapsed() < std::time::Duration::from_secs(3),
        });
        if self.arrivals.iter().any(|a| a.2.is_some()) {
            self.needs_redraw = true;
        }
        // (a wallpaper change dips the road to black and back)
        let wall_dark = self.wall_change_dark();
        let t = self.start_time.elapsed().as_secs_f32();
        let names: Vec<String> = self.gear_names();
        self.drawn_names = names.clone();
        let ids: Vec<String> = self.gears.iter().map(cockpit::window_app_id).collect();
        let icons: Vec<Option<String>> = ids.into_iter().map(|a| self.icons.want(&a).then_some(a)).collect();
        // the launcher's apps: the icons of the rows in sight (and a few after), looked for as they come
        let row_icons: Vec<Option<String>> = match self.launcher.as_ref() {
            Some(l) => {
                let top = l.view();
                let shown = top..top + crate::launcher::SHOWN + 4;
                let keys: Vec<(usize, String)> = l.rows.iter().enumerate().filter(|(i, _)| shown.contains(i)).filter_map(|(i, r)| Some((i, r.icon()?.to_string()))).collect();
                let mut out = vec![None; l.rows.len()];
                for (i, k) in keys {
                    out[i] = self.icons.want(&k).then_some(k);
                }
                out
            }
            None => Vec::new(),
        };
        let message = self
            .message
            .as_ref()
            .filter(|m| std::time::Instant::now() < m.until)
            .map(|m| m.text.as_str());
        let wall = self.config.wall();
        let view = cockpit::View {
            layout: &self.layout,
            names: &names,
            icons: &icons,
            row_icons: &row_icons,
            signs: {
                let size = (self.layout.size.w as f32, self.layout.size.h as f32);
                self.agenda
                    .signs()
                    .into_iter()
                    .enumerate()
                    .filter(|(_, (s, _, _))| *s < 1.0)
                    .map(|(k, (s, when, what))| {
                        let (c, w) = self.drive.scene.sign_spot(s, k, size);
                        (c, w, when, what)
                    })
                    .collect()
            },
            title: self.gears.get(self.focused()).map(cockpit::window_name).unwrap_or_default(),
            current: self.current,
            passenger: self.passenger,
            focus_right: self.focus_right,
            switcher: self.switcher,
            launcher: self.launcher.as_ref(),
            hover: self.hover,
            message,
            mod_name: if self.mod_super { "SUPER" } else { "ALT" },
            unread: self.unread,
            dnd: self.config.dnd,
            hover_seam: self.seam.hover || self.seam.held.is_some(),
            hover_settings: self.hover_settings,
            hover_claude: self.hover_claude,
            hover_power: self.hover_power,
            home: self.home,
            dash_clear: self.config.dash_clear && !crate::era::on(),
            load: self.drive.load(),
            cabin: self.drive.cabin.is_some() || crate::era::on(),
            weather: self.weather.reading(&self.config.weather),
            cabin_stays: self.config.dashboard,
            look: {
                let mut look = self.ignition.look();
                look.dark = look.dark.max(wall_dark);
                look
            },
            full: self.full_gear(),
            dialogs: self.dialogs_shown(),
            axel: self
                .axel
                .last
                .as_ref()
                .filter(|_| self.axel_talking())
                .map(|(q, a, _)| (q.as_str(), a.as_deref())),
            axel_busy: self.axel.busy,
            voice: self.voice.level().map(|l| {
                let note = match self.voice.state {
                    crate::voice::State::Listening => Some("Listening\u{2026}  (Mod+A again: stop)"),
                    crate::voice::State::Reading => Some("Hearing what you said\u{2026}"),
                    _ => None,
                };
                (l, note)
            }),
            settings: self.settings.as_ref().zip(self.settings_ctx()),
            greeter: self.greeter.as_ref().map(|g| cockpit::Greet {
                user: g.user_name(),
                session: g.session_name(),
                typed: g.password.chars().count(),
                busy: g.busy,
                date: crate::gauges::date(),
            }),
            calendar: self.calendar.as_ref().map(|c| (c, &self.agenda, !self.config.calendar.trim().is_empty())),
            wall: match (&wall, &self.wallpaper.texture) {
                (crate::config::Wall::Image(_), Some(_)) => cockpit::WallView::Picture,
                (crate::config::Wall::Live(n), _) => cockpit::WallView::Live(n.as_str()),
                _ => cockpit::WallView::Live("calm"),
            },
        };
        let list = cockpit::paint(&self.chrome, &self.text, &view, t);
        let (lights, held) = (view.look.lights, (view.look.override_by, view.look.needle));
        let dash_lit = view.look.dash;
        // the road moves on (no faster than it should: in between it costs nothing)
        let road_step = list.iter().any(|(d, _)| matches!(d, Draw::Road(..) | Draw::Cabin(..) | Draw::Era(..))) && self.road_step(lights, held);
        // the focused seat first, so its popups lie over the other seat
        let focused = self.focused();
        let seated: Vec<usize> = std::iter::once(focused)
            .chain([self.current].into_iter().chain(self.passenger).filter(|&g| g != focused))
            .collect();

        // the picture is laid out in logical units; from here on it is pixels (scale.rs)
        let px = self.px();
        let height = px.n(self.layout.size.h);
        let backend = self.backend.as_mut()?;
        let renderer = backend.renderer();
        let sign = self.journey.as_ref().map_or(0.0, |j| j.sign());
        let mut out: Vec<CockpitElement> = Vec::with_capacity(list.len() + 16);
        let mut used = 0;
        let mut roads = 0;
        let accent = cockpit::accent_rgb();

        for (draw, a) in list {
            match draw {
                Draw::Solid(rect, color) => solid(&mut self.solids, &mut used, px.rect(rect), color, a, &mut out),
                Draw::Round(rect, r, color) => {
                    let (rect, r) = (px.rect(rect), px.n(r));
                    let r = r.min(rect.size.w / 2).min(rect.size.h / 2);
                    if r <= 0 {
                        solid(&mut self.solids, &mut used, rect, color, a, &mut out);
                        continue;
                    }
                    for (i, (x, y)) in corner_spots(rect, r).into_iter().enumerate() {
                        let buf = self.shapes.corner(r, i, color, false);
                        texture(renderer, buf, x, y, a, &mut out);
                    }
                    let (x, y, w, h) = (rect.loc.x, rect.loc.y, rect.size.w, rect.size.h);
                    let pool = &mut self.solids;
                    solid(pool, &mut used, Rect::new((x, y + r).into(), (w, h - 2 * r).into()), color, a, &mut out);
                    solid(pool, &mut used, Rect::new((x + r, y).into(), (w - 2 * r, r).into()), color, a, &mut out);
                    solid(pool, &mut used, Rect::new((x + r, y + h - r).into(), (w - 2 * r, r).into()), color, a, &mut out);
                }
                Draw::Caps(rect, r, color) => {
                    let (rect, r) = (px.rect(rect), px.n(r));
                    let r = r.min(rect.size.w / 2).min(rect.size.h / 2);
                    if r <= 0 {
                        continue;
                    }
                    for (i, (x, y)) in corner_spots(rect, r).into_iter().enumerate() {
                        let buf = self.shapes.corner(r, i, color, true);
                        texture(renderer, buf, x, y, a, &mut out);
                    }
                }
                Draw::Text(label) => {
                    // drawn at the pixel size it shows at: sharp at any scale
                    if let Some((buf, _)) = self.text.get(&label.text, px.f(label.px as f64) as f32, label.rgb, label.face) {
                        texture(renderer, buf, px.n(label.at.x), px.n(label.at.y), a, &mut out);
                    }
                }
                Draw::Road(r, kind) => match (&self.drive.program, px.rect(r)) {
                    (Some(program), r) => {
                        let pool = &mut self.drive.elements;
                        // (opaque regions are counted from the element's own corner)
                        let opaque = || Some(vec![Rect::from_size(r.size)]);
                        if pool.len() <= roads {
                            let u = self.drive.scene.uniforms_as(accent, kind);
                            pool.push(PixelShaderElement::new(program.clone(), r, opaque(), 1.0, u, Kind::Unspecified));
                        }
                        pool[roads].resize(r, opaque());
                        if road_step {
                            pool[roads].update_uniforms(self.drive.scene.uniforms_as(accent, kind));
                        }
                        if kind == 0 {
                            self.drive.scene.elements(renderer, &mut self.shapes, &pool[roads], r, accent, &mut out);
                        } else {
                            out.push(CockpitElement::Road(pool[roads].clone()));
                        }
                        roads += 1;
                    }
                    // no shaders here: the simple picture
                    (None, r) => {
                        for (d, a) in crate::wallpaper::live("horizon", r, t, cockpit::red()) {
                            if let Draw::Solid(rect, color) = d {
                                solid(&mut self.solids, &mut used, rect, color, a, &mut out);
                            }
                        }
                    }
                },
                Draw::Cabin(r) => {
                    let Some(program) = self.drive.cabin.clone() else { continue };
                    let r = px.rect(r);
                    let solid = || Some(crate::road::cabin_solid(r, height));
                    let drive = &mut self.drive;
                    let u = || drive.scene.cabin_uniforms(accent, height, dash_lit);
                    match &mut drive.cabin_element {
                        Some(e) => {
                            e.resize(r, solid());
                            if road_step {
                                e.update_uniforms(u());
                            }
                        }
                        none => *none = Some(PixelShaderElement::new(program, r, solid(), 1.0, u(), Kind::Unspecified)),
                    }
                    if let Some(e) = &drive.cabin_element {
                        out.push(CockpitElement::Road(e.clone()));
                    }
                }
                Draw::Thumb(i, card) => {
                    let Some(window) = self.gears.get(i) else { continue };
                    let geo = window.geometry();
                    if geo.size.w <= 0 || geo.size.h <= 0 {
                        continue;
                    }
                    let card = px.rect(card);
                    let s = (card.size.w as f64 / geo.size.w as f64).min(card.size.h as f64 / geo.size.h as f64);
                    let fitted = geo.size.to_f64().upscale(s);
                    let x = card.loc.x as f64 + (card.size.w as f64 - fitted.w) / 2.0;
                    let y = card.loc.y as f64 + (card.size.h as f64 - fitted.h) / 2.0;
                    // drawn full size with its top-left at (x, y), then shrunk towards that corner
                    let origin = Point::from((x.round() as i32, y.round() as i32));
                    let at = Point::from((origin.x - geo.loc.x, origin.y - geo.loc.y));
                    let full: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                        window.render_elements(renderer, at, Scale::from(1.0), a);
                    out.extend(
                        full.into_iter()
                            .map(|e| CockpitElement::Thumb(RescaleRenderElement::from_element(e, origin, s))),
                    );
                }
                Draw::Apps => {
                    for window in seated.iter().filter_map(|&g| self.gears.get(g)) {
                        let Some(loc) = self.space.element_location(window) else { continue };
                        let loc = loc - window.geometry().loc;
                        let mut at = Point::from((px.n(loc.x), px.n(loc.y)));
                        // just opened: up from a little below, out of nothing
                        let k = match self.arrivals.iter().find(|(w, _, _)| w == window) {
                            Some((_, _, Some(t))) => glide(t.elapsed()),
                            Some((_, _, None)) => 0.0,
                            None => 1.0,
                        };
                        at.y += px.f(((1.0 - k) * GLIDE_FROM) as f64).round() as i32;
                        scaled_window(renderer, window, at, px.0, a * k, &mut out);
                    }
                }
                Draw::Dialog(i) => {
                    let Some(window) = self.dialogs.get(i) else { continue };
                    let Some(loc) = self.space.element_location(window) else { continue };
                    let loc = loc - window.geometry().loc;
                    scaled_window(renderer, window, Point::from((px.n(loc.x), px.n(loc.y))), px.0, a, &mut out);
                }
                Draw::Wall(r) => {
                    let r = px.rect(r);
                    if let Some(buf) = &self.wallpaper.texture {
                        let e = picture(buf, r, a);
                        out.push(CockpitElement::Wall(e));
                    }
                }
                Draw::Icon(app, r) => {
                    // (the texture is twice the icon's logical size: sharp up to scale 2)
                    let Some(buf) = self.icons.get(&app) else { continue };
                    let r = px.rect(r);
                    let e = picture(buf, r, a);
                    out.push(CockpitElement::Wall(e));
                }
                Draw::Era(r) => self.art.scene(renderer, px.rect(r), &self.drive.scene, sign, &mut out),
                Draw::Art(name, r) => self.art.whole(renderer, &name, px.rect(r), a, &mut out),
                Draw::Level(name, r, full) => self.art.level(renderer, &name, px.rect(r), full, a, &mut out),
                Draw::Plate(name, r, edge) => self.art.frame9(renderer, &name, px.rect(r), edge, px.0, a, &mut out),
                Draw::Hand(hand, (x, y), len, deg, rgb) => {
                    let p = |v: f32| px.f(v as f64) as f32;
                    self.art.hand(renderer, hand, (p(x), p(y)), p(len), deg, rgb, a, &mut out);
                }
                Draw::Pic(path, r) => {
                    let Some(buf) = self.settings.as_ref().and_then(|s| s.thumbs.get(&path)) else { continue };
                    let r = px.rect(r);
                    let e = picture(buf, r, a);
                    out.push(CockpitElement::Wall(e));
                }
                Draw::Ghost(g, seat) => {
                    let Some(window) = self.gears.get(g) else { continue };
                    let loc = seat.loc - window.geometry().loc;
                    scaled_window(renderer, window, Point::from((px.n(loc.x), px.n(loc.y))), px.0, a, &mut out);
                }
            }
        }
        Some(out)
    }

    pub fn prepare_road(&mut self) {
        if self.config.wall() == crate::config::Wall::Live("drive".into()) || self.config.wallpaper == crate::config::Wall::Live("drive".into()) {
            self.compile_road();
        }
    }

    fn compile_road(&mut self) {
        if self.drive.program.is_some() || self.drive.failed {
            return;
        }
        let Some(backend) = self.backend.as_mut() else { return };
        match crate::road::compile(backend.renderer()) {
            Ok(p) => {
                self.drive.program = Some(p);
                match crate::road::compile_cabin(backend.renderer()) {
                    Ok(c) => self.drive.cabin = Some(c),
                    Err(e) => tracing::warn!("cabin: {e:?}"),
                }
            }
            Err(e) => {
                tracing::warn!("living road: {e:?}");
                self.drive.failed = true;
            }
        }
    }

    /// The Living Road goes on to now. False when its next picture isn't due yet.
    fn road_step(&mut self, lights: f32, held: (f32, f32)) -> bool {
        self.compile_road();
        if !self.ignition.running() && self.wallpaper_moving() && !self.wallpaper_due() {
            return false;
        }
        self.wall_at = std::time::Instant::now();
        let music = if self.config.music { self.music.now() } else { (0.0, 0.0) };
        let sky = self.weather.now(&self.config.weather);
        self.drive.want_dials = [self.drive.want_speed, self.chrome.mem, self.chrome.bat.or(self.chrome.net).unwrap_or(0.0)];
        self.drive.scene.battery = self.chrome.bat.is_some();
        self.drive.scene.vol = match self.chrome.vol {
            Some((v, false)) => v.min(1.0),
            _ => 0.0,
        };
        let mut signs = [0.0f32; 3];
        for (k, (s, _, _)) in self.agenda.signs().into_iter().enumerate() {
            signs[k] = s;
        }
        self.drive.scene.signs = signs;
        self.drive.step(crate::gauges::hour(), lights, held, music, sky);
        true
    }

    /// Locked: the lock program's picture only; without one, a dark screen that says how to unlock.
    fn locked_elements(&mut self) -> Option<Vec<CockpitElement>> {
        let surface = self.lock.live_surface().cloned();
        let size = self.layout.size;
        let scale = self.px();
        let backend = self.backend.as_mut()?;
        let renderer = backend.renderer();
        if let Some(s) = surface {
            let full: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                smithay::backend::renderer::element::surface::render_elements_from_surface_tree(
                    renderer,
                    &s,
                    (0, 0),
                    1.0,
                    1.0,
                    smithay::backend::renderer::element::Kind::Unspecified,
                );
            return Some(
                full.into_iter().map(|e| CockpitElement::Thumb(RescaleRenderElement::from_element(e, (0, 0).into(), scale.0))).collect(),
            );
        }
        let mut out = Vec::new();
        let key = if self.mod_super { "SUPER + L" } else { "ALT + L" };
        for (i, (s, px, rgb)) in [("LOCKED", 14.0, cockpit::t_red()), (key, 11.0, cockpit::t_dim())].into_iter().enumerate() {
            let w = self.text.width(s, px, crate::text::Face::Brand);
            if let Some((buf, _)) = self.text.get(s, scale.f(px as f64) as f32, rgb, crate::text::Face::Brand) {
                let (x, y) = (size.w / 2 - w / 2, size.h / 2 - 20 + i as i32 * 30);
                texture(renderer, buf, scale.n(x), scale.n(y), 1.0, &mut out);
            }
        }
        Some(out)
    }

    fn send_frames(&self) {
        if self.lock.on {
            return self.lock_send_frames();
        }
        let Some(output) = self.output.as_ref() else { return };
        let now = self.start_time.elapsed();
        let mut visible: Vec<usize> = match self.switcher {
            Some(_) => (0..self.gears.len()).collect(),
            None if self.home => Vec::new(),
            None => [self.current].into_iter().chain(self.passenger).collect(),
        };
        visible.extend(self.hover);
        for i in visible {
            if let Some(window) = self.gears.get(i) {
                window.send_frame(output, now, Some(Duration::ZERO), |_, _| Some(output.clone()));
            }
        }
        for window in self.dialogs.iter().chain(&self.newcomers) {
            window.send_frame(output, now, Some(Duration::ZERO), |_, _| Some(output.clone()));
        }
    }

    /// Developer screenshot, drawn offscreen: works while the window is hidden too.
    pub fn shot(&mut self, path: &str) -> Result<(), String> {
        let elements = self.build_elements().ok_or("no renderer")?;
        let backend = self.backend.as_mut().ok_or("no renderer")?;
        let size = (self.pixels.w, self.pixels.h).into();
        crate::shot::take(backend.renderer(), &elements, size, path);
        // the shot counts as a frame: lets apps draw on while the window is hidden
        self.send_frames();
        Ok(())
    }

    /// The same as another screen of that size would show it.
    pub fn shot_mirror(&mut self, path: &str, w: i32, h: i32) -> Result<(), String> {
        let elements = self.build_elements().ok_or("no renderer")?;
        let backend = self.backend.as_mut().ok_or("no renderer")?;
        let size = self.pixels;
        let same = crate::udev::mirrored(&elements, size, (w, h).into());
        crate::shot::take(backend.renderer(), &same, (w, h).into(), path);
        Ok(())
    }

    /// Ask for a frame: the nested window draws on its host's Redraw, the screen right away
    /// (or when the frame on its way has been shown).
    pub fn schedule_render(&mut self) {
        match self.backend.as_mut() {
            Some(Backend::Winit(b)) => {
                if !self.redraw_pending {
                    b.window().request_redraw();
                    self.redraw_pending = true;
                }
            }
            Some(Backend::Udev(u)) => {
                if !u.busy() {
                    self.render();
                }
            }
            None => {}
        }
    }

    /// The screen showed our frame: apps may draw again, and so may we.
    pub fn frame_done(&mut self) {
        self.send_frames();
        if self.needs_redraw || self.chrome.animating() || self.ignition.running() || self.wallpaper_due() || self.journey.is_some() {
            self.render();
        }
    }

    pub fn render(&mut self) {
        self.needs_redraw = false;
        let began = std::time::Instant::now();
        self.journey_tick();
        let Some(mut elements) = self.build_elements() else { return };
        self.journey_over(&mut elements);
        let built = began.elapsed();
        if self.draw_cursor && !self.touch.last {
            if let Some(c) = self.cursor_element() {
                elements.insert(0, c);
            }
        }
        match self.backend.as_mut() {
            // switched off: nothing is drawn, and apps wait (no frames: no work, no battery)
            Some(Backend::Udev(u)) if u.screen_off => {}
            Some(Backend::Udev(u)) => {
                // frames go out on VBlank; when nothing changed apps still get theirs now
                let t = std::time::Instant::now();
                let drawn = u.draw(&elements);
                self.perf.frame(built, t.elapsed());
                if drawn && self.wall_at >= began {
                    self.perf.wall_frame(t.elapsed());
                }
                if u.try_again() {
                    let soon = smithay::reexports::calloop::timer::Timer::from_duration(Duration::from_millis(50));
                    let _ = self.loop_handle.insert_source(soon, |_, _, state| {
                        state.needs_redraw = true;
                        smithay::reexports::calloop::timer::TimeoutAction::Drop
                    });
                }
                if !drawn {
                    self.send_frames();
                }
            }
            Some(Backend::Winit(backend)) => {
                let Some(damage_tracker) = self.damage_tracker.as_mut() else { return };
                // buffer age isn't reliable on the nested window (EGL_BAD_SURFACE): redraw it whole
                let age = 0;
                let damage = {
                    let (renderer, mut framebuffer) = match backend.bind() {
                        Ok(b) => b,
                        Err(e) => {
                            tracing::warn!("bind failed: {e:?}");
                            return;
                        }
                    };
                    match damage_tracker.render_output(renderer, &mut framebuffer, age, &elements, cockpit::bg()) {
                        Ok(result) => result.damage.cloned(),
                        Err(e) => {
                            tracing::warn!("render failed: {e:?}");
                            None
                        }
                    }
                };
                if let Some(damage) = damage {
                    if let Err(e) = backend.submit(Some(&damage)) {
                        tracing::warn!("submit failed: {e:?}");
                    }
                }
                self.send_frames();
            }
            None => return,
        }
        self.space.refresh();
        self.popups.cleanup();
    }

    /// Our own arrow (the real session has no host to draw one).
    pub fn cursor_element(&mut self) -> Option<CockpitElement> {
        let pos = self.seat.get_pointer()?.current_location();
        let px = self.px();
        let backend = self.backend.as_mut()?;
        let buf = self.shapes.cursor(px.0);
        let mut out = Vec::new();
        texture(backend.renderer(), buf, px.f(pos.x).round() as i32, px.f(pos.y).round() as i32, 1.0, &mut out);
        out.pop()
    }
}
