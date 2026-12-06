//! Older apps that only speak X11 (VLC, some games). `xwayland-satellite`, when installed,
//! shows them as ordinary Wayland windows, so to the cockpit they are gears like any other.
//! Glyde only holds the X display's door: nothing runs until an app knocks on it.

use std::{
    io::Write,
    os::{
        fd::{AsRawFd, RawFd},
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixListener},
        unix::process::CommandExt,
    },
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use smithay::reexports::calloop::{
    channel::{self, Event, Sender},
    generic::Generic,
    timer::{TimeoutAction, Timer},
    Interest, Mode, PostAction, RegistrationToken,
};

use smithay::reexports::wayland_server::Resource;

use crate::Desk;

/// How long X11 may run with none of its windows open, and how often that's looked at
const IDLE: Duration = Duration::from_secs(60);
const IDLE_LOOK: Duration = Duration::from_secs(20);

pub struct X11 {
    /// ":0"
    pub display: String,
    lock: PathBuf,
    socket: PathBuf,
    doors: Vec<UnixListener>,
    watching: Vec<RegistrationToken>,
    ended: Sender<()>,
    started: Option<Instant>,
    /// xwayland-satellite's process while it runs
    pid: Option<u32>,
}

impl Drop for X11 {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_file(&self.lock);
    }
}

/// Claim the first free X display: its lock file and its two sockets.
fn claim() -> Option<(String, PathBuf, PathBuf, Vec<UnixListener>)> {
    for n in 0..32 {
        let lock = PathBuf::from(format!("/tmp/.X{n}-lock"));
        // a lock whose owner is gone counts as free
        if let Ok(text) = std::fs::read_to_string(&lock) {
            let alive = text.trim().parse::<i32>().is_ok_and(|p| std::path::Path::new(&format!("/proc/{p}")).exists());
            if alive || std::fs::remove_file(&lock).is_err() {
                continue;
            }
        }
        let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).open(&lock) else { continue };
        let _ = writeln!(f, "{:>10}", std::process::id());
        let _ = std::fs::create_dir("/tmp/.X11-unix");
        let socket = PathBuf::from(format!("/tmp/.X11-unix/X{n}"));
        let name = socket.to_string_lossy().into_owned();
        let hidden = SocketAddr::from_abstract_name(name.as_bytes()).and_then(|a| UnixListener::bind_addr(&a));
        let Ok(hidden) = hidden else {
            let _ = std::fs::remove_file(&lock);
            continue;
        };
        let _ = std::fs::remove_file(&socket);
        let Ok(plain) = UnixListener::bind(&socket) else {
            let _ = std::fs::remove_file(&lock);
            continue;
        };
        return Some((format!(":{n}"), lock, socket, vec![hidden, plain]));
    }
    None
}

impl Desk {
    pub fn init_x11(&mut self) {
        if !crate::state::which("xwayland-satellite") {
            tracing::info!("x11: xwayland-satellite isn't installed, X11-only apps won't open");
            return;
        }
        let Some((name, lock, socket, doors)) = claim() else {
            tracing::warn!("x11: no free display");
            return;
        };
        let (ended, rx) = channel::channel();
        let _ = self.loop_handle.insert_source(rx, |event, _, state| {
            if let Event::Msg(()) = event {
                state.x11_ended();
            }
        });
        tracing::info!("x11: {name}, started when needed");
        self.x11 = Some(X11 { display: name, lock, socket, doors, watching: Vec::new(), ended, started: None, pid: None });
        self.x11_watch();
    }

    /// Wait at the doors for the first X11 app.
    fn x11_watch(&mut self) {
        let Some(x) = self.x11.as_mut() else { return };
        for d in &x.doors {
            let Ok(d) = d.try_clone() else { continue };
            let source = Generic::new(d, Interest::READ, Mode::Level);
            let token = self.loop_handle.insert_source(source, |_, _, state: &mut Desk| {
                state.x11_start();
                Ok(PostAction::Continue)
            });
            if let Ok(t) = token {
                x.watching.push(t);
            }
        }
    }

    fn x11_start(&mut self) {
        let Some(x) = self.x11.as_mut() else { return };
        for t in x.watching.drain(..) {
            self.loop_handle.remove(t);
        }
        let fds: Vec<RawFd> = x.doors.iter().map(|d| d.as_raw_fd()).collect();
        let mut c = Command::new("xwayland-satellite");
        c.arg(&x.display);
        for fd in &fds {
            c.args(["-listenfd", &fd.to_string()]);
        }
        c.env("WAYLAND_DISPLAY", &self.socket_name).env_remove("DISPLAY").env("RUST_LOG", "warn");
        // Safety: only fcntl (async-signal-safe) between fork and exec; the fds stay open in us
        unsafe {
            c.pre_exec(move || {
                for fd in &fds {
                    if libc::fcntl(*fd, libc::F_SETFD, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        let mut watch = None;
        match c.spawn() {
            Ok(mut child) => {
                tracing::info!("x11: started for an app");
                x.started = Some(Instant::now());
                x.pid = Some(child.id());
                watch = Some(child.id());
                let ended = x.ended.clone();
                std::thread::spawn(move || {
                    let _ = child.wait();
                    let _ = ended.send(());
                });
            }
            Err(e) => tracing::warn!("x11: {e}"),
        }
        if let Some(pid) = watch {
            self.x11_watch_idle(pid);
        }
    }

    /// X11 left running without any of its windows costs about 56 MB: after `IDLE` with none, it
    /// is stopped, and the next X11 app starts it again (its doors stay ours).
    fn x11_watch_idle(&mut self, pid: u32) {
        let mut empty = 0;
        let _ = self.loop_handle.insert_source(Timer::from_duration(IDLE_LOOK), move |_, _, state| {
            if state.x11.as_ref().and_then(|x| x.pid) != Some(pid) {
                return TimeoutAction::Drop;
            }
            let shown = state.gears.iter().any(|w| {
                w.toplevel()
                    .and_then(|t| t.wl_surface().client())
                    .and_then(|c| c.get_credentials(&state.display_handle).ok())
                    .is_some_and(|c| c.pid as u32 == pid)
            });
            empty = if shown { 0 } else { empty + 1 };
            if empty * IDLE_LOOK.as_secs() >= IDLE.as_secs() {
                tracing::info!("x11: no X11 windows for a while, stopped until the next one");
                unsafe { libc::kill(pid as i32, libc::SIGTERM) };
                return TimeoutAction::Drop;
            }
            TimeoutAction::ToDuration(IDLE_LOOK)
        });
    }

    fn x11_ended(&mut self) {
        if let Some(x) = self.x11.as_mut() {
            x.pid = None;
        }
        let Some(x) = self.x11.as_ref() else { return };
        // one that can't even start would be started forever
        if x.started.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            tracing::warn!("x11: ended right away, not tried again");
            self.x11 = None;
            return;
        }
        tracing::info!("x11: ended");
        self.x11_watch();
    }
}
