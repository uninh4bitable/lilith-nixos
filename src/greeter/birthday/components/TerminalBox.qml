pragma ComponentBehavior: Bound

import QtQuick

// The login terminal: the inverted LILITH / BIRTHDAY bar, the pixel
// padlock (its shackle opens on success), a login line with the user, fourteen squares for the
// password and a typed status line. While SDDM verifies, one lit square runs along the row.
RasterBox {
    id: box

    required property LoginController login
    property string userName
    property int passwordLength
    property bool capsLock
    property bool editingUser
    // Gets the keys of the name field first (Greeter.routeKey).
    property Item keyRouter: null
    readonly property TextInput userField: userInput

    readonly property int pixel: Math.max(1, Math.floor(Math.min(width, height) / 36))
    readonly property bool verifying: login.status === "verifying"
    readonly property bool denied: login.status === "denied"
    readonly property bool granted: login.status === "granted"
    readonly property color ink: denied ? theme.urgent : theme.accent
    readonly property int lineSize: Math.max(8, Math.round(height * 0.058))
    readonly property string statusText: granted ? qsTr("ACCESS GRANTED")
        : verifying ? qsTr("VERIFYING…")
        : denied && passwordLength === 0 ? qsTr("ACCESS DENIED")
        : capsLock ? qsTr("CAPS LOCK")
        : login.notice !== "" && passwordLength === 0 ? login.notice
        : qsTr("PASSWORD  [ENTER]")
    // The status shrinks to fit a long PAM message on one line.
    readonly property int statusSize: Math.max(8, Math.min(Math.round(height * 0.063),
        Math.floor(width * 0.86 * 100 / Math.max(1, statusMetrics.advanceWidth))))
    property real runner: 0
    readonly property int runnerIndex: Math.floor(runner) % 14

    signal userLineClicked()

    TextMetrics {
        id: statusMetrics

        font.family: box.fontFamily
        font.pixelSize: 100
        text: box.statusText
    }

    Rectangle {
        width: box.width
        height: Math.round(box.height * 0.13)
        color: box.theme.text

        Text {
            anchors.centerIn: parent
            text: qsTr("LILITH  /  BIRTHDAY")
            color: box.theme.face
            textFormat: Text.PlainText
            font.family: box.fontFamily
            font.pixelSize: Math.round(parent.height * 0.52)
            font.letterSpacing: box.pixel * 0.25
        }
    }

    Item {
        anchors.horizontalCenter: parent.horizontalCenter
        y: Math.round(box.height * 0.2)
        width: 11 * box.pixel
        height: 12 * box.pixel
        Accessible.ignored: true

        // Only the shackle moves on success. The keyhole cuts through to the face.
        Rectangle {
            width: 7 * box.pixel
            height: 7 * box.pixel
            x: (box.granted ? 7 : 2) * box.pixel
            y: box.granted ? -box.pixel : 0
            border.width: 2 * box.pixel
            border.color: box.ink
            color: "transparent"
            antialiasing: false

            Behavior on x {
                enabled: !!box.motion && !box.motion.reduced

                NumberAnimation {
                    duration: box.motion ? box.motion.fast : 0
                    easing.type: Easing.OutCubic
                }
            }
        }

        Rectangle {
            width: parent.width
            height: 7 * box.pixel
            anchors.bottom: parent.bottom
            color: box.ink
            antialiasing: false

            Rectangle {
                anchors.centerIn: parent
                width: box.pixel
                height: 3 * box.pixel
                color: box.theme.face

                Rectangle {
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: 3 * box.pixel
                    height: 2 * box.pixel
                    color: parent.color
                }
            }
        }
    }

    Item {
        id: loginLine

        x: Math.round(box.width * 0.08)
        width: box.width - 2 * x
        y: Math.round(box.height * 0.555)
        height: Math.round(box.height * 0.1)
        Accessible.role: Accessible.Button
        Accessible.name: qsTr("login: %1").arg(box.userName)

        Row {
            anchors.centerIn: parent
            spacing: Math.round(box.lineSize * 0.5)

            Text {
                text: qsTr("login:")
                color: box.theme.secondary
                textFormat: Text.PlainText
                font.family: box.fontFamily
                font.pixelSize: box.lineSize
            }

            Item {
                width: box.editingUser ? Math.max(box.lineSize, userInput.contentWidth + box.lineSize * 0.6)
                    : shownName.implicitWidth
                height: box.lineSize * 1.3

                TypedText {
                    id: shownName

                    anchors.verticalCenter: parent.verticalCenter
                    visible: !box.editingUser
                    motion: box.motion
                    // Types once the box is drawn.
                    text: box.drawn ? box.userName : ""
                    color: box.theme.text
                    font.family: box.fontFamily
                    font.pixelSize: box.lineSize
                }

                TextInput {
                    id: userInput

                    property bool blinkOn: true

                    anchors.verticalCenter: parent.verticalCenter
                    width: loginLine.width * 0.7
                    visible: box.editingUser
                    color: box.theme.text
                    selectionColor: box.theme.accent
                    selectedTextColor: box.theme.textOnAccent
                    font.family: box.fontFamily
                    font.pixelSize: box.lineSize
                    maximumLength: 64
                    inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText
                    Keys.forwardTo: box.keyRouter ? [box.keyRouter] : []
                    Accessible.name: qsTr("User name")
                    cursorDelegate: Rectangle {
                        width: Math.round(userInput.font.pixelSize * 0.55)
                        color: box.theme.text
                        visible: userInput.activeFocus && userInput.blinkOn
                    }

                    Timer {
                        interval: 530
                        repeat: true
                        running: userInput.activeFocus && !!box.motion && !box.motion.reduced
                        onRunningChanged: userInput.blinkOn = true
                        onTriggered: userInput.blinkOn = !userInput.blinkOn
                    }
                }

                Rectangle {
                    visible: box.editingUser
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: 1
                    color: box.theme.borderFocus
                }
            }
        }

        MouseArea {
            anchors.fill: parent
            enabled: !box.editingUser
            cursorShape: Qt.PointingHandCursor
            onClicked: box.userLineClicked()
        }
    }

    Row {
        anchors.horizontalCenter: parent.horizontalCenter
        y: Math.round(box.height * 0.7)
        spacing: Math.max(1, Math.floor(box.pixel / 2))
        Accessible.ignored: true

        Repeater {
            model: 14

            Rectangle {
                required property int index

                width: box.pixel
                height: box.pixel
                antialiasing: false
                color: box.granted || (box.verifying ? (!box.motion || box.motion.reduced
                    || index === box.runnerIndex) : index < box.passwordLength)
                    ? box.theme.text : box.theme.deep
            }
        }
    }

    TypedText {
        anchors.horizontalCenter: parent.horizontalCenter
        y: Math.round(box.height * 0.75 + (box.height * 0.25 - height) / 2)
        motion: box.motion
        text: box.drawn ? box.statusText : ""
        color: box.denied ? box.theme.urgent : box.theme.text
        cursor: true
        font.family: box.fontFamily
        font.pixelSize: box.statusSize
    }

    NumberAnimation on runner {
        from: 0
        to: 14
        duration: box.motion ? box.motion.dur(600) : 600
        loops: Animation.Infinite
        running: box.verifying && box.visible && !!box.motion && !box.motion.reduced
    }
}
