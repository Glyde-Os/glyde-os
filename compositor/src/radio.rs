//! Wi-Fi and Bluetooth, in the drive line: the networks or devices around, Enter joins one,
//! Delete forgets it. Asked of NetworkManager and BlueZ over D-Bus, in threads, and only while
//! the list is open. A password goes over the bus and nowhere else: no command line, no log.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

use smithay::reexports::calloop::channel::{self, Event, Sender};
use zbus::{
    blocking::{connection::Builder, Connection},
    interface,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

use crate::{launcher::Launcher, Desk};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Radio {
    Wifi,
    Bluetooth,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lock {
    Open,
    Psk,
    Sae,
    Owe,
    /// a company's login, or WEP
    Other,
}

#[derive(Clone, Debug)]
pub struct Net {
    pub ssid: String,
    raw: Vec<u8>,
    pub strength: u8,
    pub lock: Lock,
    /// NetworkManager's own entry for it
    pub saved: Option<String>,
    pub active: bool,
    ap: String,
    dev: String,
    /// Delete was pressed once
    pub sure: bool,
}

#[derive(Clone, Debug)]
pub struct Device {
    pub path: String,
    adapter: String,
    pub name: String,
    pub kind: &'static str,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u8>,
    pub sure: bool,
}

/// What a list shows: None until it was read.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    /// there is such a radio (and the program that runs it)
    pub there: bool,
    pub on: bool,
    pub nets: Vec<Net>,
    pub devices: Vec<Device>,
}

/// A device asks whether it shows the same number.
#[derive(Clone, Debug)]
pub struct Pairing {
    pub name: String,
    pub code: String,
    answer: mpsc::Sender<bool>,
}

pub enum News {
    Seen(Radio, Seen),
    Say(String),
    /// the password was wrong, or is needed after all
    Ask(Net),
    /// a saved network wouldn't connect: its password once more makes a fresh entry
    Again(Net),
    Pair(Pairing),
    PairOver,
    /// for Settings > Network
    Status(Status),
}

/// How the computer is connected, for Settings > Network.
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub wifi_there: bool,
    pub wifi_on: bool,
    /// the network in use and its strength
    pub wifi_net: Option<(String, u8)>,
    /// a cable in use: its name
    pub wired: Option<String>,
    /// the address of the connection in use
    pub ip: Option<String>,
    pub bt_there: bool,
    pub bt_on: bool,
    pub bt_connected: Vec<String>,
}

/// Read it all (blocks: from a thread).
fn status() -> Status {
    let Ok(c) = bus() else { return Status::default() };
    let w = wifi(&c);
    let mut st = Status {
        wifi_there: w.there,
        wifi_on: w.on,
        wifi_net: w.nets.iter().find(|n| n.active).map(|n| (n.ssid.clone(), n.strength)),
        ..Default::default()
    };
    let nm = all(&c, NM, NM_PATH, NM);
    let primary = get_path(&nm, "PrimaryConnection");
    if primary.len() > 1 {
        let a = all(&c, NM, &primary, "org.freedesktop.NetworkManager.Connection.Active");
        if get::<String>(&a, "Type").as_deref() == Some("802-3-ethernet") {
            st.wired = get::<String>(&a, "Id");
        }
        let ip4 = get_path(&a, "Ip4Config");
        if ip4.len() > 1 {
            let cfg = all(&c, NM, &ip4, "org.freedesktop.NetworkManager.IP4Config");
            let data: Vec<HashMap<String, OwnedValue>> = get(&cfg, "AddressData").unwrap_or_default();
            st.ip = data.first().and_then(|d| get::<String>(d, "address"));
        }
    }
    let (b, _) = bluetooth(&c);
    st.bt_there = b.there;
    st.bt_on = b.on;
    st.bt_connected = b.devices.iter().filter(|d| d.connected).map(|d| d.name.clone()).collect();
    st
}


