use std::{ffi::OsString, process::Command, sync::Arc, time::Instant};

use smithay::{
    backend::{
        renderer::{damage::OutputDamageTracker, element::solid::SolidColorBuffer},
    },
    desktop::{PopupManager, Space, Window, WindowSurfaceType},
    input::{Seat, SeatState},
    output::Output,
    reexports::{
        calloop::{generic::Generic, EventLoop, Interest, LoopHandle, Mode, PostAction},
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
            Display, DisplayHandle,
        },
    },
    utils::{Logical, Point},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        dmabuf::{DmabufGlobal, DmabufState},
        output::OutputManagerState,
        selection::data_device::DataDeviceState,
        shell::xdg::{decoration::XdgDecorationState, XdgShellState},
        shm::ShmState,
        socket::ListeningSocketSource,
    },
};

use crate::{
    cockpit::{Chrome, Layout},
    launcher::Launcher,
    shapes::Shapes,
    text::Text,
};

pub struct Desk {
    pub start_time: Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,
    /// gear names: the program running in each terminal, by client pid (see gears.rs)
    pub running_cache: std::cell::RefCell<std::collections::HashMap<i32, (std::time::Instant, Option<String>)>>,
    /// the names last drawn, so the gauges timer can redraw when one changes
    pub drawn_names: Vec<String>,
    pub running: bool,

    /// Only the windows visible in the windshield are mapped here (hit-testing, output enter/leave).
    pub space: Space<Window>,

    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub xdg_decoration_state: XdgDecorationState,
    pub shm_state: ShmState,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<Self>,
    pub data_device_state: DataDeviceState,
    /// GPU buffers from apps (zero-copy; GTK4, Firefox, games need it)
    pub dmabuf_state: DmabufState,
    pub dmabuf_global: Option<DmabufGlobal>,
    pub popups: PopupManager,
    pub seat: Seat<Self>,

