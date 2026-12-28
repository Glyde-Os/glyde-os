use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent, KeyState,
        KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    },
    input::{
        keyboard::{FilterResult, Keysym},
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
    },
    utils::SERIAL_COUNTER,
};

use crate::{cockpit::DashHit, Desk};

/// Cockpit controls. Mod = Super in a real session, Alt when nested.
#[derive(Debug, Clone, Copy)]
enum Action {
    Nothing,
    Launcher,
    LauncherClose,
    LauncherGo,
    LauncherBack,
    LauncherMove(i32),
    /// Super+W: the next wallpaper (Shift: the one before)
    Wallpaper(i32),
    LauncherChar(char),
    LauncherDelete,
    SwitchCancel,
    Passenger,
    /// Super+Shift+arrow: the line between two apps, left (-1) or right
    Seam(i32),
    OtherSeat,
    Terminal,
    Close,
    Next,
    Prev,
    Gear(usize),
    Volume(i32),
    Mute,
    Brightness(i32),
    Settings,
    SettingsKey(crate::settings::SettingsKey),
    Console(i32),
    Claude,
    ClaudeList,
    Home,
    /// the dashboard stays on the wallpaper, or not
    Dashboard,
    Bind(char),
    Keys,
    Screens,
    Radio(crate::radio::Radio),
    Power,
    Full,
    Lock,
    Screenshot,
    /// talk to AXEL (Mod+A)
    Listen,
    /// a media key: PlayPause, Next, Previous, Stop
    Media(&'static str),
    /// every message, do not disturb (Mod+M)
    Messages,
    /// the clock's calendar is open: its keys
    Calendar(crate::calendar::Key),
    /// the login screen's keys
    Greet(crate::greeter::Key),
    Quit,
}

/// Volume and brightness keys work without Mod.
fn media_key(sym: Keysym) -> Option<Action> {
    Some(match sym {
        Keysym::XF86_AudioRaiseVolume => Action::Volume(5),
        Keysym::XF86_AudioLowerVolume => Action::Volume(-5),
        Keysym::XF86_AudioMute => Action::Mute,
        Keysym::XF86_AudioPlay | Keysym::XF86_AudioPause => Action::Media("PlayPause"),
        Keysym::XF86_AudioNext => Action::Media("Next"),
        Keysym::XF86_AudioPrev => Action::Media("Previous"),
        Keysym::XF86_AudioStop => Action::Media("Stop"),
        Keysym::XF86_MonBrightnessUp => Action::Brightness(10),
        Keysym::XF86_MonBrightnessDown => Action::Brightness(-10),
        // (with Alt, Print is the old SysRq key)
        Keysym::Print | Keysym::Sys_Req => Action::Screenshot,
        Keysym::XF86_Display => Action::Screens,
        _ => return None,
    })
}

fn action_for(sym: Keysym, shift: bool) -> Option<Action> {
    Some(match sym {
        Keysym::Return => Action::Terminal,
        Keysym::space | Keysym::d => Action::Launcher,
        // (keyboards without a Print key)
        Keysym::s if shift => Action::Screenshot,
        Keysym::p => Action::Passenger,
        Keysym::o => Action::OtherSeat,
        Keysym::comma => Action::Settings,
        Keysym::c if shift => Action::ClaudeList,
        Keysym::c => Action::Claude,
        Keysym::h | Keysym::Home => Action::Home,
        Keysym::i => Action::Dashboard,
        Keysym::l => Action::Lock,
        Keysym::w => Action::Wallpaper(if shift { -1 } else { 1 }),
        Keysym::k => Action::Keys,
        Keysym::a => Action::Listen,
        Keysym::m => Action::Messages,
        Keysym::n => Action::Radio(if shift { crate::radio::Radio::Bluetooth } else { crate::radio::Radio::Wifi }),
        Keysym::f => Action::Full,
        Keysym::Escape => Action::Power,
        Keysym::q => Action::Close,
        Keysym::Right if shift => Action::Seam(1),
        Keysym::Left if shift => Action::Seam(-1),
        Keysym::Right | Keysym::Up | Keysym::Tab => Action::Next,
        Keysym::Left | Keysym::Down => Action::Prev,
        Keysym::e if shift => Action::Quit,
        s if (Keysym::_1.raw()..=Keysym::_9.raw()).contains(&s.raw()) => {
            Action::Gear((s.raw() - Keysym::_1.raw()) as usize)
        }
        _ => return None,
    })
}

impl Desk {
    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match &event {
            // (the lid is no reason to switch the screen on)
            InputEvent::SwitchToggle { event } => {
                use smithay::backend::input::{Switch, SwitchState, SwitchToggleEvent};
                if event.switch() == Some(Switch::Lid) {
                    self.lid_closed = event.state() == SwitchState::On;
                    tracing::info!("lid {}", if self.lid_closed { "closed" } else { "open" });
                    self.screens_changed(false);
                }
                return;
            }
            InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. } => return,
            _ => {}
        }
        self.lock.last_input = std::time::Instant::now();
        let mut woke = false;
        // a key, a touch, a move: the screen comes back on
        if let Some(crate::render::Backend::Udev(u)) = self.backend.as_mut() {
            if u.screen_off {
                tracing::info!("screen on");
                u.screen_off = false;
                woke = true;
                self.needs_redraw = true;
                self.render();
            }
        }
        match event {
            InputEvent::TouchDown { event } => return self.touch_down::<I>(event, woke),
            InputEvent::TouchMotion { event } => return self.touch_motion::<I>(event),
            InputEvent::TouchUp { event } => return self.touch_up::<I>(event),
            InputEvent::TouchCancel { .. } => return self.touch_cancel(),
            InputEvent::TouchFrame { .. } => return self.touch_frame(),
            InputEvent::PointerMotion { .. } | InputEvent::PointerMotionAbsolute { .. } | InputEvent::PointerAxis { .. } => {
                // (the arrow comes back)
                self.needs_redraw |= std::mem::take(&mut self.touch.last);
            }
            _ => {}
        }
        if self.lock.on {
            return self.locked_input(event);
        }
        match event {
            InputEvent::Keyboard { event, .. } => {
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time_msec(&event);
                self.perf.input(time);
                let pressed = event.state() == KeyState::Pressed;
                if pressed {
                    self.ignition_hurry();
                }
                let keyboard = self.seat.get_keyboard().unwrap();
                let action = keyboard.input::<Action, _>(
                    self,
                    event.key_code(),
                    event.state(),
                    serial,
                    time,
                    |state, mods, handle| {
                        if !pressed {
                            return FilterResult::Forward;
                        }
                        let held = if state.mod_super { mods.logo } else { mods.alt };
                        if let Some(a) = media_key(handle.modified_sym()) {
                            return FilterResult::Intercept(a);
                        }
                        // Ctrl+Alt+F1..F12: the text consoles
                        let s = handle.modified_sym().raw();
                        if (Keysym::XF86_Switch_VT_1.raw()..=Keysym::XF86_Switch_VT_12.raw()).contains(&s) {
                            return FilterResult::Intercept(Action::Console((s - Keysym::XF86_Switch_VT_1.raw() + 1) as i32));
                        }
                        let sym = handle.modified_sym();
                        let raw = handle.raw_latin_sym_or_raw_current_sym().unwrap_or(sym);
                        // the login screen: the password, who, which session; nothing else
                        if state.greeter.is_some() && state.launcher.is_none() {
                            use crate::greeter::Key as G;
                            let k = match raw {
                                Keysym::Return | Keysym::KP_Enter => Some(G::Go),
                                Keysym::BackSpace => Some(G::Back),
                                Keysym::Escape => Some(G::Clear),
                                Keysym::Tab => Some(G::User(1)),
                                Keysym::ISO_Left_Tab => Some(G::User(-1)),
                                Keysym::Up => Some(G::Session(-1)),
                                Keysym::Down => Some(G::Session(1)),
                                _ => match sym.key_char() {
                                    Some(c) if !c.is_control() && !mods.ctrl && !mods.logo => Some(G::Char(c)),
                                    _ => None,
                                },
                            };
                            return FilterResult::Intercept(k.map(Action::Greet).unwrap_or(Action::Nothing));
                        }
                        if held && state.greeter.is_none() {
                            if let Some(a) = action_for(raw, mods.shift) {
                                return FilterResult::Intercept(a);
                            }
                            let key = raw.key_char().filter(|_| !mods.shift && !mods.ctrl);
                            if let Some((k, _)) = key.and_then(|c| state.config.binds.iter().find(|(k, _)| *k == c.to_ascii_lowercase())) {
                                return FilterResult::Intercept(Action::Bind(*k));
                            }
                        }
                        // the open launcher takes the whole keyboard
                        if state.launcher.is_some() {
                            return FilterResult::Intercept(match raw {
                                Keysym::Escape => Action::LauncherClose,
                                Keysym::Return | Keysym::KP_Enter => Action::LauncherGo,
                                Keysym::BackSpace => Action::LauncherBack,
                                Keysym::Delete => Action::LauncherDelete,
                                Keysym::Up => Action::LauncherMove(-1),
                                Keysym::Down | Keysym::Tab => Action::LauncherMove(1),
                                Keysym::Page_Up => Action::LauncherMove(-(crate::launcher::SHOWN as i32 - 1)),
                                Keysym::Page_Down => Action::LauncherMove(crate::launcher::SHOWN as i32 - 1),
                                Keysym::Home if state.launcher.as_ref().is_some_and(|l| l.query.is_empty()) => Action::LauncherMove(-9999),
                                Keysym::End if state.launcher.as_ref().is_some_and(|l| l.query.is_empty()) => Action::LauncherMove(9999),
                                _ => match sym.key_char() {
                                    Some(c) if !c.is_control() && !mods.ctrl && !mods.logo => Action::LauncherChar(c),
                                    _ => Action::Nothing,
                                },
                            });
                        }
                        // the settings page takes the keys it uses
                        if state.settings.is_some() && state.launcher.is_none() {
                            use crate::settings::SettingsKey as K;
                            let k = match raw {
                                Keysym::Escape => Some(K::Close),
                                Keysym::Up => Some(K::Move(-1)),
                                Keysym::Down | Keysym::Tab => Some(K::Move(1)),
                                Keysym::Left => Some(K::Side(-1)),
                                Keysym::Right => Some(K::Side(1)),
                                Keysym::Return | Keysym::KP_Enter | Keysym::space => Some(K::Go),
                                _ => None,
                            };
                            return FilterResult::Intercept(k.map(Action::SettingsKey).unwrap_or(Action::Nothing));
                        }
                        // the clock's calendar: Esc closes it, the arrows walk the days
                        if state.calendar.is_some() && state.settings.is_none() && !held {
                            use crate::calendar::Key as K;
                            let k = match raw {
                                Keysym::Escape => Some(K::Close),
                                Keysym::Left => Some(K::Day(-1)),
                                Keysym::Right => Some(K::Day(1)),
                                Keysym::Up => Some(K::Day(-7)),
                                Keysym::Down => Some(K::Day(7)),
                                Keysym::Page_Up => Some(K::Month(-1)),
                                Keysym::Page_Down => Some(K::Month(1)),
                                Keysym::Home => Some(K::Today),
                                _ => None,
                            };
                            if let Some(k) = k {
                                return FilterResult::Intercept(Action::Calendar(k));
                            }
                        }
                        if state.switcher.is_some() && raw == Keysym::Escape {
                            return FilterResult::Intercept(Action::SwitchCancel);
                        }
                        FilterResult::Forward
                    },
                );
                if let Some(a) = action {
                    self.run_action(a);
                }
                // letting go of Mod takes the gear picked in the switcher
                if self.switcher.is_some() {
                    let m = keyboard.modifier_state();
                    if !(if self.mod_super { m.logo } else { m.alt }) {
                        self.switch_commit();
                    }
                }
            }
            InputEvent::PointerMotionAbsolute { event, .. } => {
                let Some(output) = self.space.outputs().next() else { return };
                let Some(geo) = self.space.output_geometry(output) else { return };
                let pos = event.position_transformed(geo.size) + geo.loc.to_f64();
                self.pointer_to(pos, event.time_msec());
            }
            InputEvent::PointerMotion { event, .. } => {
                self.perf.input(event.time_msec());
                // mice and touchpads move by steps; keep the pointer on the screen
                let pointer = self.seat.get_pointer().unwrap();
                let mut pos = pointer.current_location() + event.delta();
                let size = self.layout.size;
                pos.x = pos.x.clamp(0.0, (size.w - 1) as f64);
                pos.y = pos.y.clamp(0.0, (size.h - 1) as f64);
                self.pointer_to(pos, event.time_msec());
            }
            InputEvent::PointerButton { event, .. } => self.button(event.button_code(), event.state(), event.time_msec()),
            InputEvent::PointerAxis { event, .. } => {
                let source = event.source();
                let amount = |axis| {
                    event.amount(axis).unwrap_or_else(|| event.amount_v120(axis).unwrap_or(0.0) * 15.0 / 120.)
                };
                // some apps take a shorter stride per wheel notch than others: even them out
                let boost = if matches!(source, AxisSource::Wheel | AxisSource::WheelTilt) {
                    let at = self.seat.get_pointer().unwrap().current_location();
                    self.space
                        .element_under(at)
                        .map(|(w, _)| wheel_boost(&crate::cockpit::window_app_id(w)))
                        .unwrap_or(1.0)
                } else {
                    1.0
                };
                let mut frame = AxisFrame::new(event.time_msec()).source(source);
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let v = amount(axis);
                    if v != 0.0 {
                        frame = frame.value(axis, v * boost);
                        if let Some(d) = event.amount_v120(axis) {
                            frame = frame.v120(axis, (d * boost).round() as i32);
                        }
                    }
                    if source == AxisSource::Finger && event.amount(axis) == Some(0.0) {
                        frame = frame.stop(axis);
                    }
                }
                let pointer = self.seat.get_pointer().unwrap();
                // the wheel over the volume meter turns the volume
                let pos = pointer.current_location().to_i32_round();
                // over the clock's calendar it turns the months
                if self.calendar.is_some() {
                    let v = event.amount_v120(Axis::Vertical).map(|v| v / 120.0).unwrap_or_else(|| amount(Axis::Vertical) / 30.0);
                    if self.calendar_wheel(pos, v as f32) {
                        return;
                    }
                }
                if self.layout.dash.contains(pos) && !self.full_shown() {
                    let names = self.gear_names();
                    let hit = crate::cockpit::dash_hit(&self.text, &self.layout, &self.chrome, &names, pos);
                    let v = event.amount_v120(Axis::Vertical).unwrap_or_else(|| amount(Axis::Vertical));
                    if hit == Some(DashHit::Gauge(crate::cockpit::Gauge::Vol)) && v != 0.0 {
                        self.change_volume(if v < 0.0 { 5 } else { -5 });
                    }
                    return;
                }
                // the wheel over the drive line's results scrolls them (a notch: a row)
                if let Some(l) = self.launcher.as_mut() {
                    let (panel, _) = self.layout.results(&l.rows, l.view());
                    if !l.rows.is_empty() && crate::cockpit::inflate(panel, 8).contains(pos) {
                        let v = event.amount_v120(Axis::Vertical).map(|v| v / 120.0).unwrap_or_else(|| amount(Axis::Vertical) / 15.0);
                        l.wheel += v as f32;
                        let rows = l.wheel.trunc();
                        if rows != 0.0 {
                            l.wheel -= rows;
                            l.scroll(rows as i32);
                            self.needs_redraw = true;
                        }
                        return;
                    }
                }
                // the settings page takes the windshield, the wheel too
                if self.settings.is_some() {
                    let v = event.amount_v120(Axis::Vertical).map(|v| v / 120.0).unwrap_or_else(|| amount(Axis::Vertical) / 60.0);
                    self.settings_scroll(v);
                    return;
                }
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }

    /// A click or a finger at `pos`: the cockpit's own things. False when the app there gets it.
    pub fn press(&mut self, pos: smithay::utils::Point<i32, smithay::utils::Logical>) -> bool {
        // in the switcher a click picks a card (or just closes it)
        if self.switcher.is_some() {
            let cards = self.layout.switcher_cards(self.gears.len());
            if let Some(i) = cards.iter().position(|c| c.contains(pos)) {
                self.switcher = Some(i);
            }
            self.switch_commit();
            return true;
        }
        // the drive line's results: a click starts that row
        if let Some(l) = &self.launcher {
            let (_, rows) = self.layout.results(&l.rows, l.view());
            if let Some(&(i, _, r)) = rows.iter().find(|(_, _, r)| r.contains(pos)) {
                let delete = l.rows.get(i).is_some_and(|row| row.end_button().is_some()) && crate::cockpit::chat_delete_rect(&r).contains(pos);
                if let Some(l) = self.launcher.as_mut() {
                    // (another row was asking: it stops asking)
                    if l.selected != i {
                        l.move_sel(0);
                    }
                    l.selected = i;
                }
                if delete {
                    self.launcher_delete();
                } else {
                    self.launch_selected();
                }
                return true;
            }
        }
        // the login screen: the power button, the tabs (who, which session), the clock
        if self.greeter.is_some() {
            let names = self.gear_names();
            match crate::cockpit::dash_hit(&self.text, &self.layout, &self.chrome, &names, pos) {
                Some(DashHit::Power) => self.toggle_power(),
                Some(DashHit::Gauge(crate::cockpit::Gauge::Clock)) => self.toggle_calendar(),
                _ => {
                    if self.calendar.is_some() && self.calendar_click(pos) {
                        return true;
                    }
                    self.close_calendar();
                    if !self.greeter_click(pos) {
                        self.close_launcher();
                    }
                }
            }
            return true;
        }
        // the clock's calendar: its own clicks; one anywhere else (but the clock) closes it
        if self.calendar.is_some() {
            if self.calendar_click(pos) {
                return true;
            }
            let names = self.gear_names();
            if crate::cockpit::dash_hit(&self.text, &self.layout, &self.chrome, &names, pos) != Some(DashHit::Gauge(crate::cockpit::Gauge::Clock)) {
                self.close_calendar();
            }
        }
        // the dash never passes clicks to apps
        let names: Vec<String> = self.gear_names();
        if self.layout.dash.contains(pos) && !self.full_shown() {
            match crate::cockpit::dash_hit(&self.text, &self.layout, &self.chrome, &names, pos) {
                Some(DashHit::Gear(i)) => {
                    self.close_launcher();
                    self.select(i);
                    self.tab_drag = Some((i, pos.x as f64));
                }
                Some(DashHit::Drive) if self.launcher.is_none() && self.showing_note().is_some() => {
                    let id = self.showing_note().unwrap();
                    self.open_note(id);
                }
                Some(DashHit::Add) | Some(DashHit::Drive) => self.toggle_launcher(),
                // AXEL's light: open him (again: close)
                Some(DashHit::Axel) if self.launcher.as_ref().is_some_and(|l| l.axel_only) => self.close_launcher(),
                Some(DashHit::Axel) => {
                    if self.launcher.is_none() {
                        self.toggle_launcher();
                    }
                    // the drive line, AXEL's only: no list, "Ask AXEL..."; his light glows while he listens
                    if let Some(l) = self.launcher.as_mut() {
                        l.axel_first = true;
                        l.axel_only = true;
                        l.filter();
                    }
                }
                Some(DashHit::Gauge(g)) => self.gauge_clicked(g),
                Some(DashHit::Power) => self.toggle_power(),
                Some(DashHit::Claude) => self.toggle_claude(),
                Some(DashHit::Settings) => {
                    self.close_launcher();
                    self.toggle_settings();
                }
                // an empty part of the dash: twice quickly makes it see-through (or solid again)
                None => {
                    self.close_launcher();
                    let now = std::time::Instant::now();
                    match self.dash_click.take() {
                        Some(t) if now - t < std::time::Duration::from_millis(400) => self.toggle_dash_clear(),
                        _ => self.dash_click = Some(now),
                    }
                }
            }
            return true;
        }
        if self.launcher.is_some() {
            self.close_launcher();
        }
        // the settings page: its controls, and it swallows the click
        if self.settings.is_some() {
            self.settings_click(pos);
            return true;
        }
        // a click in the other seat moves the keyboard there
        let (driver, pass) = self.layout.seats(self.passenger.is_some());
        if let Some(p) = pass {
            let right = p.contains(pos);
            if (right || driver.contains(pos)) && right != self.focus_right {
                self.focus_right = right;
                self.show_current();
            }
        }
        false
    }

