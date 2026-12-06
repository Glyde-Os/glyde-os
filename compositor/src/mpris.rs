//! The media keys (play/pause, next, before, stop) go to the music player that is playing, or
//! else to the one that played last: any program that speaks MPRIS (Glyde Music, Spotify, a
//! browser). On a thread of its own, so a slow player never holds up the desktop.

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

/// `what`: PlayPause, Next, Previous, Stop
pub fn send(what: &'static str) {
    std::thread::spawn(move || {
        if let Err(e) = send_now(what) {
            tracing::info!("media key {what}: {e}");
        }
    });
}

fn send_now(what: &str) -> zbus::Result<()> {
    let conn = zbus::blocking::Connection::session()?;
    let bus = zbus::blocking::fdo::DBusProxy::new(&conn)?;
    let players: Vec<String> = bus.list_names()?.into_iter().map(|n| n.to_string()).filter(|n| n.starts_with(PREFIX)).collect();
    let status = |name: &str| -> String {
        zbus::blocking::Proxy::new(&conn, name, PATH, PLAYER)
            .and_then(|p| p.get_property::<String>("PlaybackStatus"))
            .unwrap_or_default()
    };
    // playing first, then paused (it was playing a moment ago), then any
    let pick = players
        .iter()
        .find(|n| status(n) == "Playing")
        .or_else(|| players.iter().find(|n| status(n) == "Paused"))
        .or_else(|| players.first());
    let Some(name) = pick else {
        return Err(zbus::Error::Failure("no music player is open".into()));
    };
    zbus::blocking::Proxy::new(&conn, name.as_str(), PATH, PLAYER)?.call_method(what, &())?;
    tracing::info!("media key: {what} to {name}");
    Ok(())
}
