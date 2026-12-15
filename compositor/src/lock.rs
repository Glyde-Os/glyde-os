//! The screen lock. Glyde doesn't check passwords itself: a lock program (hyprlock or
//! swaylock) asks for it through the ext-session-lock protocol, and while the lock holds,
//! nothing of the desktop is drawn and no key or click reaches an app. Super+L locks; so do
//! `lock_after` quiet minutes (not while a video or call keeps the screen awake).
//! If the lock program dies, the screen stays locked: Super+L starts it again.

use std::time::{Duration, Instant};

use smithay::{
    delegate_idle_inhibit, delegate_session_lock,
    desktop::utils::send_frames_surface_tree,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::{
            protocol::{wl_output::WlOutput, wl_surface::WlSurface},
            Resource,
        },
    },
    utils::SERIAL_COUNTER,
    wayland::{
        idle_inhibit::IdleInhibitHandler,
        session_lock::{LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker},
    },
};

use crate::Desk;

pub struct Lock {
    pub state: SessionLockManagerState,
    /// the desktop is hidden (from the lock request until the unlock)
    pub on: bool,
    pub surface: Option<LockSurface>,
    /// apps asking the screen to stay awake (video, calls)
    pub inhibitors: Vec<WlSurface>,
    /// and those asking over D-Bus
    pub awake: crate::awake::Awake,
    pub last_input: Instant,
}

impl Lock {
    pub fn new(state: SessionLockManagerState) -> Self {
        Self { state, on: false, surface: None, inhibitors: Vec::new(), awake: Default::default(), last_input: Instant::now() }
    }

    /// A video or a call wants the screen on.
    pub fn kept_awake(&self) -> bool {
        !self.inhibitors.is_empty() || self.awake.wanted()
    }

    /// The lock program's surface, while it is alive.
    pub fn live_surface(&self) -> Option<&WlSurface> {
        self.surface.as_ref().filter(|s| s.alive()).map(|s| s.wl_surface())
    }
}

/// The lock program: the config's `lock`, else hyprlock or swaylock, whichever is installed.
fn lock_command(configured: &str) -> Option<String> {
    if !configured.is_empty() && configured != "auto" {
        return Some(configured.to_string());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let has = |p: &str| std::env::split_paths(&path).any(|d| d.join(p).is_file());
    if has("hyprlock") {
        // Glyde's own look: the user's copy, the installed one, or the one next to the source
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
        let conf = [
            home.join(".config/glyde/hyprlock.conf"),
            "/usr/local/share/glyde/hyprlock.conf".into(),
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../session/glyde-hyprlock.conf"),
        ]
        .into_iter()
        .find(|p| p.is_file());
        return Some(match conf {
            Some(c) => format!("hyprlock --config '{}'", c.display()),
            None => "hyprlock".into(),
        });
    }
    has("swaylock").then(|| "swaylock -f -c 0a0a0c".to_string())
}

pub fn init(handle: &smithay::reexports::calloop::LoopHandle<'static, Desk>) {
    // locking after quiet minutes (only as the real session: nested, the host locks)
    handle
        .insert_source(Timer::from_duration(Duration::from_secs(10)), |_, _, state| {
            let after = state.config.lock_after;
            state.lock.inhibitors.retain(|s| s.is_alive());
            if crate::nested().is_none()
                && after > 0
                && !state.lock.on
                && !state.lock.kept_awake()
                && state.lock.last_input.elapsed() > Duration::from_secs(after as u64 * 60)
            {
                tracing::info!("quiet for {after} min: locking");
                state.lock_screen();
            }
            // the screen off: half a minute after locking, or after `screen_off` quiet minutes
            let quiet = state.lock.last_input.elapsed();
            let off_after = match (state.lock.on, state.config.screen_off) {
                (true, _) => Some(Duration::from_secs(30)),
                (false, 0) => None,
                (false, m) => Some(Duration::from_secs(m as u64 * 60)),
            };
            if off_after.is_some_and(|d| quiet > d) && (state.lock.on || !state.lock.kept_awake()) {
                if let Some(crate::render::Backend::Udev(u)) = state.backend.as_mut() {
                    u.blank();
                }
            }
            TimeoutAction::ToDuration(Duration::from_secs(10))
        })
        .expect("lock timer");
}

impl Desk {
    /// Super+L: start the lock program (it asks us to lock).
    pub fn lock_screen(&mut self) {
        if self.lock.on && self.lock.live_surface().is_some() {
            return;
        }
        match lock_command(&self.config.lock) {
            Some(cmd) => {
                self.ignition_off();
                self.spawn_shell(&cmd)
            }
            None => self.say("No screen lock installed: install hyprlock or swaylock"),
        }
    }

    /// While locked: the lock program's surface under the pointer, nothing else.
    pub fn lock_surface_under(&self) -> Option<(WlSurface, smithay::utils::Point<f64, smithay::utils::Logical>)> {
        self.lock.live_surface().map(|s| (s.clone(), (0.0, 0.0).into()))
    }

    /// The leading screen became another one.
    pub fn lock_resize(&self) {
        if let Some(s) = self.lock.surface.as_ref().filter(|s| s.alive()) {
            let size = self.layout.size;
            s.with_pending_state(|p| p.size = Some((size.w as u32, size.h as u32).into()));
            s.send_configure();
        }
    }

    pub fn lock_send_frames(&self) {
        let (Some(output), Some(s)) = (self.output.as_ref(), self.lock.live_surface()) else { return };
        let now = self.start_time.elapsed();
        send_frames_surface_tree(s, output, now, Some(Duration::ZERO), |_, _| Some(output.clone()));
    }
}

impl SessionLockHandler for Desk {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.lock.state
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        tracing::info!("screen locked");
        self.lock.on = true;
        self.seam_release(None);
        self.docks.set_locked(true);
        self.lock.surface = None;
        // nothing of the desktop stays on screen, nothing keeps the keyboard
        self.launcher = None;
        self.voice.hush();
        self.settings = None;
        self.switcher = None;
        self.hover = None;
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.set_focus(self, None, SERIAL_COUNTER.next_serial());
        self.needs_redraw = true;
        // the real screen: draw the empty frame now (nested, the host asks for frames itself)
        if matches!(self.backend, Some(crate::render::Backend::Udev(_))) {
            self.render();
        }
        confirmation.lock();
    }

    fn unlock(&mut self) {
        tracing::info!("screen unlocked");
        self.lock.on = false;
        self.docks.set_locked(false);
        self.lock.surface = None;
        self.lock.last_input = Instant::now();
        self.ignition_start(true);
        self.show_current();
        self.needs_redraw = true;
    }

    fn new_surface(&mut self, surface: LockSurface, _output: WlOutput) {
        let size = self.layout.size;
        surface.with_pending_state(|s| s.size = Some((size.w as u32, size.h as u32).into()));
        surface.send_configure();
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.set_focus(self, Some(surface.wl_surface().clone()), SERIAL_COUNTER.next_serial());
        self.lock.surface = Some(surface);
        self.needs_redraw = true;
    }
}
delegate_session_lock!(Desk);

impl IdleInhibitHandler for Desk {
    fn inhibit(&mut self, surface: WlSurface) {
        self.lock.inhibitors.push(surface);
    }
    fn uninhibit(&mut self, surface: WlSurface) {
        self.lock.inhibitors.retain(|s| s != &surface);
    }
}
delegate_idle_inhibit!(Desk);