const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const BLUEZ: &str = "org.bluez";
const AGENT: &str = "/org/glyde/Agent";
/// How often an open list is read again.
const EVERY: Duration = Duration::from_millis(2500);

type Props = HashMap<String, OwnedValue>;

fn bus() -> zbus::Result<Connection> {
    Builder::system()?.method_timeout(Duration::from_secs(60)).build()
}

fn call<B, R>(c: &Connection, to: &str, path: &str, iface: &str, method: &str, body: &B) -> zbus::Result<R>
where
    B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    c.call_method(Some(to), path, Some(iface), method, body)?.body().deserialize()
}

fn all(c: &Connection, to: &str, path: &str, iface: &str) -> Props {
    call(c, to, path, "org.freedesktop.DBus.Properties", "GetAll", &(iface,)).unwrap_or_default()
}

fn set(c: &Connection, to: &str, path: &str, iface: &str, name: &str, v: Value<'_>) -> zbus::Result<()> {
    c.call_method(Some(to), path, Some("org.freedesktop.DBus.Properties"), "Set", &(iface, name, v)).map(|_| ())
}

fn get<T: TryFrom<OwnedValue>>(p: &Props, name: &str) -> Option<T> {
    T::try_from(p.get(name)?.try_clone().ok()?).ok()
}

fn get_path(p: &Props, name: &str) -> String {
    get::<OwnedObjectPath>(p, name).map(|o| o.to_string()).unwrap_or_default()
}

// ---- Wi-Fi

fn lock_of(flags: u32, wpa: u32, rsn: u32) -> Lock {
    let has = |bit: u32| (wpa | rsn) & bit != 0;
    if has(0x100) {
        Lock::Psk
    } else if has(0x400) {
        Lock::Sae
    } else if has(0x800) || has(0x1000) {
        Lock::Owe
    } else if has(0x200) || flags & 1 != 0 {
        Lock::Other
    } else {
        Lock::Open
    }
}

fn wifi_devices(c: &Connection) -> Vec<String> {
    let devs: Vec<OwnedObjectPath> = call(c, NM, NM_PATH, NM, "GetDevices", &()).unwrap_or_default();
    devs.into_iter()
        .map(|d| d.to_string())
        .filter(|d| get::<u32>(&all(c, NM, d, "org.freedesktop.NetworkManager.Device"), "DeviceType") == Some(2))
        .collect()
}

fn saved_nets(c: &Connection) -> HashMap<Vec<u8>, String> {
    let list: Vec<OwnedObjectPath> =
        call(c, NM, "/org/freedesktop/NetworkManager/Settings", "org.freedesktop.NetworkManager.Settings", "ListConnections", &())
            .unwrap_or_default();
    list.iter()
        .filter_map(|p| {
            let s: HashMap<String, Props> =
                call(c, NM, p.as_str(), "org.freedesktop.NetworkManager.Settings.Connection", "GetSettings", &()).ok()?;
            Some((get::<Vec<u8>>(s.get("802-11-wireless")?, "ssid")?, p.to_string()))
        })
        .collect()
}

