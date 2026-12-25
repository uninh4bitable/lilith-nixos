import QtQuick

// Text that types itself, as a terminal prints: on a change the old text is erased backwards,
// then the new one types, charMs per character (times the motion speed). A block cursor can
// follow it; it blinks only once the text is complete, and never under reduced motion. Without
// motion (animated false, reduced, or none given) the text is simply shown.
Item {
    id: root

    property GreeterMotion motion: null
    property string text
    property color color
    property alias font: label.font
    property bool animated: true
    property bool cursor: false
    property int charMs: 14

    readonly property bool instant: !animated || !motion || motion.reduced
    readonly property int shown: Math.floor(typing.pos)
    readonly property string visibleText: typing.current.slice(0, shown)
    readonly property bool blinking: blink.running

    // Sized for the whole text on screen (the old one while it erases), so a layout never shifts
    // while it types or erases: the width moves to the new text only when nothing is shown.
    implicitWidth: metrics.advanceWidth + (cursor ? cursorBlock.width + 2 : 0)
    implicitHeight: label.implicitHeight

    function retype() {
        typing.stop()
        if (instant) {
            typing.current = text
            typing.pos = text.length
            return
        }
        const speed = motion.speed
        erase.duration = Math.round(typing.pos * charMs * speed / 2)
        type.to = text.length
        type.duration = Math.round(text.length * charMs * speed)
        if (typing.pos <= 0)
            typing.current = text
        typing.start()
    }

    onTextChanged: retype()
    Component.onCompleted: retype()

    TextMetrics {
        id: metrics

        font: label.font
        text: typing.current
    }

    Text {
        id: label

        text: root.visibleText
        color: root.color
        textFormat: Text.PlainText
    }

    Rectangle {
        id: cursorBlock

        property bool on: true

        x: label.contentWidth + (root.shown > 0 ? 2 : 0)
        anchors.verticalCenter: label.verticalCenter
        width: Math.round(label.font.pixelSize * 0.55)
        height: Math.round(label.font.pixelSize * 0.9)
        color: root.color
        visible: root.cursor && (on || !blink.running)
    }

    Timer {
        id: blink

        interval: 530
        repeat: true
        running: root.cursor && root.visible && !root.instant && root.shown === root.text.length
            && typing.current === root.text
        onRunningChanged: cursorBlock.on = true
        onTriggered: cursorBlock.on = !cursorBlock.on
    }

    SequentialAnimation {
        id: typing

        property string current: ""
        property real pos: 0

        NumberAnimation {
            id: erase

            target: typing
            property: "pos"
            to: 0
        }
        ScriptAction {
            script: typing.current = root.text
        }
        NumberAnimation {
            id: type

            target: typing
            property: "pos"
            from: 0
        }
    }
}
