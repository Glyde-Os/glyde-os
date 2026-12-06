import QtQuick
import QtMultimedia

// The road, rolling: road.mp4, or road-day.mp4 by day (resolved here: a bare name isn't found), loops
// seamlessly (look/make-pictures.sh fades its start into its end). Main.qml sets `day` as it loads this.
// Shown only once it plays; until then, or if it never does, Main.qml's still is there.
Video {
    id: film
    property bool day: false
    source: Qt.resolvedUrl(day ? "road-day.mp4" : "road.mp4")
    fillMode: VideoOutput.PreserveAspectCrop
    loops: MediaPlayer.Infinite
    muted: true
    autoPlay: true
    opacity: playbackState === MediaPlayer.PlayingState ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: 400 } }
    // (in the greeter's log: journalctl -u sddm)
    onErrorOccurred: (error, why) => console.warn("glyde road film:", why)
}