fn wifi(c: &Connection) -> Seen {
    let nm = all(c, NM, NM_PATH, NM);
    let devs = wifi_devices(c);
    let mut seen = Seen { there: !devs.is_empty(), on: get(&nm, "WirelessEnabled").unwrap_or(false), ..Default::default() };
    if !seen.on {
        return seen;
    }
    let saved = saved_nets(c);
    for dev in devs {
        let w = "org.freedesktop.NetworkManager.Device.Wireless";
        let active = get_path(&all(c, NM, &dev, w), "ActiveAccessPoint");
        // in use only once it is all the way up
        let up = get::<u32>(&all(c, NM, &dev, "org.freedesktop.NetworkManager.Device"), "State") == Some(100);
        let aps: Vec<OwnedObjectPath> = call(c, NM, &dev, w, "GetAllAccessPoints", &()).unwrap_or_default();
        for ap in aps {
            let p = all(c, NM, ap.as_str(), "org.freedesktop.NetworkManager.AccessPoint");
            let Some(raw) = get::<Vec<u8>>(&p, "Ssid").filter(|s| !s.is_empty() && s[0] != 0) else { continue };
            let flag = |n| get::<u32>(&p, n).unwrap_or(0);
            let net = Net {
                ssid: String::from_utf8_lossy(&raw).into_owned(),
                strength: get(&p, "Strength").unwrap_or(0),
                lock: lock_of(flag("Flags"), flag("WpaFlags"), flag("RsnFlags")),
                saved: saved.get(&raw).cloned(),
                active: up && ap.as_str() == active,
                ap: ap.to_string(),
                dev: dev.clone(),
                raw,
                sure: false,
            };
            // one line for all the masts of a network: the one in use, else the strongest
            match seen.nets.iter_mut().find(|n| n.raw == net.raw) {
                Some(n) if !n.active && (net.active || net.strength > n.strength) => *n = net,
                Some(_) => {}
                None => seen.nets.push(net),
            }
        }
    }
    seen.nets.sort_by_key(|n| (!n.active, n.saved.is_none(), std::cmp::Reverse(n.strength)));
    seen
}

fn forget_net(c: &Connection, saved: &str) -> zbus::Result<()> {
    c.call_method(Some(NM), saved, Some("org.freedesktop.NetworkManager.Settings.Connection"), "Delete", &()).map(|_| ())
}

/// Join it; with a password when one was typed.
fn join(tx: &Sender<News>, net: Net, password: Option<String>) -> zbus::Result<()> {
    let c = bus()?;
    let say = |s: String| drop(tx.send(News::Say(s)));
    let (Ok(dev), Ok(ap)) = (ObjectPath::try_from(net.dev.as_str()), ObjectPath::try_from(net.ap.as_str())) else { return Ok(()) };
    // (listened to from before the start: the reason of a failure is gone in a moment)
    let device = zbus::blocking::Proxy::new(&c, NM, net.dev.clone(), "org.freedesktop.NetworkManager.Device")?;
    let changes = device.receive_signal("StateChanged")?;
    let mut made = None;
    let active: OwnedObjectPath = match (&net.saved, &password) {
        (Some(saved), None) => {
            let none = ObjectPath::from_static_str_unchecked("/");
            let saved = ObjectPath::try_from(saved.as_str())?;
            match call(&c, NM, NM_PATH, NM, "ActivateConnection", &(saved, &dev, none)) {
                Ok(a) => a,
                // the saved one won't even start (one brought from elsewhere): the password, afresh
                Err(e) if matches!(net.lock, Lock::Psk | Lock::Sae) => {
                    tracing::info!("wifi: saved {} won't start: {e}", net.ssid);
                    let _ = tx.send(News::Again(Net { saved: None, ..net }));
                    return Ok(());
                }
                Err(e) => return Err(e),
            }
        }
        _ => {
            // (a new password for a network that was saved with another)
            if let Some(old) = &net.saved {
                let _ = forget_net(&c, old);
            }
            let mut s: HashMap<&str, HashMap<&str, Value>> = HashMap::new();
            s.insert("connection", HashMap::from([("id", net.ssid.as_str().into()), ("type", "802-11-wireless".into())]));
            s.insert("802-11-wireless", HashMap::from([("ssid", Value::from(net.raw.clone())), ("mode", "infrastructure".into())]));
            let key = match net.lock {
                Lock::Sae => Some("sae"),
                Lock::Owe => Some("owe"),
                Lock::Psk => Some("wpa-psk"),
                _ => None,
            };
            if let Some(k) = key {
                let mut sec: HashMap<&str, Value> = HashMap::from([("key-mgmt", k.into())]);
                if let Some(p) = &password {
                    sec.insert("psk", p.as_str().into());
                }
                s.insert("802-11-wireless-security", sec);
            }
            let (conn, active): (OwnedObjectPath, OwnedObjectPath) =
                call(&c, NM, NM_PATH, NM, "AddAndActivateConnection", &(s, &dev, &ap))?;
            made = Some(conn.to_string());
            active
        }
    };
    let mut reason = 0;
    let mut begun = false;
    for m in changes {
        let Ok((now, _, why)) = m.body().deserialize::<(u32, u32, u32)>() else { continue };
        match now {
            // connected; to this one, unless another was picked meanwhile
            100 => {
                let d = all(&c, NM, &net.dev, "org.freedesktop.NetworkManager.Device");
                if get_path(&d, "ActiveConnection") == active.as_str() {
                    say(format!("Connected to {}", net.ssid));
                }
                return Ok(());
            }
            120 => {
                reason = why;
                break;
            }
            40..=90 => begun = true,
            // switched off, or the user's own wish
            0..=20 => return Ok(()),
            30 if begun => return Ok(()),
            _ => {}
        }
    }
    if let Some(m) = made {
        let _ = forget_net(&c, &m);
    }
    // no secrets, or the supplicant lost, failed or timed out: the password. A saved network that
    // fails for any other reason too: typing it again makes a fresh entry (the old one goes)
    let saved_failed = net.saved.is_some() && password.is_none();
    if (matches!(reason, 7..=11) || saved_failed) && matches!(net.lock, Lock::Psk | Lock::Sae) {
        tracing::info!("wifi: {} failed, reason {reason}: asking for the password", net.ssid);
        let left = if password.is_some() { None } else { net.saved.clone() };
        let again = saved_failed && !matches!(reason, 7..=11);
        let net = Net { saved: left, ..net };
        let _ = tx.send(if again { News::Again(net) } else { News::Ask(net) });
    } else {
        say(format!("Could not connect to {}", net.ssid));
    }
    Ok(())
}

