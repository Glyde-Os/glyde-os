//! Drive through time: from today back to 1900, then on through the years. On each period's road
//! a sign with the next year comes up; as the car passes it, the whole screen fades into the next
//! period while the car drives on. At the end the look the user had comes back. Nothing is saved
//! on the way: a stop in the middle leaves the user's own theme in the config.

use std::time::{Duration, Instant};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            damage::OutputDamageTracker,
            element::{
                texture::{TextureBuffer, TextureRenderElement},
                Kind,
            },
            gles::GlesTexture,
            Bind, Offscreen,
        },
    },
    utils::{Point, Rectangle, Transform},
};

use crate::{render::CockpitElement, Desk};

/// How long one period fades into the next.
const FADE: Duration = Duration::from_millis(1500);
/// How far ahead the sign stands when it comes up (road units; the car goes 2.4 a second at rest).
const SIGN_FROM: f32 = 50.0;
/// It is passed: the next period begins.
const SIGN_PASSED: f32 = 2.3;
/// The road's speed on the way (0..1).
const SPEED: f32 = 0.4;

pub struct Journey {
    /// the periods still ahead
    stops: Vec<&'static str>,
    /// the user's own, back at the end
    own: (String, bool),
    /// how far ahead the sign is (0: none yet), and where the road was
    ahead: f32,
    last: f32,
    arrived: Instant,
    fade: Option<(TextureBuffer<GlesTexture>, Instant)>,
    /// the period just reached: its year, large, for a few seconds
    title: Option<&'static str>,
}

impl Journey {
    /// The sign's nearness, for era.rs (0: no sign).
    pub fn sign(&self) -> f32 {
        self.ahead
    }
    pub fn speed() -> f32 {
        SPEED
    }
}

pub fn called(q: &str) -> bool {
    let q = q.trim().to_lowercase();
    ["drive through time", "time travel", "time machine", "through the years", "journey"].iter().any(|w| q.starts_with(w) || (q.len() >= 9 && w.starts_with(&q)))
}