    // ---- the cockpit
    /// Every app, in gear order. `current` is the one in the windshield.
    pub gears: Vec<Window>,
    /// apps that have not shown themselves yet (their parent isn't known before that)
    pub newcomers: Vec<Window>,
    /// apps just opened: when, and when their first picture came; from then they glide up into
    /// their seat (render.rs, GLIDE)
    pub arrivals: Vec<(Window, std::time::Instant, Option<std::time::Instant>)>,
    /// windows that belong to an app (file chooser, password box): over their app, centred
    pub dialogs: Vec<Window>,
    /// those that belong to no app: password windows and the like
    pub loose: Vec<WlSurface>,
    /// apps that asked for the whole screen
    pub full: Vec<WlSurface>,
    pub primary_selection_state: smithay::wayland::selection::primary_selection::PrimarySelectionState,
    pub activation_state: smithay::wayland::xdg_activation::XdgActivationState,
    /// clipboard tools (wl-copy, clipboard managers) copy and paste through these, with no window of their own
    pub data_control_state: smithay::wayland::selection::wlr_data_control::DataControlState,
    pub ext_data_control_state: smithay::wayland::selection::ext_data_control::DataControlState,
    /// the app driven before the current one: where a closing app hands the seat back
    pub came_from: Option<Window>,
    pub current: usize,
    pub layout: Layout,
    /// the leading screen in pixels, its width and height in mm (0: not known), and the scale
    /// everything is drawn at (scale.rs); `layout` is in logical units, pixels / scale
    pub pixels: smithay::utils::Size<i32, smithay::utils::Physical>,
    pub screen_mm: (i32, i32),
    pub scale: f64,
    pub chrome: Chrome,
    /// the period theme's pictures
    pub art: crate::era::Art,
    /// on the drive through time
    pub journey: Option<crate::journey::Journey>,
    /// Super in a real session; Alt when nested, because the host desktop keeps Super.
    pub mod_super: bool,
    /// Mod+Space: the app menu
    pub launcher: Option<Launcher>,
    /// While Mod is held after shifting: every gear as a card, this one picked
    pub switcher: Option<usize>,
    /// The gear beside the driver when the windshield is split
    pub passenger: Option<usize>,
    /// The keyboard is with the passenger
    pub focus_right: bool,
    /// The dash tab under the pointer (gear index; gears.len() is the "+" tab)
    pub hover: Option<usize>,
    /// A message in the drive line, and when it was said
    pub message: Option<Message>,
    /// notifications, newest first (see notify.rs)
    pub notes: Vec<crate::notify::Note>,
    /// messages come in since the list was last looked at
    pub unread: usize,
    /// to our notification server (its D-Bus connection runs on a thread of its own)
    pub bus: Option<futures_channel::mpsc::UnboundedSender<crate::notify::Told>>,
    /// looks for files for the drive line (see files.rs)
    pub finder: crate::files::Finder,
    pub config: crate::config::Config,
    pub axel: crate::axel::Axel,
    pub voice: crate::voice::Voice,
    pub lock: crate::lock::Lock,
    pub x11: Option<crate::x11::X11>,
    pub xdg_foreign_state: smithay::wayland::xdg_foreign::XdgForeignState,
    /// work for the meters' thread (sound, brightness)
    pub meters: Option<std::sync::mpsc::Sender<crate::gauges::Work>>,
    pub wallpaper: crate::wallpaper::Wallpaper,
    /// each app's icon, for its tab on the dash
    pub icons: crate::appicons::Icons,
    /// docks waiting to be let in (bolt)
    pub docks: crate::docks::Docks,
    /// timers, reminders, the calendar: signs on the road
    pub agenda: crate::agenda::Agenda,
    /// apps to seat as they arrive (AXEL's "pair", a trip): driver, passenger, since when
    pub seat_plan: Option<(String, Option<String>, std::time::Instant)>,
    /// the drive as last remembered (trips.rs)
    pub last_drive: Option<crate::trips::Trip>,
    /// the settings page, while open
    pub settings: Option<crate::settings::Settings>,
    /// the login screen (`glyde --greeter`)
    pub greeter: Option<crate::greeter::Greeter>,
    /// the clock's calendar, open
    pub calendar: Option<crate::calendar::Cal>,
    /// apps being got or removed (store.rs)
    pub store_jobs: Vec<crate::store::Job>,
    /// the pointer is on the dash's settings button
    pub hover_settings: bool,
    pub hover_claude: bool,
    pub hover_power: bool,
    pub touch: crate::touch::Touch,
    pub lid_closed: bool,
    /// keyboards whose lights (Caps Lock, Num Lock) follow the keyboard's state (libinput only)
    pub keyboards: Vec<smithay::reexports::input::Device>,
    pub radios: crate::radio::Radios,
    pub updates: crate::update::Updates,
    /// the apps are away: the open road
    pub home: bool,
    /// the last click on an empty part of the dash (two quickly: see-through)
    pub dash_click: Option<std::time::Instant>,
    /// a gear tab held down: which gear, and where the press began (x); dragged sideways it moves
    pub tab_drag: Option<(usize, f64)>,
    /// the line between two apps side by side
    pub seam: crate::seam::Seam,
    /// Super+W: a wallpaper change under way
    pub wall_change: Option<crate::wallpaper::WallChange>,
    pub drive: crate::road::Drive,
    pub ignition: crate::ignition::Ignition,
    pub music: crate::music::Music,
    pub weather: crate::weather::Weather,
    pub perf: crate::perf::Perf,
    /// the live wallpaper: its last step, and whether a timer waits for the next
    pub wall_at: std::time::Instant,
    pub wall_timer: bool,
    pub loop_handle: LoopHandle<'static, Desk>,
    pub text: Text,
    pub shapes: Shapes,
    /// reused colour blocks, so unchanged chrome causes no damage
    pub solids: Vec<SolidColorBuffer>,

