//! Glyde Desktop — a cockpit-style Wayland compositor.
//!
//! Phase 1: runs as a window inside another Wayland desktop (winit backend).
//! One app fills the windshield, the others wait in their gears; the strip on top
//! holds the scanner, the dash at the bottom the gauges.

mod agenda;
mod appicons;
mod awake;
mod bench;
mod binds;
mod axel;
mod calendar;
mod claude;
mod cockpit;
mod config;
mod dress;
mod gauges;
mod gears;
mod greeter;
mod handlers;
mod hints;
mod ignition;
mod input;
mod ipc;
mod files;
mod launcher;
mod lock;
mod music;
mod journey;
mod mode;
mod mpris;
mod notify;
mod past;
mod perf;
mod power;
mod radio;
mod render;
mod road;
mod scale;
mod screencopy;
mod settings;
mod shapes;
mod shot;
mod state;
mod store;
mod term;
mod text;
mod touch;
mod trips;
mod udev;
mod update;
mod voice;
mod wallpaper;
mod weather;
mod docks;
mod era;
mod era_art;
mod seam;
mod report;
mod winit;
mod x11;

use std::time::Duration;

use smithay::reexports::{calloop::EventLoop, wayland_server::Display};

pub use state::Desk;

/// Inside another desktop? (its Wayland or X display), else Glyde is the session.
pub fn nested() -> Option<String> {
    std::env::var("WAYLAND_DISPLAY").or_else(|_| std::env::var("DISPLAY")).ok().filter(|s| !s.is_empty())
}

const HELP: &str = "\
Glyde: the desktop of Glyde OS.

  glyde msg <command>     talk to the running Glyde
  glyde --version         which Glyde this is
  glyde bench FILE.ppm    draw the road into a picture, without a screen

Started by the login screen as the session (glyde --session). Inside another desktop,
`glyde` alone opens a test Glyde in a window; -c COMMAND starts COMMAND in it.
";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // pictures are decoded in big blocks: those always go straight back to the system
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, 512 * 1024) };
    // `glyde msg <command>`: talk to the running compositor and exit
    let argv: Vec<String> = std::env::args().collect();
    if argv.get(1).map(String::as_str) == Some("bench") {
        return bench::run(&argv[2..]);
    }
    if argv.get(1).map(String::as_str) == Some("store-index") {
        std::process::exit(store::index_command());
    }
    if argv.get(1).map(String::as_str) == Some("msg") {
        println!("{}", ipc::send(&argv[2..].join(" "))?);
        return Ok(());
    }
    match argv.get(1).map(String::as_str) {
        Some("--help" | "-h" | "help") => {
            print!("{HELP}");
            return Ok(());
        }
        Some("--version" | "-V" | "version") => {
            println!("glyde {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        // what starts a desktop; anything else is a mistake, not a second desktop
        None | Some("--session" | "--greeter" | "-c" | "--command") => {}
        Some(other) => {
            eprintln!("glyde: unknown \"{other}\"\n\n{HELP}");
            std::process::exit(2);
        }
    }

    match tracing_subscriber::EnvFilter::try_from_default_env() {
        Ok(filter) => tracing_subscriber::fmt().with_env_filter(filter).init(),
        Err(_) => tracing_subscriber::fmt().with_env_filter("glyde=info,warn").init(),
    }

    let greeting = greeter::asked();
    if !greeting {
        past::bring(&config::folder());
    }
    if nested().is_none() && !greeting {
        past::undress(&config::folder());
    }
    let mut event_loop: EventLoop<Desk> = EventLoop::try_new()?;
    let display: Display<Desk> = Display::new()?;
    let mut state = Desk::new(&mut event_loop, display);
    // the car is dark from the very first picture (the start waits for the screen)
    if nested().is_none() {
        state.ignition_begin();
    }

    // started by hand inside a Glyde: its control socket is the outer one's, not ours to take
    if nested().is_some() && std::env::args().nth(1).as_deref() != Some("--session") {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
        std::env::set_var("GLYDE_SOCKET", std::path::Path::new(&dir).join("glyde-nested.sock"));
    }

    // inside another desktop: a window there; else Glyde is the session and owns the screen
    if nested().is_some() && std::env::args().nth(1).as_deref() != Some("--session") {
        winit::init_winit(&mut event_loop, &mut state)?;
    } else {
        udev::init_udev(&mut event_loop, &mut state)?;
    }
    let dressed = dress::may().then(config::folder).filter(|_| state.config.dress && !greeting);
    if let Some(base) = &dressed {
        dress::put_on(base);
        dress::use_icons(base, &state::data_home());
        dress::use_dark(base);
    }
    // AXEL's brain; none chosen yet: Settings > AXEL shows itself after the start
    if !greeting {
        state.brain_first_start();
    }
    // the road's program is made ready now rather than in the first frame
    state.prepare_road();
    gauges::init(&mut event_loop, &mut state);
    if !greeting {
        ipc::init(&mut event_loop);
        notify::init(&mut event_loop, &mut state);
        trips::init(&event_loop.handle());
        store::flatpak_env();
        store::init(&event_loop.handle());
        launcher::refresh_apps();
    }

    if !greeting && (nested().is_none() || std::env::var_os("GLYDE_X11").is_some()) {
        state.init_x11();
    }

    // `glyde -c <command>` starts that; else the desktop starts empty
    let mut args = std::env::args().skip(1).filter(|a| a != "--session");
    match (args.next().as_deref(), args.next()) {
        (Some("-c") | Some("--command"), Some(cmd)) => state.spawn_shell(&cmd),
        _ => {}
    }

    tracing::info!("Glyde running on {:?}", state.socket_name);
    // as the session: let D-Bus and systemd started apps find us
    if nested().is_none() && !greeting {
        // (and not by what the desktop before us left behind)
        let shown = if state.x11.is_some() { "DISPLAY " } else { "" };
        let gone = if state.x11.is_some() { "" } else { "DISPLAY " };
        state.spawn_shell(&format!(
            "systemctl --user unset-environment {gone}HYPRLAND_INSTANCE_SIGNATURE; \
             dbus-update-activation-environment --systemd {shown}WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE; \
             systemctl --user try-restart xdg-desktop-portal-gtk.service; \
             command -v xdg-user-dirs-update >/dev/null && LC_ALL=C.UTF-8 xdg-user-dirs-update"
        ));
        awake::init(state.lock.awake.clone());
        state.docks.start();
        state.autostart();
    }

    // Sleep until something happens; draw when something changed or moves. Nested, a frame
    // is drawn on the host's Redraw (nothing while the window is hidden); on the screen, right
    // away or after the frame on its way has been shown.
    while state.running {
        event_loop.dispatch(None::<Duration>, &mut state)?;
        let settings_rising =
            state.settings.as_ref().map(|s| s.opened.elapsed() < cockpit::RISE).unwrap_or(false);
        if state.needs_redraw || state.chrome.animating() || state.ignition.running() || state.wallpaper_due() || settings_rising || state.axel.busy || state.voice.state != crate::voice::State::Quiet {
            state.schedule_render();
        }
        let _ = state.display_handle.flush_clients();
    }
    if nested().is_none() && !greeting {
        dress::take_off(&config::folder());
        dress::stop_icons(&config::folder());
        dress::stop_dark(&config::folder());
    }
    Ok(())
}
