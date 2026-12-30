//! Docks and other Thunderbolt / USB4 devices. On many laptops they stay switched off until the
//! system lets them in (a guard against devices that read memory), and then nothing plugged
//! into the dock works: no drives, no network, no screens. bolt (boltd) does the letting in;
//! like GNOME, Glyde lets a newly plugged dock in while the screen is unlocked, and keeps it
//! out while it is locked (until it is unlocked). bolt remembers a dock let in once, so the
//! next time it comes in at once, by itself. Only in a real session, not nested.

use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Arc, Mutex,
};

use smithay::reexports::calloop::channel::{self, Event, Sender};
use futures_util::StreamExt;
use zbus::{Connection, OwnedObjectPath, Proxy};

use crate::Desk;

const BOLT: &str = "org.freedesktop.bolt";
const MANAGER: &str = "org.freedesktop.bolt1.Manager";
const DEVICE: &str = "org.freedesktop.bolt1.Device";

pub struct Docks {
    locked: Arc<AtomicBool>,
    tx: Sender<String>,
    /// tells the watcher to look again (after an unlock)
    again: Mutex<Option<futures_channel::mpsc::UnboundedSender<()>>>,
}

pub fn init(event_loop: &smithay::reexports::calloop::LoopHandle<'static, Desk>) -> Docks {
    let (tx, rx) = channel::channel::<String>();
    event_loop
        .insert_source(rx, |event, _, state: &mut Desk| {
            if let Event::Msg(text) = event {
                state.say(&text);
            }
        })
        .expect("docks channel");
    Docks { locked: Arc::new(AtomicBool::new(false)), tx, again: Mutex::new(None) }
}

impl Docks {
    /// As the session: watch for docks.
    pub fn start(&self) {
        let (again_tx, again_rx) = futures_channel::mpsc::unbounded::<()>();
        if let Ok(mut a) = self.again.lock() {
            *a = Some(again_tx);
        }
        let (locked, tx) = (self.locked.clone(), self.tx.clone());
        let say: Say = Arc::new(move |s| drop(tx.send(s)));
        std::thread::spawn(move || {
            if let Err(e) = zbus::block_on(watch(&locked, &say, again_rx)) {
                tracing::info!("docks: {e}");
            }
        });
    }

    /// The screen locks or unlocks: a dock that waited is let in at the unlock.
    pub fn set_locked(&self, on: bool) {
        self.locked.store(on, Relaxed);
        if !on {
            if let Some(a) = self.again.lock().ok().and_then(|a| a.clone()) {
                let _ = a.unbounded_send(());
            }
        }
    }
}

/// How the watcher tells the person (the dash's message line).
type Say = Arc<dyn Fn(String) + Send + Sync>;

/// On the docks' own thread, inside its block_on (the connection runs there): a look now, at
/// every new device, and after every unlock.
async fn watch(locked: &Arc<AtomicBool>, tx: &Say, again: futures_channel::mpsc::UnboundedReceiver<()>) -> zbus::Result<()> {
    let c = Connection::system().await?;
    let names: Vec<String> = c
        .call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "ListActivatableNames", &())
        .await?
        .body()
        .deserialize()?;
    if !names.iter().any(|n| n == BOLT) || !std::path::Path::new("/sys/bus/thunderbolt/devices").is_dir() {
        return Ok(());
    }
    let manager = Proxy::new(&c, BOLT, "/org/freedesktop/bolt", MANAGER).await?;
    let told = Mutex::new(Vec::<String>::new());
    let _ = look(&c, &manager, locked, tx, &told).await;
    enum Why {
        Added,
        Unlocked,
    }
    let added = manager.receive_signal("DeviceAdded").await?.map(|_| Why::Added);
    let mut why = futures_util::stream::select(added, again.map(|()| Why::Unlocked));
    while let Some(w) = why.next().await {
        if let Why::Added = w {
            // (bolt needs a moment before the new device can be asked about; nothing else waits
            // on this thread)
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        let _ = look(&c, &manager, locked, tx, &told).await;
    }
    Ok(())
}