    // ---- output
    pub output: Option<Output>,
    pub backend: Option<crate::render::Backend>,
    /// draw our own pointer (the real session; nested, the host draws it)
    pub draw_cursor: bool,
    pub damage_tracker: Option<OutputDamageTracker>,
    pub needs_redraw: bool,
    /// a redraw was asked from the host and hasn't come yet
    pub redraw_pending: bool,
}

impl Desk {
    pub fn new(event_loop: &mut EventLoop<'static, Self>, display: Display<Self>) -> Self {
        let dh = display.handle();

        let compositor_state = CompositorState::new::<Self>(&dh);
        let xdg_shell_state = XdgShellState::new::<Self>(&dh);
        let xdg_decoration_state = XdgDecorationState::new::<Self>(&dh);
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(&dh);
        smithay::wayland::idle_inhibit::IdleInhibitManagerState::new::<Self>(&dh);
        smithay::wayland::viewporter::ViewporterState::new::<Self>(&dh);
        crate::screencopy::init(&dh);
        let primary_selection_state = smithay::wayland::selection::primary_selection::PrimarySelectionState::new::<Self>(&dh);
        let xdg_foreign_state = smithay::wayland::xdg_foreign::XdgForeignState::new::<Self>(&dh);
        let activation_state = smithay::wayland::xdg_activation::XdgActivationState::new::<Self>(&dh);
        let data_control_state = smithay::wayland::selection::wlr_data_control::DataControlState::new::<Self, _>(
            &dh,
            Some(&primary_selection_state),
            trusted,
        );
        let ext_data_control_state = smithay::wayland::selection::ext_data_control::DataControlState::new::<Self, _>(
            &dh,
            Some(&primary_selection_state),
            trusted,
        );
        smithay::wayland::security_context::SecurityContextState::new::<Self, _>(&dh, trusted);
        smithay::wayland::fractional_scale::FractionalScaleManagerState::new::<Self>(&dh);
        smithay::wayland::cursor_shape::CursorShapeManagerState::new::<Self>(&dh);
        crate::lock::init(&event_loop.handle());
        let lock = crate::lock::Lock::new(smithay::wayland::session_lock::SessionLockManagerState::new::<Self, _>(&dh, trusted));

        let mut config = crate::config::Config::load();
        if crate::greeter::asked() {
            crate::greeter::wear_last_look(&mut config);
        }
        crate::era::set(&config.theme);
        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "seat0");
        let layout = keyboard_layout(&config);
        let xkb = smithay::input::keyboard::XkbConfig { layout: &layout, ..Default::default() };
        if seat.add_keyboard(xkb, 300, 30).is_err() {
            tracing::warn!("keyboard layout {layout:?} not found, using the default");
            seat.add_keyboard(Default::default(), 300, 30).unwrap();
        }
        seat.add_pointer();
        seat.add_touch();

        let socket_name = Self::init_wayland_listener(display, event_loop);
        crate::cockpit::set_accent(&config.accent);
        if crate::era::on() && crate::dress::may() {
            crate::era::install_fonts(&data_home());
        }
        let mod_super = mod_is_super(&config);

