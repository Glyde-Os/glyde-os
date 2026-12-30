//! Notifications (org.freedesktop.Notifications). There are no popups: a notification is a
//! message in the drive line, and the last ones wait at the top of the drive line's results.
//! Clicking the message (or Enter on it) goes to the app that sent it.
//!
//! The bus name is only taken when it is free: nested in another desktop, that desktop's own
//! daemon keeps it and Glyde leaves notifications alone.

use std::{collections::HashMap, time::Duration};

use smithay::reexports::calloop::{
    channel::{self, Event, Sender},
    EventLoop,
};
use zbus::{interface, object_server::SignalEmitter, OwnedVariant};

use crate::Desk;

const PATH: &str = "/org/freedesktop/Notifications";
const KEEP: usize = 20;
/// A normal notification stays in the drive line this long; a critical one longer.
const SHOW_FOR: Duration = Duration::from_secs(6);
const SHOW_CRITICAL: Duration = Duration::from_secs(15);

#[derive(Clone, Debug)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub summary: String,
    pub body: String,
    pub critical: bool,
    pub default_action: bool,
    pub at: std::time::Instant,
}

impl Note {
    /// "Firefox: Download finished — report.pdf"
    pub fn line(&self) -> String {
        let mut s = if self.app.is_empty() { self.summary.clone() } else { format!("{}: {}", self.app, self.summary) };
        if !self.body.is_empty() {
            s.push_str(" \u{2014} ");
            s.push_str(&self.body);
        }
        s
    }
}

enum Msg {
    Show(Note, u32),
    Close(u32),
}

struct Server {
    tx: Sender<Msg>,
    next: u32,
}

/// Markup and line breaks out: the drive line is one line of plain text.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            '\n' | '\r' | '\t' => out.push(' '),
            _ => out.push(c),
        }
    }
    let out = out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[interface(name = "org.freedesktop.Notifications")]
impl Server {
    fn get_capabilities(&self) -> Vec<String> {
        vec!["body".into(), "actions".into()]
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &mut self,
        app_name: String,
        replaces_id: u32,
        _app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        _expire_timeout: i32,
    ) -> u32 {
        let id = if replaces_id != 0 {
            replaces_id
        } else {
            self.next += 1;
            self.next
        };
        let critical = hints.get("urgency").and_then(|v| u8::try_from(v).ok()) == Some(2);
        let note = Note {
            id,
            app: plain(&app_name),
            summary: plain(&summary),
            body: plain(&body),
            critical,
            default_action: actions.chunks(2).any(|a| a[0] == "default"),
            at: std::time::Instant::now(),
        };
        let _ = self.tx.send(Msg::Show(note, replaces_id));
        id
    }

    fn close_notification(&self, id: u32) {
        let _ = self.tx.send(Msg::Close(id));
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        ("Glyde".into(), "Glyde OS".into(), env!("CARGO_PKG_VERSION").into(), "1.2".into())
    }

    #[zbus(signal)]
    async fn notification_closed(emitter: &SignalEmitter<'_>, id: u32, reason: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(emitter: &SignalEmitter<'_>, id: u32, action_key: &str) -> zbus::Result<()>;
}

/// What Glyde tells the apps about their notifications, through the bus's thread.
pub enum Told {
    /// id, reason: 1 expired, 2 dismissed by the user, 3 closed by the app
    Closed(u32, u32),
    /// id: its "default" action, the note was clicked
    Clicked(u32),
}