// ---- Bluetooth

fn bluetooth(c: &Connection) -> (Seen, Vec<String>) {
    let objects: HashMap<OwnedObjectPath, HashMap<String, Props>> =
        call(c, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects", &()).unwrap_or_default();
    let mut seen = Seen::default();
    let mut adapters = Vec::new();
    for (path, ifaces) in &objects {
        if let Some(a) = ifaces.get("org.bluez.Adapter1") {
            seen.there = true;
            seen.on |= get(a, "Powered").unwrap_or(false);
            adapters.push(path.to_string());
        }
        let Some(d) = ifaces.get("org.bluez.Device1") else { continue };
        // only those that say a name
        let Some(name) = get::<String>(d, "Name").map(|n| get::<String>(d, "Alias").unwrap_or(n)) else { continue };
        let flag = |n| get::<bool>(d, n).unwrap_or(false);
        let (paired, connected) = (flag("Paired"), flag("Connected"));
        // and that are near, or ours
        if !paired && !connected && get::<i16>(d, "RSSI").is_none() {
            continue;
        }
        seen.devices.push(Device {
            path: path.to_string(),
            adapter: get_path(d, "Adapter"),
            name,
            kind: kind(&get::<String>(d, "Icon").unwrap_or_default()),
            paired,
            connected,
            battery: ifaces.get("org.bluez.Battery1").and_then(|b| get::<u8>(b, "Percentage")),
            sure: false,
        });
    }
    seen.devices.sort_by(|a, b| (!a.connected, !a.paired, &a.name).cmp(&(!b.connected, !b.paired, &b.name)));
    (seen, adapters)
}

fn kind(icon: &str) -> &'static str {
    match icon {
        i if i.starts_with("audio") => "sound",
        "input-keyboard" => "keyboard",
        "input-mouse" => "mouse",
        "input-gaming" => "game controller",
        i if i.starts_with("input") => "input",
        "phone" => "phone",
        "computer" => "computer",
        "printer" => "printer",
        _ => "",
    }
}

