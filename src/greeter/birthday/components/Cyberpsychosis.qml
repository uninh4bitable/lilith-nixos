pragma ComponentBehavior: Bound

import QtQuick

// Lilith's Cyberpsychosis window glitch over one item (shaders/cyberpsychosis.frag): "error" for a
// failed login (0.32 s), "close" for the exit (0.37 s), both times the motion speed. It must be a
// sibling of its target. The target is captured and hidden only while it plays, and stays hidden
// after a close, since any frame can be the last. Without shaders the same timing plays as a
// flicker of the ground over the target.
Item {
    id: fx

    property Item target: null
    required property GreeterPalette theme
    property GreeterMotion motion: null
    property real intensity: 1.0
    // The slip unit in pixels (an ASCII cell).
    property real cell: 8
    readonly property bool running: anim.running
    readonly property bool closed: run.closed
    readonly property bool live: GraphicsInfo.api !== GraphicsInfo.Software && !run.failed
    // Room on each side for shifted bands, in target widths.
    readonly property real padX: 0.1

    signal finished(string kind)

    function play(kind: string) {
        if (!target)
            return
        anim.stop()
        run.kind = kind
        run.seed = Math.floor(Math.random() * 97)
        const ms = motion ? motion.dur(kind === "close" ? 370 : 320) : 0
        if (ms <= 0) {
            run.t = 1
            run.closed = run.closed || kind === "close"
            finished(kind)
            return
        }
        run.t = 0
        anim.duration = ms
        anim.start()
    }

    // Drops a running error glitch (a close always runs to its end).
    function stop() {
        if (anim.running && run.kind !== "close")
            anim.stop()
    }

    // The fallback: how much of the ground covers the target at t.
    function flicker(t: real, kind: string): real {
        const steps = kind === "close" ? [[0.15, 0.5], [0.35, 0.2], [0.55, 0.7], [0.75, 0.4], [1.01, 1]]
            : [[0.12, 0.85], [0.38, 0], [0.5, 0.55], [0.7, 0], [0.8, 0.3], [1.01, 0]]
        for (const [end, cover] of steps) {
            if (t < end)
                return cover
        }
        return kind === "close" ? 1 : 0
    }

    x: target ? target.x - target.width * padX : 0
    y: target ? target.y : 0
    width: target ? target.width * (1 + 2 * padX) : 0
    height: target ? target.height : 0

    QtObject {
        id: run

        property string kind: "error"
        property real t: 0
        property real seed: 0
        property bool closed: false
        property bool failed: false
    }

    NumberAnimation {
        id: anim

        target: run
        property: "t"
        from: 0
        to: 1
        onFinished: {
            if (run.kind === "close")
                run.closed = true
            fx.finished(run.kind)
        }
    }

    Loader {
        anchors.fill: parent
        active: fx.live && !!fx.target && (fx.running || run.closed)

        sourceComponent: ShaderEffect {
            readonly property var source: ShaderEffectSource {
                sourceItem: fx.target
                hideSource: true
                live: true
            }
            readonly property vector2d size: Qt.vector2d(Math.max(1, fx.target.width), Math.max(1, fx.target.height))
            readonly property vector2d pad: Qt.vector2d(fx.padX, 0)
            readonly property real cell: fx.cell
            readonly property color accent: fx.theme.accent
            readonly property real t: run.closed ? 1 : run.t
            readonly property real kind: run.kind === "close" ? 1 : 0
            readonly property real seed: run.seed
            readonly property real intensity: fx.intensity

            fragmentShader: "../shaders/cyberpsychosis.frag.qsb"
            onStatusChanged: {
                if (status === ShaderEffect.Error)
                    run.failed = true
            }
        }
    }

    Rectangle {
        x: fx.target ? fx.target.width * fx.padX : 0
        width: fx.target ? fx.target.width : 0
        height: parent.height
        color: fx.theme.ground
        visible: !fx.live && (fx.running || run.closed)
        opacity: run.closed ? 1 : fx.flicker(run.t, run.kind)
    }
}