        Self {
            start_time: Instant::now(),
            socket_name,
            display_handle: dh,
            running_cache: Default::default(),
            drawn_names: Vec::new(),
            running: true,
            space: Space::default(),
            compositor_state,
            xdg_shell_state,
            xdg_decoration_state,
            shm_state,
            output_manager_state,
            seat_state,
            data_device_state,
            dmabuf_state: DmabufState::new(),
            dmabuf_global: None,
            popups: PopupManager::default(),
            seat,
            gears: Vec::new(),
            current: 0,
            layout: Layout::new((1280, 800).into(), false),
            pixels: (1280, 800).into(),
            screen_mm: (0, 0),
            scale: 1.0,
            chrome: Chrome::default(),
            art: Default::default(),
            journey: None,
            mod_super,
            launcher: None,
            switcher: None,
            passenger: None,
            focus_right: false,
            hover: None,
            message: None,
            notes: Vec::new(),
            unread: 0,
            bus: None,
            finder: crate::files::init(event_loop),
            config,
            axel: crate::axel::init(&event_loop.handle()),
            voice: crate::voice::init(&event_loop.handle()),
            lock,
            meters: None,
            x11: None,
            xdg_foreign_state,
            newcomers: Vec::new(),
            arrivals: Vec::new(),
            dialogs: Vec::new(),
            loose: Vec::new(),
            full: Vec::new(),
            primary_selection_state,
            activation_state,
            data_control_state,
            ext_data_control_state,
            came_from: None,
            wallpaper: crate::wallpaper::init(&event_loop.handle()),
            icons: crate::appicons::init(&event_loop.handle()),
            docks: crate::docks::init(&event_loop.handle()),
            agenda: crate::agenda::init(&event_loop.handle()),
            seat_plan: None,
            last_drive: None,
            settings: None,
            greeter: crate::greeter::init(&event_loop.handle()),
            calendar: None,
            store_jobs: Vec::new(),
            hover_settings: false,
            hover_claude: false,
            hover_power: false,
            touch: Default::default(),
            lid_closed: false,
            keyboards: Vec::new(),
            radios: Default::default(),
            updates: Default::default(),
            home: false,
            dash_click: None,
            tab_drag: None,
            seam: Default::default(),
            wall_change: None,
            drive: Default::default(),
            ignition: Default::default(),
            music: Default::default(),
            weather: Default::default(),
            perf: Default::default(),
            wall_at: std::time::Instant::now(),
            wall_timer: false,
            loop_handle: event_loop.handle(),
            text: Text::load(),
            shapes: Shapes::default(),
            solids: Vec::new(),
            output: None,
            backend: None,
            draw_cursor: false,
            damage_tracker: None,
            needs_redraw: true,
            redraw_pending: false,
        }
    }

    fn init_wayland_listener(display: Display<Self>, event_loop: &mut EventLoop<Self>) -> OsString {
        let listening_socket = ListeningSocketSource::new_auto().unwrap();
        let socket_name = listening_socket.socket_name().to_os_string();
        let handle = event_loop.handle();

        handle
            .insert_source(listening_socket, |stream, _, state| {
                if let Err(e) = state
                    .display_handle
                    .insert_client(stream, Arc::new(ClientState::default()))
                {
                    tracing::warn!("client refused: {e}");
                }
            })
            .expect("wayland listener");

        handle
            .insert_source(Generic::new(display, Interest::READ, Mode::Level), |_, display, state| {
                // Safety: the display is never dropped while the loop runs
                unsafe {
                    display.get_mut().dispatch_clients(state).unwrap();
                }
                Ok(PostAction::Continue)
            })
            .expect("wayland display source");

        socket_name
    }

    /// The surface under the pointer, only inside the windshield.
    pub fn surface_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        if self.lock.on {
            return self.lock_surface_under();
        }
        self.space.element_under(pos).and_then(|(window, location)| {
            window
                .surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
                .map(|(s, p)| (s, (p + location).to_f64()))
        })
    }

    /// Apps use Wayland; X11 only when they can do nothing else (and our X11 is there, see x11.rs).
    fn command_env(&self, cmd: &mut Command) {
        let x11 = self.x11.as_ref();
        let (gdk, qt, sdl) = match x11 {
            Some(_) => ("wayland,x11", "wayland;xcb", "wayland,x11"),
            None => ("wayland", "wayland", "wayland"),
        };
        cmd.env("WAYLAND_DISPLAY", &self.socket_name)
            .env("XDG_CURRENT_DESKTOP", "Glyde")
            .env("GDK_BACKEND", gdk)
            .env("QT_QPA_PLATFORM", qt)
            .env("SDL_VIDEODRIVER", sdl)
            .env("MOZ_ENABLE_WAYLAND", "1")
            .env("ELECTRON_OZONE_PLATFORM_HINT", "wayland")
            // Open and Save windows through the portal, so they are Glyde's (glyde-picker)
            .env("GDK_DEBUG", "portals")
            .env("GTK_USE_PORTAL", "1")
            .env_remove("HYPRLAND_INSTANCE_SIGNATURE")
            .env("GLYDE_SOCKET", crate::ipc::socket_path());
        // Qt programs take GTK's colours where they can
        if self.config.dress && std::env::var_os("QT_QPA_PLATFORMTHEME").is_none() && std::path::Path::new("/usr/lib/qt6/plugins/platformthemes/libqgtk3.so").exists() {
            cmd.env("QT_QPA_PLATFORMTHEME", "gtk3");
        }
        // never the host's X server
        match x11 {
            Some(x) => cmd.env("DISPLAY", &x.display),
            None => cmd.env_remove("DISPLAY"),
        };
    }

    /// Start a program: `prog arg arg` (no shell).
    pub fn spawn(&self, cmd: &str) {
        // (the login screen starts nothing)
        if crate::greeter::on() {
            return;
        }
        let mut parts = cmd.split_whitespace();
        let Some(prog) = parts.next() else { return };
        let mut c = Command::new(prog);
        c.args(parts);
        self.command_env(&mut c);
        match c.spawn() {
            Ok(child) => reap(child),
            Err(e) => tracing::warn!("could not start {prog}: {e}"),
        }
    }

    /// Start a command line through sh (quotes, env assignments; what .desktop files need).
    pub fn spawn_shell(&self, cmd: &str) {
        if crate::greeter::on() {
            return;
        }
        let mut c = Command::new("sh");
        c.arg("-c").arg(cmd);
        self.command_env(&mut c);
        match c.spawn() {
            Ok(child) => reap(child),
            Err(e) => tracing::warn!("could not start {cmd}: {e}"),
        }
    }

    /// Start `prog` with exactly these arguments, in the folder `dir`.
    pub fn spawn_in(&self, dir: &std::path::Path, prog: &str, args: &[&str]) {
        if crate::greeter::on() {
            return;
        }
        let mut c = Command::new(prog);
        c.args(args).current_dir(dir);
        self.command_env(&mut c);
        match c.spawn() {
            Ok(child) => reap(child),
            Err(e) => tracing::warn!("could not start {prog}: {e}"),
        }
    }

    pub fn terminal_cmd(&self) -> String {
        std::env::var("GLYDE_TERMINAL").ok().unwrap_or_else(|| {
            let term = ["foot", "kitty", "alacritty", "weston-terminal"].into_iter().find(|t| which(t)).unwrap_or("foot");
            // foot in Glyde's look, unless the user has a foot.ini of their own
            if term == "foot" {
                if let Some(ini) = crate::term::foot_config() {
                    return format!("foot -c {}", ini.display());
                }
            }
            term.to_string()
        })
    }

    /// A terminal of its own: Glyde's foot greets with the PC's facts.
    pub fn spawn_terminal(&self) {
        let cmd = self.terminal_cmd();
        match crate::term::greeting().filter(|_| cmd.starts_with("foot -c ")) {
            Some(hello) => self.spawn_shell(&format!("{cmd} {hello}")),
            None => self.spawn(&cmd),
        }
    }
}