/// Answers for the device being paired; only while that pairing runs.
struct Agent {
    tx: Sender<News>,
    name: String,
}

impl Agent {
    fn ask(&self, code: String) -> zbus::fdo::Result<()> {
        let (answer, wait) = mpsc::channel();
        let _ = self.tx.send(News::Pair(Pairing { name: self.name.clone(), code, answer }));
        let yes = wait.recv_timeout(Duration::from_secs(30)).unwrap_or(false);
        let _ = self.tx.send(News::PairOver);
        if yes {
            Ok(())
        } else {
            Err(zbus::fdo::Error::AccessDenied("not the same".into()))
        }
    }
}

#[interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}
    fn cancel(&self) {
        let _ = self.tx.send(News::PairOver);
    }
    fn request_pin_code(&self, _device: OwnedObjectPath) -> String {
        "0000".into()
    }
    fn request_passkey(&self, _device: OwnedObjectPath) -> u32 {
        0
    }
    fn display_pin_code(&self, _device: OwnedObjectPath, pincode: String) {
        let _ = self.tx.send(News::Say(format!("Type {pincode} on {} and press Enter there", self.name)));
    }
    fn display_passkey(&self, _device: OwnedObjectPath, passkey: u32, _entered: u16) {
        let _ = self.tx.send(News::Say(format!("Type {passkey:06} on {} and press Enter there", self.name)));
    }
    fn request_confirmation(&self, _device: OwnedObjectPath, passkey: u32) -> zbus::fdo::Result<()> {
        self.ask(format!("{passkey:06}"))
    }
    fn request_authorization(&self, _device: OwnedObjectPath) -> zbus::fdo::Result<()> {
        self.ask(String::new())
    }
    fn authorize_service(&self, _device: OwnedObjectPath, _uuid: String) {}
}

fn device_call(c: &Connection, d: &Device, method: &str) -> zbus::Result<()> {
    c.call_method(Some(BLUEZ), d.path.as_str(), Some("org.bluez.Device1"), method, &()).map(|_| ())
}

fn connect(tx: &Sender<News>, d: &Device) -> zbus::Result<()> {
    let agent = Agent { tx: tx.clone(), name: d.name.clone() };
    let c = Builder::system()?.method_timeout(Duration::from_secs(90)).serve_at(AGENT, agent)?.build()?;
    if !d.paired {
        let m = "org.bluez.AgentManager1";
        let path = ObjectPath::from_static_str_unchecked(AGENT);
        c.call_method(Some(BLUEZ), "/org/bluez", Some(m), "RegisterAgent", &(&path, "KeyboardDisplay"))?;
        device_call(&c, d, "Pair")?;
        // it may come back by itself from now on
        let _ = set(&c, BLUEZ, &d.path, "org.bluez.Device1", "Trusted", true.into());
    }
    device_call(&c, d, "Connect")
}

/// In words, what BlueZ said.
fn excuse(name: &str, e: &zbus::Error) -> String {
    let s = e.to_string();
    let why = if s.contains("Authentication") || s.contains("not the same") {
        "the pairing was not accepted"
    } else if s.contains("page-timeout") || s.contains("ConnectionAttemptFailed") || s.contains("timeout") || s.contains("host-down") {
        "is it on and near?"
    } else if s.contains("profile-unavailable") {
        "nothing here can use it"
    } else if s.contains("InProgress") {
        "it is busy"
    } else {
        "put it in pairing mode and try again"
    };
    tracing::info!("bluetooth: {s}");
    format!("Could not connect {name}: {why}")
}

// ---- the list

