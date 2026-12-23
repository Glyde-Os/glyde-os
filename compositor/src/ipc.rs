//! Control socket: $XDG_RUNTIME_DIR/glyde.sock, one command per line.
//! AXEL drives the cockpit through it; `glyde msg <command>` sends one from a shell.
//!
//!   terminal | spawn <cmd> | next | prev | gear <n> | close | shot <path> | quit
//!   launcher [text] | key <text|up|down> | launch | switch next|prev|commit | escape
//!   power (the power list)
//!   claude | claudes (the conversations) | delete (the selected row)
//!   split | seat | hover <n> | say <text> | tap clock|vol|net|bat|ram|cpu | status
//!   settings [section] | skey up|down|left|right|enter|esc

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
};

use smithay::reexports::calloop::{generic::Generic, EventLoop, Interest, Mode, PostAction};

use crate::Desk;

/// GLYDE_SOCKET names another one: a nested Glyde must never take the session's.
pub fn socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("GLYDE_SOCKET") {
        return p.into();
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    PathBuf::from(dir).join("glyde.sock")
}

pub fn init(event_loop: &mut EventLoop<Desk>) {
    let path = socket_path();
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => return tracing::warn!("no control socket: {e}"),
    };
    listener.set_nonblocking(true).ok();
    event_loop
        .handle()
        .insert_source(Generic::new(listener, Interest::READ, Mode::Level), |_, listener, state| {
            while let Ok((stream, _)) = listener.accept() {
                stream.set_nonblocking(false).ok();
                stream.set_read_timeout(Some(std::time::Duration::from_millis(200))).ok();
                let mut reply = stream.try_clone().ok();
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    let answer = state.command(line.trim());
                    if let Some(r) = reply.as_mut() {
                        let _ = writeln!(r, "{answer}");
                    }
                }
            }
            Ok(PostAction::Continue)
        })
        .expect("control socket source");
}

/// Client side: `glyde msg next`
pub fn send(cmd: &str) -> std::io::Result<String> {
    let mut s = UnixStream::connect(socket_path())?;
    writeln!(s, "{cmd}")?;
    s.shutdown(std::net::Shutdown::Write)?;
    let mut out = String::new();
    BufReader::new(s).read_line(&mut out)?;
    Ok(out.trim().to_string())
}

