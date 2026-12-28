//! Gears: every app is one, in order. `current` sits in the driver's seat; with the windshield
//! split, `passenger` sits beside it. Hidden gears keep the full windshield size, so shifting
//! to them needs no resize.

use smithay::{
    reexports::wayland_server::Resource,
    desktop::Window,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{IsAlive, Logical, Point, Rectangle, Size, SERIAL_COUNTER},
    wayland::shell::xdg::ToplevelSurface,
};

use crate::{cockpit::Layout, Desk};

const DIALOG_MARGIN: i32 = 32;

/// The width an app kept although its seat is narrower.
#[derive(Default)]
struct SeenWidth(std::cell::Cell<i32>);

impl Desk {
    pub fn relayout(&mut self, size: Size<i32, Logical>) {
        let changed = self.layout.size != size;
        self.layout = Layout::new(size, self.config.dash_top);
        if changed || self.wallpaper.texture.is_none() {
            self.load_wallpaper();
        }
        self.configure_all();
        self.show_current();
    }

    /// The dash along the top or the bottom: everything moves, the apps get their new seats.
    pub fn set_dash_top(&mut self, top: bool) {
        if self.config.dash_top == top {
            return;
        }
        self.config.dash_top = top;
        self.config.save();
        self.relayout(self.layout.size);
        self.chrome.sweep();
        self.needs_redraw = true;
    }

    /// Another look: the dash, the road, the letters, the colours of everything.
    pub fn set_theme(&mut self, name: &str) {
        if !crate::era::known(name) || self.config.theme == name {
            return;
        }
        self.journey = None;
        self.config.theme = name.into();
        // (photos chosen once: each period then shows its own)
        self.config.theme_road = !(self.config.theme_photo && name != "today");
        self.config.save();
        self.wear_theme(name);
    }

    /// A period for a while (the drive through time): worn, not saved.
    pub fn visit_theme(&mut self, name: &str) {
        self.config.theme = name.into();
        self.config.theme_road = true;
        self.wear_theme(name);
    }

    fn wear_theme(&mut self, name: &str) {
        // a wallpaper still on its way belonged to the theme before
        self.wall_change = None;
        self.wallpaper.cancel_ahead();
        crate::era::set(name);
        self.text.wear();
        self.relayout(self.layout.size);
        if crate::dress::may() {
            crate::era::install_fonts(&crate::state::data_home());
            if self.config.dress {
                crate::dress::colours(&crate::config::folder());
                crate::dress::icons(&crate::state::data_home());
                crate::dress::use_dark(&crate::config::folder());
            }
        }
        self.load_wallpaper();
        // (Settings open at the wallpapers: this period's own are shown now)
        self.load_thumbs_if_wallpaper();
        self.chrome.sweep();
        self.needs_redraw = true;
    }

    /// The dash see-through, or solid again.
    pub fn toggle_dash_clear(&mut self) {
        if crate::era::on() {
            return;
        }
        self.config.dash_clear = !self.config.dash_clear;
        self.config.save();
        self.needs_redraw = true;
    }

    /// Side by side: the seats share the windshield so that neither app is cut off.
    /// True when they changed.
    pub fn fit_seats(&mut self) -> bool {
        let least = |i: usize| {
            let Some((w, t)) = self.gears.get(i).and_then(|w| Some((w, w.toplevel()?))) else { return 0 };
            let seen = w.user_data().get::<SeenWidth>().map_or(0, |s| s.0.get());
            seen.max(smithay::wayland::compositor::with_states(t.wl_surface(), |s| {
                s.cached_state.get::<smithay::wayland::shell::xdg::SurfaceCachedState>().current().min_size.w
            }))
        };
        let w = self.passenger.map(|p| self.layout.fit(self.config.split, least(self.current), least(p)));
        std::mem::replace(&mut self.layout.driver_w, w) != w
    }