/// Read the list again and again until it closes.
fn watch(radio: Radio, tx: Sender<News>, open: Arc<AtomicBool>) {
    let Ok(c) = bus() else {
        let _ = tx.send(News::Seen(radio, Seen::default()));
        return;
    };
    let mut round = 0;
    while open.load(Ordering::Relaxed) {
        let seen = match radio {
            Radio::Wifi => {
                let seen = wifi(&c);
                // look around now, and every now and then
                if seen.on && round % 5 == 0 {
                    for d in wifi_devices(&c) {
                        let none: HashMap<&str, Value> = HashMap::new();
                        let w = "org.freedesktop.NetworkManager.Device.Wireless";
                        let _ = c.call_method(Some(NM), d.as_str(), Some(w), "RequestScan", &(none,));
                    }
                }
                seen
            }
            Radio::Bluetooth => {
                let (seen, adapters) = bluetooth(&c);
                // (it stops looking when this connection ends)
                if seen.on {
                    for a in adapters {
                        let _ = c.call_method(Some(BLUEZ), a.as_str(), Some("org.bluez.Adapter1"), "StartDiscovery", &());
                    }
                }
                seen
            }
        };
        if tx.send(News::Seen(radio, seen)).is_err() {
            return;
        }
        round += 1;
        for _ in 0..10 {
            std::thread::sleep(EVERY / 10);
            if !open.load(Ordering::Relaxed) {
                return;
            }
        }
    }
}

#[derive(Default)]
pub struct Radios {
    tx: Option<Sender<News>>,
    open: Option<Arc<AtomicBool>>,
}

impl Desk {
    fn radio_tx(&mut self) -> Sender<News> {
        if let Some(tx) = &self.radios.tx {
            return tx.clone();
        }
        let (tx, rx) = channel::channel();
        let _ = self.loop_handle.insert_source(rx, |event, _, state: &mut Desk| {
            if let Event::Msg(n) = event {
                state.radio_news(n);
            }
        });
        self.radios.tx = Some(tx.clone());
        tx
    }

    /// NET on the dash, Super+N, or "wifi" / "bluetooth" in the drive line.
    pub fn toggle_radio(&mut self, radio: Radio) {
        let was_open = self.launcher.take().is_some_and(|l| l.radio == Some(radio));
        self.needs_redraw = true;
        if !was_open {
            self.open_radio(radio);
        }
    }

    pub fn open_radio(&mut self, radio: Radio) {
        self.switcher = None;
        self.launcher = Some(Launcher::open_radio(radio));
        self.chrome.launcher_at = std::time::Instant::now();
        self.needs_redraw = true;
        let tx = self.radio_tx();
        let open = Arc::new(AtomicBool::new(true));
        if let Some(old) = self.radios.open.replace(open.clone()) {
            old.store(false, Ordering::Relaxed);
        }
        std::thread::spawn(move || watch(radio, tx, open));
    }

    fn radio_news(&mut self, n: News) {
        match n {
            News::Seen(radio, seen) => match self.launcher.as_mut().filter(|l| l.radio == Some(radio)) {
                Some(l) => {
                    l.set_seen(seen);
                    self.needs_redraw = true;
                }
                // closed: nobody looks any more
                None => {
                    if self.launcher.as_ref().and_then(|l| l.radio).is_none() {
                        if let Some(o) = self.radios.open.take() {
                            o.store(false, Ordering::Relaxed);
                        }
                    }
                }
            },
            News::Say(s) => self.say(&s),
            News::Status(st) => {
                let watching = self.settings.as_ref().is_some_and(|s| s.section == crate::settings::NETWORK);
                if let Some(s) = self.settings.as_mut() {
                    s.net = Some(st);
                }
                self.needs_redraw = true;
                // while the page is open it stays current
                if watching {
                    let t = smithay::reexports::calloop::timer::Timer::from_duration(Duration::from_secs(3));
                    let _ = self.loop_handle.insert_source(t, |_, _, state: &mut Desk| {
                        if state.settings.as_ref().is_some_and(|s| s.section == crate::settings::NETWORK) {
                            state.network_look();
                        }
                        smithay::reexports::calloop::timer::TimeoutAction::Drop
                    });
                }
            }
            News::Again(net) => {
                self.say(&format!("{}: type its password once more", net.ssid));
                if self.launcher.as_ref().is_none_or(|l| l.radio == Some(Radio::Wifi) && l.secret.is_none() && l.query.is_empty()) {
                    self.ask_password(net);
                }
            }
            News::Ask(net) => {
                self.say(&format!("Wrong password for {}", net.ssid));
                // not over something else the user has begun
                if self.launcher.as_ref().is_none_or(|l| l.radio == Some(Radio::Wifi) && l.secret.is_none() && l.query.is_empty()) {
                    self.ask_password(net);
                }
            }
            News::Pair(p) => {
                if self.launcher.as_ref().is_none_or(|l| l.radio != Some(Radio::Bluetooth)) {
                    self.open_radio(Radio::Bluetooth);
                }
                if let Some(l) = self.launcher.as_mut() {
                    l.query.clear();
                    l.pairing = Some(p);
                    l.filter();
                }
                self.needs_redraw = true;
            }
            News::PairOver => {
                if let Some(l) = self.launcher.as_mut().filter(|l| l.pairing.is_some()) {
                    l.pairing = None;
                    l.filter();
                }
                self.needs_redraw = true;
            }
        }
    }

