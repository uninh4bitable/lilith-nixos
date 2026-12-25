import QtQuick

// A box: the theme's face with a 1 px rule in the deep
// tone. It can draw itself in (draw): the rule traces clockwise from the top-left corner (top,
// right, bottom, left: a quarter of the way each), then the face fills from the top in four
// steps, and the content shows once the face is down.
Item {
    id: box

    required property GreeterPalette theme
    property GreeterMotion motion: null
    property string fontFamily: "monospace"
    property color ruleColor: theme.deep
    // 0..0.8: the rule traces; 0.8..1: the face fills.
    property real reveal: 1
    readonly property bool drawn: reveal >= 1
    // Drawn share of each rule (top, right, bottom, left) and of the face (in quarters).
    readonly property var rules: {
        const t = Math.max(0, Math.min(1, reveal / 0.8)) * 4
        return [0, 1, 2, 3].map(i => Math.max(0, Math.min(1, t - i)))
    }
    readonly property real fill: Math.floor(Math.max(0, Math.min(1, (reveal - 0.8) / 0.2)) * 4 + 1e-6) / 4

    default property alias content: contentLayer.data

    function draw(delayMs: int) {
        drawAnimation.stop()
        if (!motion || motion.reduced) {
            reveal = 1
            return
        }
        reveal = 0
        pause.duration = motion.dur(delayMs)
        drawAnimation.start()
    }

    Rectangle {
        width: box.width
        height: Math.round(box.height * box.fill)
        color: box.theme.face
    }

    Rectangle {
        width: Math.round(box.width * box.rules[0])
        height: 1
        color: box.ruleColor
    }
    Rectangle {
        x: box.width - 1
        width: 1
        height: Math.round(box.height * box.rules[1])
        color: box.ruleColor
    }
    Rectangle {
        x: box.width - width
        y: box.height - 1
        width: Math.round(box.width * box.rules[2])
        height: 1
        color: box.ruleColor
    }
    Rectangle {
        y: box.height - height
        width: 1
        height: Math.round(box.height * box.rules[3])
        color: box.ruleColor
    }

    Item {
        id: contentLayer

        anchors.fill: parent
        visible: box.drawn
    }

    // Ends a draw at once (the intro was skipped).
    function finishDraw() {
        drawAnimation.stop()
        reveal = 1
    }

    SequentialAnimation {
        id: drawAnimation

        PauseAnimation {
            id: pause
        }
        NumberAnimation {
            target: box
            property: "reveal"
            from: 0
            to: 1
            duration: box.motion ? box.motion.slow : 0
        }
    }
}
