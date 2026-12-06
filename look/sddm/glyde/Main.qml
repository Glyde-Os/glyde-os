import QtQuick
import SddmComponents

// Glyde OS login screen (SDDM, Qt 6). The road rolls on behind (road.mp4, made by `glyde bench`: the
// desktop's own road, no car: the user's choice), and in the middle one thing: the password, in a field shaped as
// Glyde's drive line (the dot, the glass, the key on the right). The clock and power float in a corner.
// Colours are those of compositor/src/cockpit.rs. The accent comes from theme.conf (accent=#rrggbb);
// tools/install-look.sh sets it to the user's.
Rectangle {
    id: root
    width: 1920
    height: 1080
    color: "#060607"

    // ---- cockpit.rs palette
    readonly property color accent: config.accent ? config.accent : "#ff2a1f"
    readonly property color glass: "#0f0f12"
    readonly property color glass2: "#15151a"
    readonly property color line: "#2a2a32"
    readonly property color amber: "#ffa01a"
    readonly property color text: "#e8e4e0"
    readonly property color dim: "#a7a09a"
    readonly property color faint: "#79736e"
    readonly property string ui: "Noto Sans"
    readonly property string brand: "Orbitron"
    function shade(k: real): color { return Qt.rgba(accent.r * k, accent.g * k, accent.b * k, 1) }
    function tint(c: color, a: real): color { return Qt.rgba(c.r, c.g, c.b, a) }
    // drawn for 1080 lines; other screens get the same, in proportion
    readonly property real s: Math.max(0.75, height / 1080)
    function px(v: real): int { return Math.round(v * s) }

    // ---------- which desktop ----------
    property int sessionIndex: sessionModel.lastIndex
    property var sessionNames: []
    Repeater {
        model: sessionModel
        delegate: Item {
            required property int index
            required property string name
            required property string file
            Component.onCompleted: {
                const names = root.sessionNames.slice()
                names[index] = name
                root.sessionNames = names
                if (file.indexOf("glyde") >= 0) root.sessionIndex = index
            }
        }
    }
    function cycleSession(step: int): void {
        const n = root.sessionNames.length
        if (n > 0) root.sessionIndex = (root.sessionIndex + step + n) % n
    }

    // ---------- who ----------
    property bool askName: !userModel.lastUser
    Repeater {
        model: userModel
        delegate: Item {
            Component.onCompleted: if (index === 0 && userModel.count === 1 && !user.text) {
                user.text = model.name
                root.askName = false
            }
        }
    }

    property bool busy: false
    // the last password didn't work: said until something is typed
    property bool wrong: false
    function doLogin(): void {
        if (root.busy) return   // (the field stays open meanwhile: nothing typed is lost)
        if (user.text.trim() === "") { root.askName = true; user.forceActiveFocus(); return }
        root.busy = true
        // emptied now: what is typed while it's checked is the next try, and stays
        const secret = password.text
        password.text = ""
        sddm.login(user.text.trim(), secret, root.sessionIndex)
    }
    Connections {
        target: sddm
        function onLoginFailed() {
            root.busy = false
            root.wrong = password.text.length === 0
            denied.restart()
            password.forceActiveFocus()
        }
    }
    function greeting(): string {
        const h = new Date().getHours()
        return h < 5 ? "Good night" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening"
    }
    // by day the road is the midday one, as the desktop's own sky (compositor/src/road.rs)
    readonly property bool day: { const h = new Date().getHours(); return h >= 8 && h < 17 }
    function nice(n: string): string { return n ? n.charAt(0).toUpperCase() + n.slice(1) : "" }

    // ---------- the road ----------
    // the still is the film's first picture: whether the film plays or not, nothing jumps
    Image {
        anchors.fill: parent
        source: root.day ? "background-day.jpg" : "background.jpg"
        fillMode: Image.PreserveAspectCrop
    }
    // the film, if this machine can play it (a Loader: without Qt Multimedia the still stays)
    Loader {
        anchors.fill: parent
        asynchronous: true
        Component.onCompleted: setSource("Road.qml", { day: root.day })
    }
    // a little darker in the sky, where the words are
    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0.0; color: "#99060607" }
            GradientStop { position: 0.55; color: "#00060607" }
        }
    }

    // ---------- the middle: name, greeting, the field ----------
    Column {
        id: middle
        anchors.horizontalCenter: parent.horizontalCenter
        y: Math.round(root.height * 0.22) + rise
        property real rise: root.px(16)
        opacity: 0
        spacing: 0
        Component.onCompleted: { opacity = 1; rise = 0 }
        Behavior on opacity { NumberAnimation { duration: 1200; easing.type: Easing.OutCubic } }
        Behavior on rise { NumberAnimation { duration: 1200; easing.type: Easing.OutCubic } }

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: "GLYDE"
            font.family: root.brand; font.pixelSize: root.px(40); font.letterSpacing: root.px(18)
            // (the spacing trails the last letter too: this puts the word back in the middle)
            leftPadding: root.px(18)
            color: root.text
        }
        Item { width: 1; height: root.px(12) }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: root.greeting() + (root.askName || !user.text ? "" : ", " + root.nice(user.text))
            font.family: root.ui; font.pixelSize: root.px(17)
            color: root.dim
        }
        Item { width: 1; height: root.px(36) }

        // ---- the field: the drive line, a little larger
        Rectangle {
            id: field
            readonly property bool open: user.activeFocus || password.activeFocus
            // what is said in place of the question: a warning, in amber, as the desktop's messages
            readonly property string said: root.wrong ? "That password didn’t work" : keyboard.capsLock ? "Caps Lock is on" : ""
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.horizontalCenterOffset: shake
            property real shake: 0
            width: root.px(400); height: root.px(48); radius: height / 2
            color: root.tint(root.glass2, 0.88)
            border.width: 1
            border.color: said ? root.tint(root.amber, 0.6) : open ? root.shade(0.5) : root.line
            Behavior on border.color { ColorAnimation { duration: 200 } }

            Rectangle {
                id: dot
                x: root.px(20); anchors.verticalCenter: parent.verticalCenter
                width: root.px(8); height: width; radius: width / 2
                color: field.said ? root.amber : root.accent
                SequentialAnimation on opacity {
                    running: root.busy
                    loops: Animation.Infinite
                    NumberAnimation { to: 0.2; duration: 420; easing.type: Easing.InOutSine }
                    NumberAnimation { to: 1; duration: 420; easing.type: Easing.InOutSine }
                    onStopped: dot.opacity = 1
                }
            }
            Item {
                id: words
                x: root.px(40)
                width: parent.width - x - go.width - root.px(16)
                height: parent.height
                clip: true
                TextInput {
                    id: user
                    anchors.fill: parent
                    visible: root.askName
                    verticalAlignment: TextInput.AlignVCenter
                    font.family: root.ui; font.pixelSize: root.px(15)
                    color: root.text
                    selectionColor: root.tint(root.accent, 0.5)
                    cursorDelegate: Rectangle { width: 2; color: root.accent; visible: user.activeFocus }
                    text: userModel.lastUser
                    focus: root.askName
                    Keys.onTabPressed: root.cycleSession(1)
                    onAccepted: if (text.trim() !== "") { root.askName = false; password.forceActiveFocus() }
                }
                TextInput {
                    id: password
                    anchors.fill: parent
                    visible: !root.askName
                    verticalAlignment: TextInput.AlignVCenter
                    echoMode: TextInput.Password
                    passwordCharacter: "•"
                    font.family: root.ui; font.pixelSize: root.px(15); font.letterSpacing: root.px(3)
                    color: root.text
                    cursorDelegate: Rectangle { width: 2; color: root.accent; visible: password.activeFocus }
                    focus: !root.askName
                    onTextChanged: if (text.length > 0) root.wrong = false
                    // Esc: someone else; Tab: another desktop
                    Keys.onEscapePressed: { root.askName = true; user.selectAll(); user.forceActiveFocus() }
                    Keys.onTabPressed: root.cycleSession(1)
                    Keys.onBacktabPressed: root.cycleSession(-1)
                    onAccepted: root.doLogin()
                }
                // the question, while nothing is typed
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: (root.askName ? user.text : password.text) === ""
                    width: parent.width
                    elide: Text.ElideRight
                    text: field.said ? field.said
                        : root.busy ? "Starting…"
                        : root.askName ? "Who’s driving?"
                        : "Password"
                    font.family: root.ui; font.pixelSize: root.px(15)
                    color: field.said ? root.amber : root.faint
                }
            }
            MouseArea {
                anchors.fill: words
                cursorShape: Qt.IBeamCursor
                onClicked: (root.askName ? user : password).forceActiveFocus()
            }
            // go: a round button with an arrow, lit once there is something to send
            Rectangle {
                id: go
                readonly property bool ready: root.askName ? user.text.length > 0 : password.text.length > 0
                anchors.right: parent.right; anchors.rightMargin: root.px(6)
                anchors.verticalCenter: parent.verticalCenter
                width: root.px(36); height: width; radius: width / 2
                color: ready ? (goArea.containsMouse ? Qt.lighter(root.accent, 1.15) : root.accent) : "transparent"
                border.width: ready ? 0 : 1
                border.color: root.line
                Behavior on color { ColorAnimation { duration: 160 } }
                Canvas {
                    anchors.fill: parent
                    property color c: go.ready ? "#060607" : root.faint
                    onCChanged: requestPaint()
                    onPaint: {
                        const g = getContext("2d")
                        g.reset()
                        g.strokeStyle = c
                        g.lineWidth = Math.max(1.5, 2 * root.s)
                        g.lineCap = "round"; g.lineJoin = "round"
                        const w = width, h = height
                        g.beginPath(); g.moveTo(w * 0.32, h / 2); g.lineTo(w * 0.68, h / 2); g.stroke()
                        g.beginPath(); g.moveTo(w * 0.54, h * 0.36); g.lineTo(w * 0.68, h / 2); g.lineTo(w * 0.54, h * 0.64); g.stroke()
                    }
                }
                MouseArea {
                    id: goArea
                    anchors.fill: parent
                    hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                    onClicked: root.askName ? user.accepted() : root.doLogin()
                }
            }
            SequentialAnimation {
                id: denied
                NumberAnimation { target: field; property: "shake"; to: -root.px(12); duration: 50 }
                NumberAnimation { target: field; property: "shake"; to: root.px(12); duration: 70 }
                NumberAnimation { target: field; property: "shake"; to: -root.px(6); duration: 60 }
                NumberAnimation { target: field; property: "shake"; to: 0; duration: 50 }
            }
        }
        Item { width: 1; height: root.px(16) }

        // ---- under it, quietly: which desktop (click, or Tab, for the next)
        Text {
            id: session
            anchors.horizontalCenter: parent.horizontalCenter
            visible: root.sessionNames.length > 1
            text: (root.sessionNames[root.sessionIndex] || "") + "  ▾"
            font.family: root.ui; font.pixelSize: root.px(13)
            color: sessionArea.containsMouse ? root.text : root.faint
            MouseArea {
                id: sessionArea
                anchors.fill: parent; anchors.margins: -8
                hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                onClicked: root.cycleSession(1)
            }
        }
    }

    // ---------- the corner: clock and power, floating ----------
    Row {
        id: corner
        anchors.right: parent.right; anchors.rightMargin: root.px(28)
        anchors.top: parent.top; anchors.topMargin: root.px(24)
        spacing: root.px(18)
        Text {
            id: clock
            anchors.verticalCenter: parent.verticalCenter
            font.family: root.brand; font.pixelSize: root.px(15)
            color: root.dim
            text: Qt.formatTime(new Date(), "hh:mm")
            Timer {
                interval: 1000; running: true; repeat: true
                onTriggered: clock.text = Qt.formatTime(new Date(), "hh:mm")
            }
        }
        Item {
            id: power
            width: root.px(30); height: width
            readonly property bool lit: powerMenu.visible || powerArea.containsMouse
            Rectangle { anchors.fill: parent; radius: width / 2; color: root.tint(root.glass2, 0.9); visible: power.lit }
            // a ring, open at the top, with a stroke in the gap (the dash's power button)
            Canvas {
                anchors.fill: parent
                property color c: power.lit ? root.accent : root.dim
                onCChanged: requestPaint()
                onPaint: {
                    const g = getContext("2d")
                    g.reset()
                    g.strokeStyle = c
                    g.lineWidth = Math.max(1.5, 2 * root.s)
                    g.lineCap = "round"
                    const r = width * 0.25, cx = width / 2, cy = height / 2 + width * 0.03
                    g.beginPath(); g.arc(cx, cy, r, -Math.PI / 2 + 0.75, 3 * Math.PI / 2 - 0.75); g.stroke()
                    g.beginPath(); g.moveTo(cx, cy - r - width * 0.06); g.lineTo(cx, cy - r * 0.15); g.stroke()
                }
            }
            MouseArea {
                id: powerArea
                anchors.fill: parent; anchors.margins: -6
                hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                onClicked: powerMenu.visible = !powerMenu.visible
            }
        }
    }

    // ---------- the power list, under its button, as the desktop's lists ----------
    MouseArea {
        anchors.fill: parent
        visible: powerMenu.visible
        onClicked: powerMenu.visible = false
    }
    Rectangle {
        id: powerMenu
        visible: false
        width: root.px(200)
        height: list.implicitHeight + root.px(12)
        anchors.right: parent.right; anchors.rightMargin: root.px(20)
        anchors.top: corner.bottom; anchors.topMargin: root.px(10)
        radius: root.px(10)
        color: root.glass
        border.width: 1; border.color: root.line
        Column {
            id: list
            anchors.centerIn: parent
            width: parent.width - root.px(12)
            Repeater {
                model: [
                    { word: "Restart", act: "reboot", ok: sddm.canReboot },
                    { word: "Shut down", act: "poweroff", ok: sddm.canPowerOff }
                ]
                delegate: Rectangle {
                    id: row
                    required property var modelData
                    visible: modelData.ok
                    width: list.width; height: root.px(36); radius: root.px(8)
                    color: rowArea.containsMouse ? Qt.tint(root.glass2, root.tint(root.accent, 0.07)) : "transparent"
                    Text {
                        x: root.px(14); anchors.verticalCenter: parent.verticalCenter
                        text: row.modelData.word
                        font.family: root.ui; font.pixelSize: root.px(13)
                        color: rowArea.containsMouse ? root.text : root.dim
                    }
                    MouseArea {
                        id: rowArea
                        anchors.fill: parent
                        hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                        onClicked: row.modelData.act === "reboot" ? sddm.reboot() : sddm.powerOff()
                    }
                }
            }
        }
    }
}