    fn ask_password(&mut self, net: Net) {
        let mut l = Launcher::open_radio(Radio::Wifi);
        l.secret = Some(net);
        l.filter();
        self.launcher = Some(l);
        self.chrome.launcher_at = std::time::Instant::now();
        self.needs_redraw = true;
    }

    /// Enter on a network.
    pub fn net_chosen(&mut self, net: Net) {
        let tx = self.radio_tx();
        if net.active {
            let dev = net.dev.clone();
            self.say(&format!("Leaving {}", net.ssid));
            std::thread::spawn(move || {
                if let Ok(c) = bus() {
                    let _ = c.call_method(Some(NM), dev.as_str(), Some("org.freedesktop.NetworkManager.Device"), "Disconnect", &());
                }
            });
        } else if net.saved.is_some() || matches!(net.lock, Lock::Open | Lock::Owe) {
            self.say(&format!("Connecting to {}", net.ssid));
            self.join(net, None, tx);
        } else if net.lock == Lock::Other {
            self.say(&format!("{} wants a company login: that can't be set up here yet", net.ssid));
        } else {
            self.ask_password(net);
        }
    }

    pub fn join_with(&mut self, net: Net, password: String) {
        let tx = self.radio_tx();
        self.say(&format!("Connecting to {}", net.ssid));
        self.join(net, Some(password), tx);
    }

    fn join(&self, net: Net, password: Option<String>, tx: Sender<News>) {
        std::thread::spawn(move || {
            let name = net.ssid.clone();
            if let Err(e) = join(&tx, net, password) {
                tracing::info!("wifi: {e}");
                let _ = tx.send(News::Say(format!("Could not connect to {name}")));
            }
        });
    }

    pub fn forget_net(&mut self, net: Net) {
        self.say(&format!("{} is forgotten", net.ssid));
        std::thread::spawn(move || {
            if let (Ok(c), Some(saved)) = (bus(), net.saved) {
                let _ = forget_net(&c, &saved);
            }
        });
    }

    /// Enter on a device: connect it, pairing first when it is new; or let it go.
    pub fn device_chosen(&mut self, d: Device) {
        let tx = self.radio_tx();
        self.say(&if d.connected { format!("Letting {} go", d.name) } else { format!("Connecting {}", d.name) });
        std::thread::spawn(move || {
            let done = if d.connected {
                bus().and_then(|c| device_call(&c, &d, "Disconnect"))
            } else {
                connect(&tx, &d)
            };
            let _ = tx.send(News::Say(match done {
                Ok(()) if d.connected => format!("{} is disconnected", d.name),
                Ok(()) => format!("{} is connected", d.name),
                Err(e) => excuse(&d.name, &e),
            }));
        });
    }

