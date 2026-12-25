pragma ComponentBehavior: Bound

import QtQuick

// The strip under the login, styled like Lilith's bar: 28 px tall, Gallant at 22 px, as wide as
// its cells, which are the session, the keyboard layout, CAPS while caps lock is on, and the host.
// A click on the session or the layout changes it when there is more than one; the key hint
// (F10, F9) shows only then.
Rectangle {
    id: strip

    required property GreeterPalette theme
    property GreeterMotion motion: null
    property string fontFamily: "monospace"
    property string sessionName
    property string layoutName
    property string hostName
    property bool capsLock
    property bool sessionSwitchable
    property bool layoutSwitchable
    // The cells type in when it turns true and erase when it turns false.
    property bool revealed: true
    readonly property bool capsShown: capsLock
    // Which cells show, in order: session, layout, caps, host.
    readonly property var shown: [sessionName !== "", layoutName !== "", capsLock, hostName !== ""]

    signal sessionClicked()
    signal layoutClicked()

    implicitWidth: cells.implicitWidth + 2
    implicitHeight: 28
    color: theme.face
    border.width: 1
    border.color: theme.deep
    antialiasing: false

    Row {
        id: cells

        x: 1
        y: 1
        height: strip.height - 2

        Repeater {
            model: ["session", "layout", "caps", "host"]

            Item {
                id: cell

                required property string modelData
                required property int index
                readonly property bool ruled: strip.shown.slice(0, index).indexOf(true) >= 0
                readonly property bool clickable: modelData === "session" ? strip.sessionSwitchable
                    : modelData === "layout" && strip.layoutSwitchable
                readonly property bool lit: modelData === "caps"
                readonly property string hint: !clickable ? "" : modelData === "session" ? "F10" : "F9"
                readonly property string label: modelData === "session" ? strip.sessionName
                    : modelData === "layout" ? strip.layoutName
                    : modelData === "caps" ? qsTr("CAPS") : strip.hostName

                visible: strip.shown[index]
                width: (ruled ? 1 : 0) + content.implicitWidth + 20
                height: parent.height
                Accessible.role: clickable ? Accessible.Button : Accessible.StaticText
                Accessible.name: label

                Rectangle {
                    visible: cell.ruled
                    width: 1
                    height: parent.height
                    color: strip.theme.deep
                }

                Rectangle {
                    visible: cell.lit
                    x: cell.ruled ? 1 : 0
                    width: parent.width - x
                    height: parent.height
                    color: strip.theme.accent
                }

                Row {
                    id: content

                    x: (cell.ruled ? 1 : 0) + 10
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 8

                    Text {
                        visible: cell.hint !== ""
                        text: cell.hint
                        color: strip.theme.muted
                        textFormat: Text.PlainText
                        font.family: strip.fontFamily
                        font.pixelSize: 22
                    }

                    TypedText {
                        motion: strip.motion
                        text: strip.revealed ? cell.label : ""
                        color: cell.lit ? strip.theme.textOnAccent
                            : area.containsMouse ? strip.theme.highlight : strip.theme.text
                        font.family: strip.fontFamily
                        font.pixelSize: 22
                    }
                }

                MouseArea {
                    id: area

                    anchors.fill: parent
                    enabled: cell.clickable
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: cell.modelData === "session" ? strip.sessionClicked() : strip.layoutClicked()
                }
            }
        }
    }
}
