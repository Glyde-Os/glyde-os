//! "Keep the screen awake" over D-Bus (org.freedesktop.ScreenSaver): how browsers and video
//! players ask for it. An app that quits without taking its wish back is forgotten.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use zbus::{interface, message::Header};

#[derive(Clone, Default)]
pub struct Awake {
    /// cookie → (bus name, app, reason)
    wishes: Arc<Mutex<HashMap<u32, (String, String, String)>>>,
}

impl Awake {
    pub fn wanted(&self) -> bool {
        self.wishes.lock().is_ok_and(|w| !w.is_empty())
    }
}

struct Server {
    awake: Awake,
    next: u32,
}

#[interface(name = "org.freedesktop.ScreenSaver")]
impl Server {
    fn inhibit(&mut self, #[zbus(header)] header: Header<'_>, application_name: String, reason_for_inhibit: String) -> u32 {
        self.next += 1;
        let who = header.sender().map(|s| s.to_string()).unwrap_or_default();
        tracing::info!("stay awake: {application_name} ({reason_for_inhibit})");
        if let Ok(mut w) = self.awake.wishes.lock() {
            w.insert(self.next, (who, application_name, reason_for_inhibit));
        }
        self.next
    }

    fn un_inhibit(&self, cookie: u32) {
        if let Some((_, app, _)) = self.awake.wishes.lock().ok().and_then(|mut w| w.remove(&cookie)) {
            tracing::info!("stay awake: {app} no longer needs it");
        }
    }

    fn get_active(&self) -> bool {
        false
    }

    fn simulate_user_activity(&self) {}
}

/// Serve it (as the session only), on a thread of its own.
pub fn init(awake: Awake) {
    std::thread::spawn(move || {
        let served = (|| -> zbus::Result<()> {
            let conn = zbus::blocking::connection::Builder::session()?
                .name("org.freedesktop.ScreenSaver")?
                .serve_at("/org/freedesktop/ScreenSaver", Server { awake: awake.clone(), next: 0 })?
                .serve_at("/ScreenSaver", Server { awake: awake.clone(), next: 1 << 30 })?
                .build()?;
            let bus = zbus::blocking::fdo::DBusProxy::new(&conn)?;
            for gone in bus.receive_name_owner_changed()? {
                let args = gone.args()?;
                if args.new_owner().is_none() {
                    if let Ok(mut w) = awake.wishes.lock() {
                        w.retain(|_, (who, _, _)| who != args.name().as_str());
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = served {
            tracing::warn!("stay awake: {e}");
        }
    });
}