    /// The seated apps that are wider than they were asked to be (seam.rs looks once they settled).
    pub fn note_widths(&mut self) {
        for i in [Some(self.current), self.passenger].into_iter().flatten() {
            let Some((w, t)) = self.gears.get(i).and_then(|w| Some((w, w.toplevel()?))) else { continue };
            let asked = smithay::wayland::compositor::with_states(t.wl_surface(), |s| {
                let d = s.data_map.get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()?.lock().ok()?;
                d.current.size
            });
            let wide = w.geometry().size.w;
            if asked.is_some_and(|a| wide > a.w) {
                w.user_data().insert_if_missing(SeenWidth::default);
                if let Some(s) = w.user_data().get::<SeenWidth>() {
                    s.0.set(s.0.get().max(wide));
                }
            }
        }
    }

    /// The seated apps to their places, as the seats are now.
    pub fn place_again(&mut self) {
        for (w, loc) in self.places() {
            if self.space.element_location(&w) != Some(loc) {
                self.space.map_element(w, loc, false);
            }
        }
    }

    /// Each app gets the size of its seat (hidden ones: the whole windshield).
    pub fn configure_all(&self) {
        if self.passenger.is_some() {
            self.look_at_widths();
        }
        let (driver, pass) = self.layout.seats(self.passenger.is_some());
        for (i, w) in self.gears.iter().enumerate() {
            let Some(top) = w.toplevel() else { continue };
            let full = self.full.contains(top.wl_surface()) && self.passenger.is_none();
            let size = match (self.passenger, pass) {
                (Some(p), Some(pr)) if p == i => pr.size,
                (Some(_), Some(_)) if i == self.current => driver.size,
                _ => self.layout.windshield.size,
            };
            top.with_pending_state(|s| {
                s.size = Some(if full { self.layout.size } else { size });
                if full {
                    s.states.set(xdg_toplevel::State::Fullscreen);
                } else {
                    s.states.unset(xdg_toplevel::State::Fullscreen);
                }
                s.states.set(xdg_toplevel::State::TiledLeft);
                s.states.set(xdg_toplevel::State::TiledRight);
                s.states.set(xdg_toplevel::State::TiledTop);
                s.states.set(xdg_toplevel::State::TiledBottom);
            });
            if top.is_initial_configure_sent() {
                top.send_pending_configure();
            }
        }
    }

    /// The gear that has the keyboard.
    pub fn focused(&self) -> usize {
        match self.passenger {
            Some(p) if self.focus_right => p,
            _ => self.current,
        }
    }

