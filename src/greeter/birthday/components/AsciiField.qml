pragma ComponentBehavior: Bound

import QtQuick

// The wallpaper as ASCII, drawn live by shaders/ascii.frag from the export's levels.png and
// glyphs.png: at rest it is the desktop's raster.png pixel for pixel, scaled to cover the screen
// as the export framed it. It prints itself in (startPrint), answers typing (ripple), a failed
// login (tear) and the exit (unprint), and asks for frames only while one of those runs.
// Without the grid files, or where the shader cannot run, it shows raster.png; without that,
// the plain ground. Only fixed file names are read from dataDir.
Item {
    id: field

    required property GreeterPalette theme
    required property GreeterMotion motion
    property url dataDir

    // levels.png and glyphs.png are there and fit the grid theme.conf.user describes.
    readonly property bool gridReady: levelsImage.status === Image.Ready
        && glyphsImage.status === Image.Ready
        && levelsImage.implicitWidth === theme.cols && levelsImage.implicitHeight === theme.rows
        && glyphsImage.implicitWidth === theme.rampCount * theme.cellWidth
        && glyphsImage.implicitHeight === theme.cellHeight
    readonly property bool live: gridReady && GraphicsInfo.api !== GraphicsInfo.Software
        && (effectLoader.item as ShaderEffect)?.status !== ShaderEffect.Error
    readonly property string mode: live ? "shader" : pictureImage.status === Image.Ready ? "image" : "plain"
    readonly property bool printing: run.printing
    readonly property bool busy: live && (run.printing || run.ripplesLive
        || tearAnimation.running || unprintAnimation.running)

    // The export's frame scaled to cover the screen, centred, and the grid inside it.
    readonly property var cover: coverGeometry(width, height)

    signal printed()

    function coverGeometry(w: real, h: real): var {
        const ow = theme.outputWidth, oh = theme.outputHeight
        const s = Math.max(w / ow, h / oh)
        // raster_wallpaper centres the grid in the output (ImageMagick's -gravity center -extent).
        const gx = Math.floor((ow - theme.cols * theme.cellWidth) / 2)
        const gy = Math.floor((oh - theme.rows * theme.cellHeight) / 2)
        return {
            cellW: theme.cellWidth * s, cellH: theme.cellHeight * s,
            originX: (w - ow * s) / 2 + gx * s, originY: (h - oh * s) / 2 + gy * s
        }
    }

    function startPrint() {
        run.shown = true
        if (!live || motion.reduced) {
            run.printT = 1e4
            printed()
            return
        }
        run.printStart = run.time
        run.printT = 0
        run.printing = true
    }

    function finishPrint() {
        run.shown = true
        run.printT = 1e4
        if (run.printing) {
            run.printing = false
            printed()
        }
    }

    // A ring from (x, y), in field coordinates; up to four at once, the oldest gives way.
    function ripple(x: real, y: real) {
        if (!live || motion.reduced)
            return
        const slots = run.ripples.slice()
        let pick = 0
        for (let i = 1; i < slots.length; ++i) {
            if (slots[i].z < slots[pick].z)
                pick = i
        }
        slots[pick] = Qt.vector4d(x, y, run.time, 1)
        run.ripples = slots
        run.ripplesLive = true
    }

    // The rows inside band slide by whole cells and scramble, then settle.
    function tear(band: rect) {
        if (!live || motion.reduced)
            return
        run.tearBand = Qt.vector4d(band.x, band.y, band.width, band.height)
        tearAnimation.restart()
    }

    // The exit: the field erases along its print sweep (the picture fades).
    function unprint() {
        run.shown = false
        if (!live)
            return
        if (motion.reduced)
            run.unprintT = 1.02
        else
            unprintAnimation.restart()
    }

    QtObject {
        id: run

        property bool shown: false
        property bool printing: false
        property real printStart: 0
        property real printT: -1
        property real time: 0
        property bool ripplesLive: false
        property var ripples: [Qt.vector4d(0, 0, -10, 0), Qt.vector4d(0, 0, -10, 0),
            Qt.vector4d(0, 0, -10, 0), Qt.vector4d(0, 0, -10, 0)]
        property real tearAmt: 0
        property vector4d tearBand: Qt.vector4d(0, 0, 0, 0)
        property real unprintT: 0
        // The sweep's length; the last cell then still shows its head and random glyphs.
        readonly property real printDuration: field.motion.dur(1150) / 1000
        readonly property real settle: 0.04 + 0.12

        function advance(dt: real) {
            time += dt
            if (printing) {
                printT = time - printStart
                if (printT >= printDuration + settle)
                    field.finishPrint()
            }
            ripplesLive = ripples.some(r => r.w > 0 && time - r.z < 0.6)
        }
    }

    Rectangle {
        anchors.fill: parent
        color: field.theme.ground
    }

    // The fallback: the same field as a picture, framed like the export.
    Image {
        id: pictureImage

        anchors.fill: parent
        source: field.live || field.dataDir.toString() === "" ? "" : field.dataDir + "raster.png"
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
        cache: false
        smooth: false
        visible: field.mode === "image"
        opacity: run.shown && status === Image.Ready ? 1 : 0

        Behavior on opacity {
            OpacityAnimator {
                duration: field.motion.standard
                easing.type: field.motion.easeOut
            }
        }
    }

    // Textures only, never drawn: exact texels, so neither smoothing nor mipmaps.
    Image {
        id: levelsImage

        source: field.dataDir.toString() === "" ? "" : field.dataDir + "levels.png"
        visible: false
        smooth: false
        mipmap: false
        cache: false
    }

    Image {
        id: glyphsImage

        source: field.dataDir.toString() === "" ? "" : field.dataDir + "glyphs.png"
        visible: false
        smooth: false
        mipmap: false
        cache: false
    }

    Loader {
        id: effectLoader

        anchors.fill: parent
        active: field.gridReady && field.GraphicsInfo.api !== GraphicsInfo.Software
        // At rest the field is drawn once into a texture: a clock tick or the cursor's blink then
        // costs a copy of it, not the ASCII shader over the whole screen.
        layer.enabled: effectLoader.active && !field.busy
        layer.smooth: false

        sourceComponent: ShaderEffect {
            readonly property vector2d viewSize: Qt.vector2d(width, height)
            readonly property vector2d grid: Qt.vector2d(field.theme.cols, field.theme.rows)
            readonly property vector2d cellPx: Qt.vector2d(field.cover.cellW, field.cover.cellH)
            readonly property vector2d origin: Qt.vector2d(field.cover.originX, field.cover.originY)
            readonly property vector2d glyphCell: Qt.vector2d(field.theme.cellWidth, field.theme.cellHeight)
            readonly property real rampCount: field.theme.rampCount
            readonly property real gamma: field.theme.gamma
            readonly property real cellGround: field.theme.cellGround
            readonly property real paper: field.theme.paper ? 1 : 0
            readonly property color ground: field.theme.ground
            readonly property color deep: field.theme.deep
            readonly property color accent: field.theme.accent
            readonly property color inkColor: field.theme.ink
            readonly property real printT: run.printT
            readonly property real printDur: run.printDuration
            readonly property real time: run.time
            readonly property vector4d ripple0: run.ripples[0]
            readonly property vector4d ripple1: run.ripples[1]
            readonly property vector4d ripple2: run.ripples[2]
            readonly property vector4d ripple3: run.ripples[3]
            readonly property real tearAmt: run.tearAmt
            readonly property vector4d tearBand: run.tearBand
            readonly property real unprintT: run.unprintT
            readonly property Image levels: levelsImage
            readonly property Image glyphs: glyphsImage

            fragmentShader: "../shaders/ascii.frag.qsb"
        }
    }

    // Only while something moves: at rest no frame is asked for and no uniform changes.
    FrameAnimation {
        running: field.busy && field.visible
        onTriggered: run.advance(frameTime)
    }

    NumberAnimation {
        id: tearAnimation

        target: run
        property: "tearAmt"
        from: 1
        to: 0
        duration: field.motion.dur(420)
        easing.type: Easing.OutCubic
    }

    NumberAnimation {
        id: unprintAnimation

        target: run
        property: "unprintT"
        from: 0
        to: 1.02
        duration: field.motion.dur(350)
        easing.type: Easing.InOutCubic
    }
}