    /// Locked: keys and the pointer go to the lock program only. Ctrl+Alt+Fn still switches
    /// consoles; Super+L starts the lock program again if it went away.
    fn locked_input<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event, .. } => {
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time_msec(&event);
                let pressed = event.state() == KeyState::Pressed;
                let keyboard = self.seat.get_keyboard().unwrap();
                let action = keyboard.input::<Action, _>(self, event.key_code(), event.state(), serial, time, |state, mods, handle| {
                    if !pressed {
                        return FilterResult::Forward;
                    }
                    let s = handle.modified_sym().raw();
                    if (Keysym::XF86_Switch_VT_1.raw()..=Keysym::XF86_Switch_VT_12.raw()).contains(&s) {
                        return FilterResult::Intercept(Action::Console((s - Keysym::XF86_Switch_VT_1.raw() + 1) as i32));
                    }
                    let held = if state.mod_super { mods.logo } else { mods.alt };
                    let raw = handle.raw_latin_sym_or_raw_current_sym().unwrap_or(handle.modified_sym());
                    if held && raw == Keysym::l && state.lock.live_surface().is_none() {
                        return FilterResult::Intercept(Action::Lock);
                    }
                    FilterResult::Forward
                });
                if let Some(a @ (Action::Console(_) | Action::Lock)) = action {
                    self.run_action(a);
                }
            }
            InputEvent::PointerMotionAbsolute { event, .. } => {
                let size = self.layout.size;
                let pos = event.position_transformed((size.w, size.h).into());
                self.locked_pointer(pos, event.time_msec());
            }
            InputEvent::PointerMotion { event, .. } => {
                let pointer = self.seat.get_pointer().unwrap();
                let mut pos = pointer.current_location() + event.delta();
                let size = self.layout.size;
                pos.x = pos.x.clamp(0.0, (size.w - 1) as f64);
                pos.y = pos.y.clamp(0.0, (size.h - 1) as f64);
                self.locked_pointer(pos, event.time_msec());
            }
            InputEvent::PointerButton { event, .. } => {
                let pointer = self.seat.get_pointer().unwrap();
                let serial = SERIAL_COUNTER.next_serial();
                pointer.button(
                    self,
                    &ButtonEvent { button: event.button_code(), state: event.state(), serial, time: event.time_msec() },
                );
                pointer.frame(self);
            }
            _ => {}
        }
    }

    fn locked_pointer(&mut self, pos: smithay::utils::Point<f64, smithay::utils::Logical>, time: u32) {
        if self.draw_cursor {
            self.needs_redraw = true;
        }
        let under = self.lock_surface_under();
        let pointer = self.seat.get_pointer().unwrap();
        pointer.motion(self, under, &MotionEvent { location: pos, serial: SERIAL_COUNTER.next_serial(), time });
        pointer.frame(self);
    }

    /// A mouse button: the seam, the dash and the cockpit's own places first, then the app under the pointer.
    pub fn button(&mut self, code: u32, state: ButtonState, time: u32) {
        let pointer = self.seat.get_pointer().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        let pos = pointer.current_location().to_i32_round();
        if state == ButtonState::Pressed {
            self.ignition_hurry();
        }

        // (the app never saw this press, so not its end either)
        if state == ButtonState::Released && self.seam_release(Some(pointer.current_location())) {
            return;
        }
        if state == ButtonState::Pressed && !pointer.is_grabbed() && self.on_seam(pos, crate::seam::MOUSE) {
            self.seam_take(pointer.current_location());
            return;
        }
        if state == ButtonState::Released && self.tab_drag.take().is_some() {
            self.needs_redraw = true;
        }
        if state == ButtonState::Pressed && !pointer.is_grabbed() && self.press(pos) {
            return;
        }

        pointer.button(
            self,
            &ButtonEvent { button: code, state: state, serial, time: time },
        );
        pointer.frame(self);
    }

    /// The pointer moved to `pos`: hover states, then tell the app under it.
    pub fn pointer_to(&mut self, pos: smithay::utils::Point<f64, smithay::utils::Logical>, time: u32) {
        // a gear tab held and dragged along the dash: it takes the place of the tab it is over
        if let Some((from, x0)) = self.tab_drag {
            if (pos.x - x0).abs() > 6.0 {
                let names: Vec<String> = self.gear_names();
                let tabs = crate::cockpit::gear_tabs(&self.text, &self.layout, &names);
                let x = pos.x as i32;
                let to = tabs[..names.len()]
                    .iter()
                    .position(|(r, _)| x < r.loc.x + r.size.w)
                    .unwrap_or(names.len().saturating_sub(1));
                if to != from {
                    self.move_gear(from, to);
                    self.tab_drag = Some((to, pos.x));
                }
            }
        }
        // the line between two apps: held, it follows; the apps don't hear of it
        if self.seam.held.is_some() {
            self.seam_drag(pos);
        }
        let on_seam = self.on_seam(pos.to_i32_round(), crate::seam::MOUSE);
        if on_seam != self.seam.hover {
            self.seam.hover = on_seam;
            self.needs_redraw = true;
        }
        if self.calendar.is_some() {
            self.calendar_hover(pos.to_i32_round());
        }
        // which dash tab the pointer is on (for the gear's mirror)
        let names: Vec<String> = self.gear_names();
        let hit = crate::cockpit::dash_hit(&self.text, &self.layout, &self.chrome, &names, pos.to_i32_round());
        let hover = match hit.filter(|_| !self.full_shown()) {
            Some(DashHit::Gear(i)) => Some(i),
            Some(DashHit::Add) => Some(names.len()),
            _ => None,
        };
        let on_power = self.layout.power_button().contains(pos.to_i32_round());
        if on_power != self.hover_power {
            self.hover_power = on_power;
            self.needs_redraw = true;
        }
        let on_claude = self.layout.claude_button().contains(pos.to_i32_round());
        if on_claude != self.hover_claude {
            self.hover_claude = on_claude;
            self.needs_redraw = true;
        }
        let on_settings = self.layout.settings_button().contains(pos.to_i32_round());
        if on_settings != self.hover_settings {
            self.hover_settings = on_settings;
            self.needs_redraw = true;
        }
        if hover != self.hover {
            if hover.is_some() && self.hover.is_none() {
                self.chrome.hover_at = std::time::Instant::now();
            }
            self.hover = hover;
            self.needs_redraw = true;
        }
        if self.draw_cursor {
            self.needs_redraw = true;
        }
        let under = self.surface_under(pos).filter(|_| self.seam.held.is_none());
        let pointer = self.seat.get_pointer().unwrap();
        pointer.motion(self, under, &MotionEvent { location: pos, serial: SERIAL_COUNTER.next_serial(), time });
        pointer.frame(self);
    }

    fn run_action(&mut self, action: Action) {
        tracing::debug!("action {action:?}");
        match action {
            Action::Nothing => {}
            Action::Launcher => self.toggle_launcher(),
            Action::LauncherClose => self.close_launcher(),
            Action::Calendar(k) => self.calendar_key(k),
            Action::Greet(k) => self.greeter_key(k),
            Action::LauncherGo => self.launch_selected(),
            Action::LauncherDelete => {
                self.launcher_delete();
            }
            Action::LauncherBack | Action::LauncherMove(_) | Action::LauncherChar(_) => {
                if let Some(l) = self.launcher.as_mut() {
                    match action {
                        Action::LauncherBack => l.backspace(),
                        Action::LauncherMove(d) => l.move_sel(d),
                        Action::LauncherChar(c) => l.type_char(c),
                        _ => {}
                    }
                }
                if !matches!(action, Action::LauncherMove(_)) {
                    self.find_files();
                }
                self.needs_redraw = true;
            }
            Action::SwitchCancel => {
                self.switcher = None;
                self.needs_redraw = true;
            }
            Action::Passenger => self.toggle_passenger(),
            Action::Seam(by) => self.seam_nudge(by),
            Action::OtherSeat => self.other_seat(),
            Action::Terminal => self.spawn_terminal(),
            Action::Close => self.close_current(),
            Action::Next => self.switch_step(1),
            Action::Prev => self.switch_step(-1),
            Action::Gear(i) => {
                self.switcher = None;
                self.select(i);
            }
            Action::Volume(d) => self.change_volume(d),
            Action::Mute => self.toggle_mute(),
            Action::Brightness(d) => self.change_brightness(d),
            Action::Settings => self.toggle_settings(),
            Action::Claude => self.open_claude(),
            Action::ClaudeList => self.toggle_claude(),
            Action::Home => self.toggle_home(),
            Action::Dashboard => self.toggle_dashboard(),
            Action::Wallpaper(step) => self.next_wallpaper(step),
            Action::Listen => self.axel_listen(),
            Action::Media(what) => crate::mpris::send(what),
            Action::Messages => self.toggle_messages(),
            Action::Bind(k) => self.run_bind(k),
            Action::Keys => match self.settings.as_ref().is_some_and(|s| s.section == crate::settings::KEYS) {
                true => self.close_settings(),
                false => self.open_settings(crate::settings::KEYS),
            },
            Action::Power => self.toggle_power(),
            Action::Screens => self.next_screens(),
            Action::Radio(r) => self.toggle_radio(r),
            Action::Full => self.toggle_full(),
            Action::Lock => self.lock_screen(),
            Action::Screenshot => self.screenshot(),
            Action::Console(vt) => {
                if let Some(crate::render::Backend::Udev(u)) = self.backend.as_mut() {
                    u.change_vt(vt);
                }
            }
            Action::SettingsKey(k) => self.settings_key(k),
            Action::Quit => {
                self.remember_drive_now();
                self.log_out()
            }
        }
    }
}

/// Apps that take a shorter stride per wheel notch than Firefox (132 px), and how much further to send them.
/// (Empty since Glyde Browser is built from Firefox; the first one, on WebKit, moved 83 px and got 1.6.)
const WHEEL_BOOST: &[(&str, f64)] = &[];

/// How much further a wheel notch goes in an app, so every app scrolls about as far as Firefox does.
fn wheel_boost(app_id: &str) -> f64 {
    WHEEL_BOOST.iter().find(|(id, _)| *id == app_id).map_or(1.0, |(_, b)| *b)
}