/// Collect a started program when it ends (else it lingers as a zombie process).
pub fn reap(mut child: std::process::Child) {
    let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
        let _ = child.wait();
    });
}

/// Running from the live USB (its writable space is small, and nothing on it is kept).
pub fn live() -> bool {
    std::path::Path::new("/run/archiso").exists()
}

/// ~/.local/share
pub fn data_home() -> std::path::PathBuf {
    std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| home().join(".local/share"))
}

pub fn home() -> std::path::PathBuf {
    std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| "/".into())
}

pub fn which(prog: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
        .unwrap_or(false)
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
    /// set for apps in a sandbox (Flatpak says so through wp_security_context)
    pub security_context: Option<smithay::wayland::security_context::SecurityContext>,
}

/// An app outside any sandbox. Sandboxed ones (apps from the Store, through Flatpak) don't get
/// what could spy or take over: pictures of the screen, the clipboard at any time, the lock.
pub fn trusted(client: &smithay::reexports::wayland_server::Client) -> bool {
    client.get_data::<ClientState>().is_none_or(|d| d.security_context.is_none())
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

/// A line in the drive line: said by the cockpit, or a notification (`note` = its id).
pub struct Message {
    pub text: String,
    pub until: Instant,
    pub note: Option<u32>,
}

/// Super or Alt for the shortcuts: the setting, else GLYDE_MOD, else Alt (nested).
fn mod_is_super(config: &crate::config::Config) -> bool {
    match config.mod_key.as_str() {
        "super" => true,
        "alt" => false,
        _ => std::env::var("GLYDE_MOD")
            .map(|m| m == "super")
            .unwrap_or_else(|_| crate::nested().is_none()),
    }
}

impl Desk {
    pub fn apply_mod_key(&mut self) {
        self.mod_super = mod_is_super(&self.config);
    }
}

/// The keyboard layout: the setting, else XKB_DEFAULT_LAYOUT, else the text console's keymap
/// (/etc/vconsole.conf: "et" is "ee" to xkb), else empty (xkb's default, us).
fn keyboard_layout(config: &crate::config::Config) -> String {
    if !config.keyboard.is_empty() {
        return config.keyboard.clone();
    }
    if let Ok(l) = std::env::var("XKB_DEFAULT_LAYOUT") {
        return l;
    }
    let console = std::fs::read_to_string("/etc/vconsole.conf").unwrap_or_default();
    let Some(map) = console.lines().find_map(|l| l.trim().strip_prefix("KEYMAP=")) else { return String::new() };
    let map = map.trim_matches('"');
    let base = map.split(['-', '_']).next().unwrap_or(map);
    match base {
        "et" => "ee",
        "uk" => "gb",
        "sg" | "sf" => "ch",
        "slovene" => "si",
        "cz" | "de" | "fr" | "fi" | "se" | "no" | "dk" | "es" | "it" | "pl" | "ru" | "ua" | "lt" | "lv" | "hu" | "pt" | "nl" | "be" | "us" => base,
        _ => "",
    }
    .to_string()
}

impl Desk {
    /// As the session: a password agent (for "this needs your password" prompts) and the
    /// commands in ~/.config/glyde/autostart, one per line (# comments).
    pub fn autostart(&self) {
        // Glyde's own first (its look); the others only where it isn't installed
        const AGENTS: &[&str] = &[
            "/usr/local/bin/glyde-polkit",
            "/usr/lib/polkit-gnome/polkit-gnome-authentication-agent-1",
            "/usr/lib/polkit-kde-authentication-agent-1",
            "/usr/libexec/polkit-mate-authentication-agent-1",
            "/usr/lib/hyprpolkitagent/hyprpolkitagent",
        ];
        if let Some(agent) = AGENTS.iter().find(|a| std::path::Path::new(a).is_file()) {
            self.spawn(agent);
        }
        // one app process warm and waiting, so Glyde's own apps open in a moment (after the start's rush)
        const WARM: &str = "/usr/local/lib/glyde/glyde_warm.py";
        if std::path::Path::new(WARM).is_file() {
            self.spawn(&format!("python3 {WARM} 4"));
        }
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
        let list = std::fs::read_to_string(home.join(".config/glyde/autostart")).unwrap_or_default();
        for line in list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            self.spawn_shell(line);
        }
    }
}