impl Desk {
    /// Off on the drive through time; again: it stops where it is and the user's own look comes back.
    pub fn journey(&mut self) -> &'static str {
        if self.journey.is_some() {
            self.journey_end();
            return "stopped";
        }
        let own = (self.config.theme.clone(), self.config.theme_road);
        let mut stops = vec!["1900", "1910", "1920", "today"];
        if own.0 != "today" {
            stops.push(crate::era::ERAS.iter().find(|e| e.0 == own.0).map_or("today", |e| e.0));
        }
        self.journey = Some(Journey { stops, own, ahead: 0.0, last: self.drive.scene.dist, arrived: Instant::now(), fade: None, title: None });
        self.journey_next();
        self.needs_redraw = true;
        "on the way"
    }

    /// Each frame: the sign comes nearer; passed, on to the next period.
    pub fn journey_tick(&mut self) {
        let Some(j) = self.journey.as_mut() else { return };
        let dist = self.drive.scene.dist;
        let gone = (dist - j.last).rem_euclid(2400.0);
        j.last = dist;
        if let Some((_, t)) = &j.fade {
            if t.elapsed() >= FADE {
                j.fade = None;
            }
        }
        let next = j.stops.first().copied();
        let on_era = crate::era::on();
        if j.ahead > 0.0 {
            j.ahead -= gone;
            if j.ahead <= SIGN_PASSED {
                j.ahead = 0.0;
                self.journey_next();
            }
        } else if j.fade.is_none() && j.arrived.elapsed() > Duration::from_secs(2) {
            match next {
                // on a period's road the sign shows the way on
                Some(_) if on_era => j.ahead = SIGN_FROM,
                // (today's own road has no sign: a little while, then on)
                Some(_) if j.arrived.elapsed() > Duration::from_secs(4) => self.journey_next(),
                Some(_) => {}
                None => self.journey_end(),
            }
        }
        self.drive.want_speed = self.drive.want_speed.max(SPEED);
        self.needs_redraw = true;
    }

    /// The screen as it is now, then the next period under it.
    fn journey_next(&mut self) {
        let shot = self.snapshot();
        let Some(j) = self.journey.as_mut() else { return };
        if j.stops.is_empty() {
            self.journey_end();
            return;
        }
        let next = j.stops.remove(0);
        j.fade = shot.map(|s| (s, Instant::now()));
        j.arrived = Instant::now();
        j.ahead = 0.0;
        j.title = Some(if next == "today" { "TODAY" } else { next });
        self.visit_theme(next);
        let what = crate::era::ERAS.iter().find(|e| e.0 == next).map_or("", |e| e.2);
        if next == "today" {
            self.say("Today: Glyde as it was made");
        } else {
            self.say(&format!("{next}: {what}"));
        }
    }

    fn journey_end(&mut self) {
        let Some(j) = self.journey.take() else { return };
        let (theme, road) = j.own;
        if self.config.theme != theme {
            self.visit_theme(&theme);
        }
        self.config.theme_road = road;
        self.needs_redraw = true;
    }

    /// The fading picture of the period before, over everything (front first).
    pub fn journey_over(&mut self, out: &mut Vec<CockpitElement>) {
        self.journey_title(out);
        let Some((buf, t)) = self.journey.as_ref().and_then(|j| j.fade.as_ref()) else { return };
        let p = (t.elapsed().as_secs_f32() / FADE.as_secs_f32()).clamp(0.0, 1.0);
        let p = p * p * (3.0 - 2.0 * p);
        // a wipe from the right, where the sign went by: the period before is left of a soft edge
        let (w, h) = (self.pixels.w as f64, self.pixels.h as f64);
        let soft = (w * 0.14).round();
        let edge = (w + soft) * (1.0 - p as f64);
        const STRIPS: usize = 24;
        let mut put = |x0: f64, x1: f64, a: f32| {
            let (x0, x1) = (x0.clamp(0.0, w).round(), x1.clamp(0.0, w).round());
            if x1 - x0 < 1.0 || a <= 0.0 {
                return;
            }
            let src = Rectangle::new((x0, 0.0).into(), (x1 - x0, h).into());
            let e = TextureRenderElement::from_texture_buffer(Point::from((x0, 0.0)), buf, (a < 1.0).then_some(a), Some(src), Some(((x1 - x0) as i32, h as i32).into()), Kind::Unspecified);
            out.insert(0, CockpitElement::Wall(e));
        };
        put(0.0, edge - soft, 1.0);
        for i in 0..STRIPS {
            let (x0, x1) = (edge - soft + soft * i as f64 / STRIPS as f64, edge - soft + soft * (i + 1) as f64 / STRIPS as f64);
            put(x0, x1, 1.0 - (i as f32 + 0.5) / STRIPS as f32);
        }
    }

    /// The year reached, large, in its own letters: comes in as the fade ends, goes after a while.
    fn journey_title(&mut self, out: &mut Vec<CockpitElement>) {
        let Some((title, t)) = self.journey.as_ref().and_then(|j| Some((j.title?, j.arrived.elapsed().as_secs_f32()))) else { return };
        let ease = |p: f32| {
            let p = p.clamp(0.0, 1.0);
            p * p * (3.0 - 2.0 * p)
        };
        let a = ease((t - 0.5) / 0.9) * (1.0 - ease((t - 4.2) / 1.0));
        if a <= 0.01 {
            return;
        }
        let l = crate::era::look();
        let rgb = crate::era::rgb(match (crate::era::now(), l.accent) {
            (0, _) => 0xf4f1ed,
            (3, Some(gold)) => gold,
            _ => l.text,
        });
        let (w, h) = (self.pixels.w, self.pixels.h);
        let px = h as f32 * if crate::era::on() { 0.15 } else { 0.11 };
        let Some(backend) = self.backend.as_mut() else { return };
        let r = backend.renderer();
        // (it rises a little as it comes)
        let rise = (1.0 - ease((t - 0.5) / 1.2)) * h as f32 * 0.015;
        if let Some((buf, size)) = self.text.get(title, px, rgb, crate::text::Face::Brand) {
            let (x, y) = ((w - size.w) / 2, (h as f32 * 0.17 + rise) as i32);
            crate::render::texture(r, buf, x, y, a, out);
            out.rotate_right(1);
        }
    }

    /// What is on screen, drawn into a picture of its own (kept on the graphics chip).
    fn snapshot(&mut self) -> Option<TextureBuffer<GlesTexture>> {
        let elements = self.build_elements()?;
        let (w, h) = (self.pixels.w, self.pixels.h);
        let r = self.backend.as_mut()?.renderer();
        let mut tex: GlesTexture = r.create_buffer(Fourcc::Abgr8888, (w, h).into()).ok()?;
        {
            let mut fb = r.bind(&mut tex).ok()?;
            let mut damage = OutputDamageTracker::new((w, h), 1.0, Transform::Normal);
            damage.render_output(r, &mut fb, 0, &elements, crate::cockpit::bg()).ok()?;
        }
        Some(TextureBuffer::from_texture(r, tex, 1, Transform::Normal, None))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn words() {
        for q in ["drive through time", "time travel", "time mach", "journey", "Drive through"] {
            assert!(super::called(q), "{q}");
        }
        for q in ["dri", "drive", "time", "firefox"] {
            assert!(!super::called(q), "{q}");
        }
    }
}
