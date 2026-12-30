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

/// Serve it (as the session only), on a thread of its own: zbus answers the calls while that
/// thread waits in its block_on, for as long as Glyde runs.
pub fn init(awake: Awake) {
    use futures_util::StreamExt;
    std::thread::spawn(move || {
        let served = zbus::block_on(async {
            let conn = zbus::connection::Builder::session()
                .name("org.freedesktop.ScreenSaver")
                .serve_at("/org/freedesktop/ScreenSaver", Server { awake: awake.clone(), next: 0 })
                .serve_at("/ScreenSaver", Server { awake: awake.clone(), next: 1 << 30 })
                .build()
                .await?;
            let bus = zbus::fdo::DBusProxy::new(&conn).await?;
            let mut gone = bus.receive_name_owner_changed().await?;
            while let Some(g) = gone.next().await {
                let args = g.args()?;
                if args.new_owner().is_none() {
                    if let Ok(mut w) = awake.wishes.lock() {
                        w.retain(|_, (who, _, _)| who != args.name().as_str());
                    }
                }
            }
            Ok::<(), zbus::Error>(())
        });
        if let Err(e) = served {
            tracing::warn!("stay awake: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a bus of its own (dbus-run-session -- cargo test -- --ignored awake): a player asks to
    /// keep the screen awake, takes it back; asks again and quits without a word, and is forgotten.
    #[test]
    #[ignore]
    fn wishes_come_and_go() {
        let awake = Awake::default();
        init(awake.clone());
        let wait_for = |want: bool| {
            for _ in 0..100 {
                if awake.wanted() == want {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            panic!("still wanted: {}", awake.wanted());
        };
        let player = || {
            zbus::block_on(async {
                for _ in 0..50 {
                    if let Ok(c) = zbus::Connection::session().await {
                        let p = zbus::Proxy::new(&c, "org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver").await.unwrap();
                        if let Ok(cookie) = p.call::<_, _, u32>("Inhibit", &("Film", "playing")).await {
                            return (c, cookie);
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                panic!("nobody keeps the screen awake");
            })
        };
        let (c, cookie) = player();
        wait_for(true);
        zbus::block_on(async {
            let p = zbus::Proxy::new(&c, "org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver").await.unwrap();
            p.call::<_, _, ()>("UnInhibit", &(cookie,)).await.unwrap();
        });
        wait_for(false);
        let (c, _) = player();
        wait_for(true);
        drop(c);
        wait_for(false);
    }
}