    /// Put the seated gears in the windshield and give the focused one the keyboard.
    pub fn show_current(&mut self) {
        let mapped: Vec<Window> = self.space.elements().cloned().collect();
        for w in mapped {
            self.space.unmap_elem(&w);
        }
        if self.passenger.is_none() {
            self.focus_right = false;
        }
        if self.fit_seats() {
            self.configure_all();
        }
        let focused = self.focused();
        for (i, w) in self.gears.iter().enumerate() {
            w.set_activated(i == focused);
            if let Some(top) = w.toplevel() {
                if top.is_initial_configure_sent() {
                    top.send_pending_configure();
                }
            }
        }
        for (w, loc) in self.places() {
            self.space.map_element(w, loc, false);
        }
        // a password window has the keyboard before all, an app's dialog before the app
        let loose = self.dialogs.iter().rev().find(|d| self.is_loose(d)).and_then(|w| w.toplevel()).map(|t| t.wl_surface().clone());
        let surface = self
            .dialogs
            .iter()
            .rev()
            .find(|d| self.owner(d) == Some(focused))
            .or(self.gears.get(focused))
            .and_then(|w| w.toplevel())
            .map(|t| t.wl_surface().clone())
            .filter(|_| !self.home);
        let surface = loose.or(surface);
        for d in &self.dialogs {
            d.set_activated(true);
            if let Some(top) = d.toplevel().filter(|t| t.is_initial_configure_sent()) {
                top.send_pending_configure();
            }
        }
        // while locked the keyboard stays with the lock program
        if !self.lock.on {
            let keyboard = self.seat.get_keyboard().unwrap();
            // an open menu of the app that had it lets go
            if keyboard.is_grabbed() {
                keyboard.unset_grab(self);
                let pointer = self.seat.get_pointer().unwrap();
                pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), self.start_time.elapsed().as_millis() as u32);
            }
            keyboard.set_focus(self, surface, SERIAL_COUNTER.next_serial());
        }
        self.needs_redraw = true;
    }

    /// Where every seated app and its dialogs go, bottom to top. An app smaller than its seat
    /// (a fixed size) sits in the middle of it.
    fn places(&self) -> Vec<(Window, Point<i32, Logical>)> {
        let (driver, pass) = self.layout.seats(self.passenger.is_some());
        let (cur, pas) = if self.home { (None, None) } else { (Some(self.current), self.passenger) };
        let seats = [(cur, Some(driver)), (pas, pass)];
        let mut out = Vec::new();
        let centred = |w: &Window, seat: Rectangle<i32, Logical>| {
            let size = w.geometry().size;
            let gap = |seat: i32, w: i32| if w > 0 && seat - w > 40 { (seat - w) / 2 } else { 0 };
            Point::from((seat.loc.x + gap(seat.size.w, size.w), seat.loc.y + gap(seat.size.h, size.h)))
        };
        for (gear, seat) in seats {
            let (Some(g), Some(seat)) = (gear, seat) else { continue };
            let Some(w) = self.gears.get(g) else { continue };
            let full = self.passenger.is_none() && w.toplevel().is_some_and(|t| self.full.contains(t.wl_surface()));
            let seat = if full { Rectangle::from_size(self.layout.size) } else { seat };
            out.push((w.clone(), centred(w, seat)));
            for d in self.dialogs.iter().filter(|d| self.owner(d) == Some(g)) {
                out.push((d.clone(), centred(d, seat)));
            }
        }
        // in the middle of everything, over the open road too
        for d in self.dialogs.iter().filter(|d| self.is_loose(d)) {
            out.push((d.clone(), centred(d, self.layout.windshield)));
        }
        out
    }

    /// The gear a surface belongs to: its own, or (for a dialog) its parent's.
    pub fn gear_of(&self, surface: &WlSurface) -> Option<usize> {
        let mut s = surface.clone();
        for _ in 0..8 {
            let is = |w: &Window| w.toplevel().is_some_and(|t| t.wl_surface() == &s);
            if let Some(i) = self.gears.iter().position(is) {
                return Some(i);
            }
            s = self.dialogs.iter().find(|w| is(w))?.toplevel()?.parent()?;
        }
        None
    }

    fn owner(&self, dialog: &Window) -> Option<usize> {
        self.gear_of(dialog.toplevel()?.wl_surface())
    }

    /// A dialog that belongs to no app.
    fn is_loose(&self, d: &Window) -> bool {
        d.toplevel().is_some_and(|t| self.loose.contains(t.wl_surface())) && self.owner(d).is_none()
    }

    /// The dialogs on the screen and where, the frontmost first.
    pub fn dialogs_shown(&self) -> Vec<(usize, Rectangle<i32, Logical>)> {
        let n = self.dialogs.len();
        (0..n)
            .rev()
            .filter_map(|i| {
                let size = self.dialogs[i].geometry().size;
                let loc = self.space.element_location(&self.dialogs[i])?;
                (size.w > 0 && size.h > 0).then(|| (i, Rectangle::new(loc, size)))
            })
            .collect()
    }

    /// A new window shows itself: over its parent as a dialog, else it is an app.
    pub fn admit(&mut self, window: Window) {
        let parent = window.toplevel().and_then(|t| t.parent()).and_then(|p| self.gear_of(&p));
        match parent {
            Some(_) => {
                if let Some(t) = window.toplevel() {
                    let bounds = self.layout.windshield.size;
                    t.with_pending_state(|s| s.bounds = Some(bounds));
                }
                self.home = false;
                self.dialogs.push(window);
                self.show_current();
            }
            None if asks(&window) => {
                // the keyboard is for the question now
                self.launcher = None;
                self.switcher = None;
                if self.settings.is_some() {
                    self.close_settings();
                }
                if let Some(t) = window.toplevel() {
                    let bounds = self.layout.windshield.size;
                    t.with_pending_state(|s| s.bounds = Some(bounds));
                    self.loose.push(t.wl_surface().clone());
                }
                self.dialogs.push(window);
                self.show_current();
                self.chrome.sweep();
            }
            None => {
                self.add_window(window);
                self.adopt();
                self.apply_seat_plan();
            }
        }
    }

    /// Windows that turned out to belong to another app (many name their parent late) become
    /// its dialogs.
    pub fn adopt(&mut self) {
        while let Some((i, owner)) = self.gears.iter().enumerate().find_map(|(i, w)| {
            let owner = self.gear_of(&w.toplevel()?.parent()?)?;
            (owner != i).then_some((i, owner))
        }) {
            let child = self.gears[i].clone();
            let Some(top) = child.toplevel().cloned() else { return };
            let parent = self.gears[owner].clone();
            let in_front = self.focused() == i || self.focused() == owner;
            self.remove_window(top.wl_surface());
            let bounds = self.layout.windshield.size;
            top.with_pending_state(|s| {
                s.size = None;
                s.bounds = Some(bounds);
                for tiled in [
                    xdg_toplevel::State::TiledLeft,
                    xdg_toplevel::State::TiledRight,
                    xdg_toplevel::State::TiledTop,
                    xdg_toplevel::State::TiledBottom,
                ] {
                    s.states.unset(tiled);
                }
            });
            if top.is_initial_configure_sent() {
                top.send_pending_configure();
            }
            self.dialogs.push(child);
            match self.gears.iter().position(|w| *w == parent) {
                Some(p) if in_front => self.select(p),
                _ => {}
            }
            self.show_current();
        }
    }

    /// After a commit: an app or dialog that changed size may need another place.
    pub fn settle_in(&mut self, window: &Window) {
        // an app that now says it needs more room (or less) than its seat has
        if self.passenger.is_some() && self.fit_seats() {
            self.configure_all();
            self.needs_redraw = true;
        }
        // a dialog bigger than its app's seat is asked to fit, with a margin
        if self.dialogs.contains(window) {
            let (driver, pass) = self.layout.seats(self.passenger.is_some());
            let seat = if self.passenger.is_some() && self.owner(window) == self.passenger { pass.unwrap_or(driver) } else { driver };
            let most: Size<i32, Logical> = (seat.size.w - 2 * DIALOG_MARGIN, seat.size.h - 2 * DIALOG_MARGIN).into();
            let size = window.geometry().size;
            if let Some(top) = window.toplevel().filter(|t| t.is_initial_configure_sent()) {
                if size.w > most.w || size.h > most.h {
                    top.with_pending_state(|s| s.size = Some((size.w.min(most.w), size.h.min(most.h)).into()));
                    top.send_pending_configure();
                }
            }
        }
        let places = self.places();
        if !places.iter().any(|(w, _)| w == window) {
            return;
        }
        if places.iter().any(|(w, loc)| self.space.element_location(w) != Some(*loc)) {
            for (w, loc) in places {
                self.space.map_element(w, loc, false);
            }
        }
    }

    pub fn set_full(&mut self, top: &ToplevelSurface, on: bool) {
        self.full.retain(|s| s.alive() && s != top.wl_surface());
        if on && self.gear_of(top.wl_surface()).is_some() {
            self.full.push(top.wl_surface().clone());
        }
        self.configure_all();
        // the protocol wants an answer even when nothing changed
        if top.is_initial_configure_sent() {
            top.send_configure();
        }
        self.show_current();
    }

    /// Super+F: the app in front has the whole screen, or gives it back.
    pub fn toggle_full(&mut self) {
        if self.home || self.passenger.is_some() {
            return;
        }
        let Some(top) = self.gears.get(self.current).and_then(|w| w.toplevel()).cloned() else { return };
        self.close_launcher();
        self.close_settings();
        let on = self.full.contains(top.wl_surface());
        self.set_full(&top, !on);
    }

    /// The focused app has the whole screen.
    pub fn full_shown(&self) -> bool {
        self.passenger.is_none()
            && self.launcher.is_none()
            && self.switcher.is_none()
            && self.settings.is_none()
            && self.full_gear()
    }

    /// Super+H: the apps step aside for the open road, and come back.
    pub fn toggle_home(&mut self) {
        // a look at the instruments
        self.chrome.show_cabin(std::time::Duration::from_secs(6), false);
        self.needs_redraw = true;
        if self.gears.is_empty() {
            return;
        }
        self.home = !self.home;
        self.launcher = None;
        self.settings = None;
        self.chrome.sweep();
        self.show_current();
    }

    /// Super+I: the dashboard stays on the wallpaper (the open road, apps aside), or goes.
    pub fn toggle_dashboard(&mut self) {
        self.config.dashboard = !self.config.dashboard;
        self.config.save();
        if self.config.dashboard {
            self.chrome.show_cabin(std::time::Duration::ZERO, false);
            // seen at once: the apps step aside (Super + H brings them back)
            if !self.home && !self.gears.is_empty() {
                self.toggle_home();
            }
            self.say("Dashboard stays: Super + I again hides it");
        } else {
            // it sinks away from where it is
            self.chrome.show_cabin(std::time::Duration::ZERO, true);
            self.say("Dashboard hidden: Super + H shows it a moment");
        }
        self.needs_redraw = true;
    }

    pub fn full_gear(&self) -> bool {
        !self.home
            && self.passenger.is_none()
            && self
                .gears
                .get(self.current)
                .and_then(|w| w.toplevel())
                .is_some_and(|t| self.full.contains(t.wl_surface()))
    }

    pub fn add_window(&mut self, window: Window) {
        self.home = false;
        // it came: "Starting ..." is done
        if self.message.as_ref().is_some_and(|m| m.note.is_none() && m.text.starts_with("Starting ")) {
            self.message = None;
            self.needs_redraw = true;
        }
        self.remember_seats();
        self.arrivals.push((window.clone(), std::time::Instant::now(), None));
        self.gears.push(window);
        // a new app takes the seat that has the focus
        let new = self.gears.len() - 1;
        if self.passenger.is_some() && self.focus_right {
            self.passenger = Some(new);
        } else {
            self.came_from = self.gears.get(self.current).cloned();
            self.current = new;
        }
        self.configure_all();
        self.show_current();
        self.chrome.sweep();
    }

    pub fn remove_window(&mut self, surface: &WlSurface) {
        let is = |w: &Window| w.toplevel().is_some_and(|t| t.wl_surface() == surface);
        self.full.retain(|s| s != surface);
        self.loose.retain(|s| s != surface);
        self.newcomers.retain(|w| !is(w));
        self.arrivals.retain(|(w, _, _)| !is(w));
        if let Some(i) = self.dialogs.iter().position(is) {
            self.dialogs.remove(i);
            return self.show_current();
        }
        let Some(i) = self
            .gears
            .iter()
            .position(|w| w.toplevel().map(|t| t.wl_surface() == surface).unwrap_or(false))
        else {
            return;
        };
        self.gears.remove(i);
        // gear numbers move down: a fade in progress would show the wrong app
        self.chrome.shift = None;
        let n = self.gears.len();
        let fix = |x: usize| if x > i { x - 1 } else { x };

        let passenger = match self.passenger {
            Some(p) if p == i => None,
            p => p.map(fix),
        };
        if self.current == i {
            // the driver left: the passenger moves over, else the gear before
            match passenger {
                Some(p) => {
                    self.current = p;
                    self.passenger = None;
                }
                // back to the app driven before it (a window that came and went in a moment, like a
                // copy tool's, must not leave you in another app); else the gear before
                None => {
                    let back = self.came_from.take().and_then(|w| self.gears.iter().position(|g| *g == w));
                    self.current = back.unwrap_or(i.saturating_sub(1)).min(n.saturating_sub(1));
                    self.passenger = None;
                }
            }
        } else {
            self.current = fix(self.current);
            self.passenger = passenger.filter(|&p| p != self.current && p < n);
        }
        if self.hover.map(|h| h >= n).unwrap_or(false) {
            self.hover = None;
        }
        if let Some(sel) = self.switcher {
            self.switcher = (n > 1).then(|| sel.min(n - 1));
        }
        // dialogs whose app is gone become apps, so they can still be answered
        let lost: Vec<Window> = self.dialogs.iter().filter(|d| self.owner(d).is_none() && !self.is_loose(d)).cloned().collect();
        self.dialogs.retain(|d| !lost.contains(d));
        self.gears.extend(lost);
        self.configure_all();
        self.show_current();
    }

    /// Put gear `i` in the seat that has the focus: the driver's, or with the focus on the right
    /// the passenger's (choosing the passenger from the left swaps the seats).
    pub fn select(&mut self, i: usize) {
        if i >= self.gears.len() {
            return;
        }
        // back from the open road
        if std::mem::take(&mut self.home) && (i == self.current || Some(i) == self.passenger) {
            self.focus_right = Some(i) == self.passenger;
            self.show_current();
            self.chrome.sweep();
            return;
        }
        if i != self.current {
            self.remember_seats();
            self.came_from = self.gears.get(self.current).cloned();
        }
        if Some(i) == self.passenger && self.focus_right {
            return;
        } else if Some(i) == self.passenger {
            self.passenger = Some(self.current);
            self.current = i;
            self.focus_right = false;
        } else if self.passenger.is_some() && self.focus_right && i != self.current {
            // the right seat has the focus: the app chosen sits there, the left one stays
            self.passenger = Some(i);
        } else if i == self.current {
            if self.focus_right {
                self.focus_right = false;
                self.show_current();
            }
            return;
        } else {
            self.current = i;
            self.focus_right = false;
        }
        self.configure_all();
        self.show_current();
        self.chrome.sweep();
    }

    /// Who sits where right now: they fade out under whoever comes next.
    fn remember_seats(&mut self) {
        let (driver, pass) = self.layout.seats(self.passenger.is_some());
        let mut ghosts = vec![(self.current, driver)];
        if let (Some(p), Some(r)) = (self.passenger, pass) {
            ghosts.push((p, r));
        }
        ghosts.retain(|(g, _)| *g < self.gears.len());
        self.chrome.crossfade(ghosts);
    }

    /// A gear tab dragged along the dash: gear `from` now sits at `to`, the ones between move up
    /// one. The driver, the passenger and the switcher keep their apps.
    pub fn move_gear(&mut self, from: usize, to: usize) {
        let n = self.gears.len();
        if from >= n || to >= n || from == to {
            return;
        }
        let w = self.gears.remove(from);
        self.gears.insert(to, w);
        let fix = |x: usize| {
            if x == from {
                to
            } else if from < to && x > from && x <= to {
                x - 1
            } else if to < from && x >= to && x < from {
                x + 1
            } else {
                x
            }
        };
        self.current = fix(self.current);
        self.passenger = self.passenger.map(fix);
        self.switcher = self.switcher.map(fix);
        self.hover = self.hover.map(|h| if h < n { fix(h) } else { h });
        // a fade in progress names gears by number
        self.chrome.shift = None;
        self.needs_redraw = true;
    }

    /// The next or previous gear, straight away (no switcher).
    pub fn shift(&mut self, delta: i32) {
        let n = self.gears.len() as i32;
        if n >= 2 {
            self.select(((self.focused() as i32 + delta) % n + n) as usize % n as usize);
        }
    }

    /// Mod+P: a second app beside the driver (the next gear), or back to one.
    pub fn toggle_passenger(&mut self) {
        self.remember_seats();
        // (looked at afresh each time the windshield is split)
        for s in self.gears.iter().filter_map(|w| w.user_data().get::<SeenWidth>()) {
            s.0.set(0);
        }
        if self.passenger.take().is_none() {
            let n = self.gears.len();
            if n < 2 {
                self.say("The passenger seat needs a second app");
                return;
            }
            self.passenger = Some((self.current + 1) % n);
        }
        self.focus_right = false;
        self.configure_all();
        self.show_current();
        self.chrome.sweep();
    }

    /// Mod+O: move the keyboard to the other seat.
    pub fn other_seat(&mut self) {
        if self.passenger.is_some() {
            self.focus_right = !self.focus_right;
            self.show_current();
        }
    }

    /// Mod+arrow: open the switcher (or move in it). The gear is taken when Mod is let go.
    pub fn switch_step(&mut self, delta: i32) {
        let n = self.gears.len() as i32;
        if n < 2 {
            return;
        }
        if self.switcher.is_none() {
            self.chrome.switcher_at = std::time::Instant::now();
        }
        let from = self.switcher.unwrap_or(self.focused()) as i32;
        self.switcher = Some(((from + delta) % n + n) as usize % n as usize);
        self.launcher = None;
        self.chrome.sweep();
        self.needs_redraw = true;
    }

    pub fn switch_commit(&mut self) {
        if let Some(i) = self.switcher.take() {
            self.needs_redraw = true;
            self.select(i);
        }
    }

    pub fn close_current(&self) {
        if let Some(top) = self.dialogs.iter().rev().find(|d| self.is_loose(d)).and_then(|w| w.toplevel()) {
            return top.send_close();
        }
        if self.home {
            return;
        }
        let f = self.focused();
        let dialog = self.dialogs.iter().rev().find(|d| self.owner(d) == Some(f));
        if let Some(top) = dialog.or(self.gears.get(f)).and_then(|w| w.toplevel()) {
            top.send_close();
        }
    }
}