    pub fn forget_device(&mut self, d: Device) {
        self.say(&format!("{} is forgotten", d.name));
        std::thread::spawn(move || {
            if let (Ok(c), Ok(path)) = (bus(), ObjectPath::try_from(d.path.as_str())) {
                let _ = c.call_method(Some(BLUEZ), d.adapter.as_str(), Some("org.bluez.Adapter1"), "RemoveDevice", &(path,));
            }
        });
    }

    pub fn pair_answer(&mut self, p: Pairing, yes: bool) {
        let _ = p.answer.send(yes);
    }

    /// Settings > Network: how things are, read in the background.
    pub fn network_look(&mut self) {
        let tx = self.radio_tx();
        std::thread::spawn(move || {
            let _ = tx.send(News::Status(status()));
        });
    }

    pub fn radio_switch(&mut self, radio: Radio, on: bool) {
        let name = if radio == Radio::Wifi { "Wi-Fi" } else { "Bluetooth" };
        self.say(&format!("{name} {}", if on { "on" } else { "off" }));
        let tx = self.radio_tx();
        std::thread::spawn(move || {
            let done = bus().and_then(|c| match radio {
                Radio::Wifi => set(&c, NM, NM_PATH, NM, "WirelessEnabled", on.into()),
                Radio::Bluetooth => {
                    if on {
                        let _ = std::process::Command::new("rfkill").args(["unblock", "bluetooth"]).output();
                    }
                    let (_, adapters) = bluetooth(&c);
                    adapters.iter().try_for_each(|a| set(&c, BLUEZ, a, "org.bluez.Adapter1", "Powered", on.into()))
                }
            });
            if let Err(e) = done {
                tracing::info!("{name}: {e}");
                let _ = tx.send(News::Say(format!("{name} could not be switched")));
            }
        });
    }
}

/// What a line in the drive line asks for.
pub fn called(q: &str) -> Option<Radio> {
    const WORDS: &[(&str, Radio)] = &[
        ("wifi", Radio::Wifi),
        ("wi-fi", Radio::Wifi),
        ("wireless", Radio::Wifi),
        ("network", Radio::Wifi),
        ("internet", Radio::Wifi),
        ("bluetooth", Radio::Bluetooth),
        ("headphones", Radio::Bluetooth),
    ];
    if q.len() < 3 {
        return None;
    }
    WORDS.iter().find(|(w, _)| w.starts_with(q)).map(|(_, r)| *r)
}

/// The same order as before, so that nothing moves under a finger; new ones come last.
pub fn keep_order<T>(old: &[T], new: &mut [T], same: impl Fn(&T, &T) -> bool) {
    new.sort_by_key(|n| old.iter().position(|o| same(o, n)).unwrap_or(usize::MAX));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks() {
        assert_eq!(lock_of(0, 0, 0), Lock::Open);
        assert_eq!(lock_of(1, 0, 0x188), Lock::Psk);
        // WPA2 and WPA3 together: the older one works everywhere
        assert_eq!(lock_of(1, 0, 0x588), Lock::Psk);
        assert_eq!(lock_of(1, 0, 0x488), Lock::Sae);
        assert_eq!(lock_of(1, 0, 0x288), Lock::Other);
        assert_eq!(lock_of(0, 0, 0x1000), Lock::Owe);
        assert_eq!(lock_of(1, 0, 0), Lock::Other);
    }

    #[test]
    fn words() {
        assert_eq!(called("blue"), Some(Radio::Bluetooth));
        assert_eq!(called("wi-f"), Some(Radio::Wifi));
        assert_eq!(called("wi"), None);
    }

    #[test]
    fn order() {
        let mut n = vec!["c", "a", "new", "b"];
        keep_order(&["a", "b", "c"], &mut n, |a, b| a == b);
        assert_eq!(n, ["a", "b", "c", "new"]);
    }
}