impl Desk {
    pub fn command(&mut self, line: &str) -> String {
        let (cmd, arg) = line.split_once(' ').map(|(c, a)| (c, a.trim())).unwrap_or((line, ""));
        match cmd {
            "terminal" => self.spawn_terminal(),
            // another keyboard layout now ("keyboard ee"): the installer's choice, before a password is typed
            "keyboard" if !arg.is_empty() => {
                let Some(kb) = self.seat.get_keyboard() else { return "error no keyboard".into() };
                let xkb = smithay::input::keyboard::XkbConfig { layout: arg, ..Default::default() };
                if kb.set_xkb_config(self, xkb).is_err() {
                    return format!("error unknown layout {arg}");
                }
            }
            // one of AXEL's commands, as if he gave it ("do timer 5 tea"): for trying them out
            "do" if !arg.is_empty() => self.axel_do(arg),
            "agenda" => return format!("ok {}", self.agenda.text()),
            // ask AXEL, as if typed in the drive line
            "ask" if !arg.is_empty() => {
                self.ask_axel(arg);
            }
            // a picture (a path) or a live one by name, as Settings > Wallpaper would choose it
            // the dashboard stays on the road (on), or goes away after the start (off), as in Settings > Look
            "dashboard" if arg == "on" || arg == "off" => {
                self.config.dashboard = arg == "on";
                self.config.save();
                self.needs_redraw = true;
            }
            // what was open at the end comes back at the start (on), or not (off), as in Settings
            // AXEL's brain, as Settings > AXEL chooses it (its setup says so when it's done)
            "brain" if arg == "off" || crate::axel::Brain::from_name(arg).is_some() => {
                self.config.brain = arg.into();
                self.config.save();
                self.brain_sync();
                self.needs_redraw = true;
            }
            "resume" if arg == "on" || arg == "off" => {
                self.config.resume = arg == "on";
                self.config.save();
            }
            "journey" => return self.journey().into(),
            "theme" if arg.is_empty() => return self.config.theme.clone(),
            "theme" if crate::era::known(arg) => self.set_theme(arg),
            "theme" => return "error: today, 1900, 1910 or 1920".into(),
            "wallpaper" if arg == "next" || arg == "prev" => self.next_wallpaper(if arg == "next" { 1 } else { -1 }),
            "wallpaper" if !arg.is_empty() => {
                let p = std::path::PathBuf::from(arg);
                let w = if p.is_file() {
                    crate::config::Wall::Image(p)
                } else if crate::wallpaper::LIVE.iter().any(|l| l.0 == arg) {
                    crate::config::Wall::Live(arg.into())
                } else {
                    return "error: no such picture or live wallpaper".into();
                };
                self.config.wallpaper = w;
                self.config.theme_road = false;
                self.config.save();
                self.load_wallpaper();
                self.needs_redraw = true;
            }
            "lock" => self.lock_screen(),
            "claude" => self.open_claude(),
            "power" => self.toggle_power(),
            "screens" if arg.is_empty() => self.next_screens(),
            "screens" => self.set_screens(arg),
            "dashboard" => self.toggle_dashboard(),
            "scale" => self.set_scale(if crate::scale::parse(arg).is_some() { arg } else { "auto" }),
            // development: "mirror 1024 768 /tmp/m.ppm"
            "mirror" => {
                let mut w = arg.split_whitespace();
                let mut n = || w.next().and_then(|v| v.parse::<i32>().ok()).filter(|v| (64..8192).contains(v));
                if let (Some(x), Some(y)) = (n(), n()) {
                    let _ = self.shot_mirror(w.next().unwrap_or("/tmp/mirror.ppm"), x, y);
                }
            }
            "updated" => {
                self.look_for_updates(false);
                self.update_tick();
            }
            "wifi" => self.toggle_radio(crate::radio::Radio::Wifi),
            "bluetooth" => self.toggle_radio(crate::radio::Radio::Bluetooth),
            "home" => self.toggle_home(),
            "perf" => return self.perf.take(),
            "overtake" => self.drive.overtake(),
            "ignition" => self.ignition_start(arg == "short"),
            // development: "road rain 0.8"
            "road" => {
                let (k, v) = arg.split_once(' ').unwrap_or((arg, "0"));
                let v = v.parse().unwrap_or(0.0);
                match k {
                    "rain" => self.drive.test.rain = v,
                    "snow" => self.drive.test.snow = v,
                    "fog" => self.drive.test.fog = v,
                    "hour" => self.drive.test_hour = (v >= 0.0).then_some(v),
                    _ => return "error: road rain|snow|fog|hour <number> (hour -1: the real hour)".into(),
                }
                self.needs_redraw = true;
            }
            "claudes" => self.toggle_claude(),
            "screenshot" => self.screenshot(),
            "settings" => match arg.parse::<usize>() {
                Ok(i) if i < crate::settings::SECTIONS.len() => self.open_settings(i),
                _ => self.toggle_settings(),
            },
            "skey" => {
                use crate::settings::SettingsKey as K;
                let k = match arg {
                    "up" => K::Move(-1),
                    "down" => K::Move(1),
                    "left" => K::Side(-1),
                    "right" => K::Side(1),
                    "esc" => K::Close,
                    _ => K::Go,
                };
                self.settings_key(k);
            }
            "tap" => {
                use crate::cockpit::Gauge;
                let g = match arg {
                    "clock" => Gauge::Clock,
                    "bat" => Gauge::Bat,
                    "vol" => Gauge::Vol,
                    "net" => Gauge::Net,
                    "ram" => Gauge::Ram,
                    _ => Gauge::Cpu,
                };
                self.gauge_clicked(g);
            }
            "spawn" if !arg.is_empty() => self.spawn_shell(arg),
            "passenger" => self.toggle_passenger(),
            "other-seat" => self.other_seat(),
            "seats" => {
                let name = |i: usize| self.gears.get(i).map(crate::cockpit::window_app_id).unwrap_or_default();
                let right = self.passenger.map(name).unwrap_or_else(|| "-".into());
                let focus = if self.passenger.is_some() && self.focus_right { "right" } else { "left" };
                return format!("left {}, right {right}, focus {focus}", name(self.current));
            }
            "next" => self.shift(1),
            "prev" => self.shift(-1),
            "gear" => match arg.parse::<usize>() {
                Ok(n) if n >= 1 => self.select(n - 1),
                _ => return "error: gear <1..>".into(),
            },
            "close" => self.close_current(),
            "launcher" => {
                if self.launcher.is_none() {
                    self.toggle_launcher();
                }
                if let Some(l) = self.launcher.as_mut() {
                    arg.chars().for_each(|c| l.type_char(c));
                }
                self.find_files();
            }
            "launch" => self.launch_selected(),
            "switch" => match arg {
                "next" => self.switch_step(1),
                "prev" => self.switch_step(-1),
                "commit" => self.switch_commit(),
                _ => return "error: switch next|prev|commit".into(),
            },
            "say" if !arg.is_empty() => self.say(arg),
            "split" => self.toggle_passenger(),
            "seat" => self.other_seat(),
            "hover" => {
                self.hover = arg.parse::<usize>().ok().filter(|&n| n >= 1).map(|n| n - 1);
                self.chrome.hover_at = std::time::Instant::now();
                self.needs_redraw = true;
            }
            "key" if !arg.is_empty() => {
                // type into the open drive line: "key down", "key up", "key wheel"/"unwheel" (3 rows), or text
                if let Some(l) = self.launcher.as_mut() {
                    match arg {
                        "down" => l.move_sel(1),
                        "up" => l.move_sel(-1),
                        "wheel" => l.scroll(3),
                        "unwheel" => l.scroll(-3),
                        _ => arg.chars().for_each(|c| l.type_char(c)),
                    }
                    self.needs_redraw = true;
                    self.find_files();
                }
            }
            "delete" => self.launcher_delete(),
            "escape" => {
                self.launcher = None;
                self.switcher = None;
                self.needs_redraw = true;
            }
            "shot" if !arg.is_empty() => {
                if let Err(e) = self.shot(arg) {
                    return format!("error: {e}");
                }
            }
            // a mouse, for tests and films: "pointer 640 400" (logical place), "button left down" / "button right up"
            "pointer" => {
                let mut it = arg.split_whitespace().filter_map(|v| v.parse::<f64>().ok());
                let (Some(x), Some(y)) = (it.next(), it.next()) else { return "error: pointer X Y".into() };
                self.pointer_to((x, y).into(), self.start_time.elapsed().as_millis() as u32);
                self.needs_redraw = true;
            }
            "button" => {
                use smithay::backend::input::ButtonState;
                let mut it = arg.split_whitespace();
                let code = match it.next() { Some("right") => 0x111, Some("middle") => 0x112, _ => 0x110 };
                let state = if it.next() == Some("up") { ButtonState::Released } else { ButtonState::Pressed };
                self.button(code, state, self.start_time.elapsed().as_millis() as u32);
            }
            "status" => {}
            "quit" => self.running = false,
            _ => return format!("error: unknown command '{line}'"),
        }
        let names: Vec<String> = self.gear_names();
        format!(
            "ok gears={} current={} size={}x{} apps={:?}",
            self.gears.len(),
            self.current + 1,
            self.layout.size.w,
            self.layout.size.h,
            names
        )
    }
}