/// A program that only asks something, for another one: a password, a file, yes or no.
fn asks(w: &Window) -> bool {
    const ASKERS: &[&str] = &["polkit", "prompter", "pinentry", "desktop-portal", "askpass", "zenity", "glyde.picker"];
    let app = crate::cockpit::window_app(w).to_lowercase();
    ASKERS.iter().any(|a| app.contains(a))
}

const SHELLS: &[&str] = &["kitten", "bash", "zsh", "fish", "sh", "dash", "nu", "ksh", "tcsh", "elvish", "xonsh"];

/// The program running under `pid`: the newest child that isn't a shell, else what runs
/// inside the shells (`bash → nvim → sh` is "nvim").
fn foreground(pid: i32) -> Option<String> {
    fn look(pid: i32, depth: usize) -> Option<String> {
        if depth > 8 {
            return None;
        }
        let kids = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).ok()?;
        let mut kids: Vec<i32> = kids.split_whitespace().filter_map(|k| k.parse().ok()).collect();
        kids.sort_unstable_by(|a, b| b.cmp(a));
        kids.into_iter().find_map(|k| {
            let comm = std::fs::read_to_string(format!("/proc/{k}/comm")).ok()?.trim().to_string();
            if SHELLS.contains(&comm.as_str()) { look(k, depth + 1) } else { Some(comm) }
        })
    }
    look(pid, 0)
}