async fn look(c: &Connection, manager: &Proxy<'_>, locked: &AtomicBool, tx: &Say, told: &Mutex<Vec<String>>) -> zbus::Result<()> {
    let devices: Vec<OwnedObjectPath> = manager.call("ListDevices", &()).await?;
    for path in devices {
        let d = Proxy::new(c, BOLT, path.as_str(), DEVICE).await?;
        let (kind, status): (String, String) = (d.get_property("Type").await?, d.get_property("Status").await?);
        if kind != "peripheral" || status != "connected" {
            continue;
        }
        let uid: String = d.get_property("Uid").await?;
        let name = device_name(d.get_property("Vendor").await.unwrap_or_default(), d.get_property("Name").await.unwrap_or_default());
        if locked.load(Relaxed) {
            let mut t = told.lock().map_err(|_| zbus::Error::Failure("lock".into()))?;
            if !t.contains(&uid) {
                t.push(uid);
                tx(format!("{name} is plugged in: unlock the screen to use it"));
            }
            continue;
        }
        let stored: bool = d.get_property("Stored").await.unwrap_or(false);
        let done = if stored {
            d.call::<_, _, ()>("Authorize", &("",)).await
        } else {
            manager.call::<_, _, OwnedObjectPath>("EnrollDevice", &(uid.as_str(), "default", "")).await.map(|_| ())
        };
        match done {
            Ok(()) => {
                tracing::info!("docks: let in {name}");
                tx(format!("{name} is ready"));
            }
            Err(e) => {
                tracing::warn!("docks: {name}: {e}");
                tx(format!("{name} could not be switched on: {e}"));
            }
        }
        if let Ok(mut t) = told.lock() {
            t.retain(|u| *u != uid);
        }
    }
    Ok(())
}

fn device_name(vendor: String, name: String) -> String {
    let (v, n) = (vendor.trim(), name.trim());
    match (v.is_empty(), n.is_empty()) {
        (true, true) => "The dock".into(),
        (true, false) => n.into(),
        (false, true) => format!("The {v} dock"),
        (false, false) if n.to_lowercase().starts_with(&v.to_lowercase()) => n.into(),
        _ => format!("{v} {n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against a stand-in for boltd on a bus of its own (tools/test-docks.sh starts it):
    /// a dock comes in unlocked, another waits while locked and comes in at the unlock.
    #[test]
    #[ignore]
    fn with_fake_bolt() {
        let heard = Arc::new(Mutex::new(Vec::<String>::new()));
        let h = heard.clone();
        let say: Say = Arc::new(move |s| h.lock().unwrap().push(s));
        let locked = Arc::new(AtomicBool::new(false));
        let (again_tx, again_rx) = futures_channel::mpsc::unbounded();
        let l = locked.clone();
        std::thread::spawn(move || zbus::block_on(watch(&l, &say, again_rx)).unwrap());
        let wait_for = |n: usize| {
            for _ in 0..100 {
                if heard.lock().unwrap().len() >= n {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            panic!("heard only {:?}", heard.lock().unwrap());
        };
        wait_for(1);
        assert_eq!(heard.lock().unwrap()[0], "Dell WD19TB is ready");
        // locked: the next one waits, and is only mentioned
        locked.store(true, Relaxed);
        std::fs::write(std::env::var("FAKE_BOLT_PLUG").unwrap(), "plug").unwrap();
        wait_for(2);
        assert_eq!(heard.lock().unwrap()[1], "Lenovo ThinkPad Dock is plugged in: unlock the screen to use it");
        std::thread::sleep(std::time::Duration::from_millis(800));
        assert_eq!(heard.lock().unwrap().len(), 2, "let in while locked");
        // unlocked: in it comes
        locked.store(false, Relaxed);
        again_tx.unbounded_send(()).unwrap();
        wait_for(3);
        assert_eq!(heard.lock().unwrap()[2], "Lenovo ThinkPad Dock is ready");
    }

    #[test]
    fn names() {
        assert_eq!(super::device_name("Dell".into(), "WD19TB".into()), "Dell WD19TB");
        assert_eq!(super::device_name("Lenovo".into(), "Lenovo ThinkPad Dock".into()), "Lenovo ThinkPad Dock");
        assert_eq!(super::device_name("".into(), "".into()), "The dock");
        assert_eq!(super::device_name("CalDigit".into(), " ".into()), "The CalDigit dock");
    }
}
