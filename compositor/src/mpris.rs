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
    // (the connection lives on this thread, inside this one block_on)
    zbus::block_on(async {
        let conn = zbus::Connection::session().await?;
        let bus = zbus::fdo::DBusProxy::new(&conn).await?;
        let players: Vec<String> =
            bus.list_names().await?.into_iter().map(|n| n.to_string()).filter(|n| n.starts_with(PREFIX)).collect();
        let mut status = Vec::with_capacity(players.len());
        for name in &players {
            let s = match zbus::Proxy::new(&conn, name.as_str(), PATH, PLAYER).await {
                Ok(p) => p.get_property::<String>("PlaybackStatus").await.unwrap_or_default(),
                Err(_) => String::new(),
            };
            status.push(s);
        }
        // playing first, then paused (it was playing a moment ago), then any
        let pick = (0..players.len())
            .find(|&i| status[i] == "Playing")
            .or_else(|| (0..players.len()).find(|&i| status[i] == "Paused"))
            .or(if players.is_empty() { None } else { Some(0) });
        let Some(i) = pick else {
            return Err(zbus::Error::Failure("no music player is open".into()));
        };
        let name = &players[i];
        zbus::Proxy::new(&conn, name.as_str(), PATH, PLAYER).await?.call_method(what, &()).await?;
        tracing::info!("media key: {what} to {name}");
        Ok(())
    })
}