/// The server, on a thread of its own: zbus answers the apps' calls while that thread waits in
/// its block_on, and the signals Glyde sends come to it through `told`.
pub fn init(event_loop: &mut EventLoop<Desk>, state: &mut Desk) {
    use futures_util::StreamExt;
    let (tx, rx) = channel::channel::<Msg>();
    let (told_tx, mut told) = futures_channel::mpsc::unbounded::<Told>();
    let (up_tx, up) = std::sync::mpsc::channel::<Result<(), String>>();
    std::thread::spawn(move || {
        let ran = zbus::block_on(async {
            let conn = zbus::connection::Builder::session()
                .name("org.freedesktop.Notifications")
                .serve_at(PATH, Server { tx, next: 0 })
                .build()
                .await;
            let conn = match conn {
                Ok(c) => {
                    let _ = up_tx.send(Ok(()));
                    c
                }
                Err(e) => {
                    let _ = up_tx.send(Err(e.to_string()));
                    return Ok(());
                }
            };
            let emitter = SignalEmitter::new(&conn, PATH)?;
            while let Some(t) = told.next().await {
                let sent = match t {
                    Told::Closed(id, reason) => Server::notification_closed(&emitter, id, reason).await,
                    Told::Clicked(id) => Server::action_invoked(&emitter, id, "default").await,
                };
                if let Err(e) = sent {
                    tracing::info!("notifications: {e}");
                }
            }
            Ok::<(), zbus::Error>(())
        });
        if let Err(e) = ran {
            tracing::warn!("notifications: {e}");
        }
    });
    // (as before: whether the name is ours is known before the desktop goes on)
    match up.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(())) => {
            tracing::info!("notifications: on the bus");
            state.bus = Some(told_tx);
        }
        Ok(Err(e)) => return tracing::info!("notifications: left to the desktop around us ({e})"),
        Err(_) => return tracing::info!("notifications: the bus did not answer"),
    }
    event_loop
        .handle()
        .insert_source(rx, |event, _, state| {
            if let Event::Msg(m) = event {
                match m {
                    Msg::Show(note, replaces) => state.note_arrived(note, replaces),
                    Msg::Close(id) => state.note_closed(id, 3),
                }
            }
        })
        .expect("notifications channel");
}

impl Desk {
    pub fn note_arrived(&mut self, note: Note, replaces: u32) {
        if replaces != 0 {
            self.notes.retain(|n| n.id != replaces);
        }
        // do not disturb: it waits in the list (Mod+M), only a critical one still shows
        if !self.config.dnd || note.critical {
            let dur = if note.critical { SHOW_CRITICAL } else { SHOW_FOR };
            self.say_for(&note.line(), dur, Some(note.id));
            self.drive.overtake();
        }
        self.unread += 1;
        self.notes.insert(0, note);
        self.notes.truncate(KEEP);
    }

    /// reason: 1 expired, 2 dismissed by the user, 3 closed by the app
    pub fn note_closed(&mut self, id: u32, reason: u32) {
        let before = self.notes.len();
        self.notes.retain(|n| n.id != id);
        self.unread = self.unread.min(self.notes.len());
        if let Some(l) = self.launcher.as_mut().filter(|l| l.messages.is_some()) {
            l.forget_note(id);
        }
        if self.message.as_ref().and_then(|m| m.note) == Some(id) {
            self.message = None;
        }
        if before != self.notes.len() {
            self.needs_redraw = true;
            self.tell(Told::Closed(id, reason));
        }
    }

    /// Go to what the note is about: tell the app (its "default" action) and put its gear
    /// in the driver's seat if it has one. The note is done after that.
    pub fn open_note(&mut self, id: u32) {
        let Some(note) = self.notes.iter().find(|n| n.id == id).cloned() else { return };
        if id == crate::update::UPDATE_NOTE {
            // (kept until the updates are in)
            self.open_settings(crate::settings::UPDATE);
            return;
        }
        if note.default_action {
            self.tell(Told::Clicked(id));
        }
        let names = self.gear_names();
        let app = note.app.to_lowercase();
        let gear = (0..self.gears.len()).find(|&i| {
            let a = crate::cockpit::window_app(&self.gears[i]).to_lowercase();
            !app.is_empty() && (a == app || a.contains(&app) || app.contains(&a) || names[i].to_lowercase() == app)
        });
        if let Some(g) = gear {
            self.select(g);
        }
        self.note_closed(id, 2);
    }

    /// Mod+M: every message kept, and do not disturb.
    pub fn toggle_messages(&mut self) {
        let was_open = self.launcher.take().is_some_and(|l| l.messages.is_some());
        self.needs_redraw = true;
        if was_open {
            return;
        }
        self.switcher = None;
        self.unread = 0;
        self.launcher = Some(crate::launcher::Launcher::open_messages(&self.notes, self.config.dnd));
        self.chrome.launcher_at = std::time::Instant::now();
    }

    /// The notification on the drive line right now, if any.
    pub fn showing_note(&self) -> Option<u32> {
        self.message.as_ref().filter(|m| std::time::Instant::now() < m.until).and_then(|m| m.note)
    }

    fn tell(&self, t: Told) {
        if let Some(bus) = &self.bus {
            let _ = bus.unbounded_send(t);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn plain_text() {
        assert_eq!(super::plain("<b>Done</b>\nfile &amp; more"), "Done file & more");
    }
}