/// Does `pid`, or anything it started, run the program `name`?
fn runs(pid: i32, name: &str, depth: usize) -> bool {
    if depth > 6 {
        return false;
    }
    if std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|c| c.trim() == name) {
        return true;
    }
    let kids = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap_or_default();
    kids.split_whitespace().filter_map(|k| k.parse().ok()).any(|k| runs(k, name, depth + 1))
}

impl Desk {
    /// The gear whose terminal runs the program `name`.
    pub fn gear_running(&self, name: &str) -> Option<usize> {
        self.gears.iter().position(|w| {
            let Some(t) = w.toplevel() else { return false };
            let Some(client) = t.wl_surface().client() else { return false };
            client.get_credentials(&self.display_handle).is_ok_and(|c| runs(c.pid, name, 0))
        })
    }

    /// The names on the dash (see cockpit::gear_names). Process lookups are kept for a second.
    pub fn gear_names(&self) -> Vec<String> {
        let now = std::time::Instant::now();
        let mut cache = self.running_cache.borrow_mut();
        let names = crate::cockpit::gear_names(&self.gears, |i| {
            let w = self.gears.get(i)?;
            let client = w.toplevel()?.wl_surface().client()?;
            let pid = client.get_credentials(&self.display_handle).ok()?.pid;
            if let Some((t, v)) = cache.get(&pid) {
                if now.duration_since(*t) < std::time::Duration::from_secs(1) {
                    return v.clone();
                }
            }
            let v = foreground(pid);
            cache.insert(pid, (now, v.clone()));
            v
        });
        if cache.len() > 64 {
            cache.clear();
        }
        names
    }
}
