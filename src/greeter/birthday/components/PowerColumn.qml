pragma ComponentBehavior: Bound

import QtQuick

// Sleep, reboot and power off, one under the other. Each has to be held for 0.7 s, by the mouse or
// by F1, F2 and F3 (Greeter.routeKey): it fills up meanwhile, and empties if it is let go. The time
// is not scaled by the speed of the animations, or without them a click would be enough.
RasterBox {
    id: box

    property var proxy: null
    readonly property var actions: [
        { id: "sleep", key: "F1", label: qsTr("SLEEP"), call: "suspend", can: "canSuspend", glyph: [
            "....###....", "..##.......", ".##........", ".##........", "###........", "###........",
            "###........", ".##........", ".##........", "..##.......", "....###...."] },
        { id: "reboot", key: "F2", label: qsTr("REBOOT"), call: "reboot", can: "canReboot", glyph: [
            "...####.#..", "..#....###.", ".#.....####", "#..........", "#..........", "#.........#",
            "#.........#", "#.........#", ".#.......#.", "..#.....#..", "...#####..."] },
        { id: "off", key: "F3", label: qsTr("OFF"), call: "powerOff", can: "canPowerOff", glyph: [
            ".....#.....", ".....#.....", "..#..#..#..", ".#...#...#.", "#....#....#", "#....#....#",
            "#.........#", "#.........#", ".#.......#.", "..#.....#..", "...#####..."] }
    ]
    // Only what SDDM allows is there.
    readonly property var allowed: actions.filter(a => !!proxy && !!proxy[a.can]).map(a => a.id)
    // The action whose key is down.
    property string keyed

    signal activated(string action)

    // With no action allowed (a policy, or SDDM's --test-mode) the column would be an empty block.
    visible: allowed.length > 0

    component Tile: Rectangle {
        id: tile

        required property var modelData
        required property GreeterPalette theme
        property GreeterMotion motion: null
        property string fontFamily
        property bool keyed
        readonly property bool held: keyed || area.pressed
        readonly property bool hot: held || area.containsMouse
        readonly property color ink: hot ? theme.highlight : theme.text
        readonly property int dot: Math.max(1, Math.floor(Math.min(width * 0.4, height * 0.42) / 11))
        property real fill: 0
        // Once for each time it is held, however long.
        property bool done: false

        signal fired

        function dur(ms: int): int {
            return motion ? motion.dur(ms) : ms
        }

        objectName: "power-" + modelData.id
        color: theme.face
        Accessible.role: Accessible.Button
        Accessible.name: modelData.label
        onHeldChanged: if (!held) done = false
        onFillChanged: {
            if (fill < 1 || done)
                return
            done = true
            blink.restart()
            fired()
        }

        states: State {
            name: "filling"
            when: tile.held && !tile.done

            PropertyChanges { tile.fill: 1 }
        }
        transitions: [
            Transition {
                to: "filling"

                NumberAnimation { property: "fill"; duration: 700 }
            },
            Transition {
                from: "filling"

                NumberAnimation { property: "fill"; duration: tile.dur(350); easing.type: Easing.OutCubic }
            }
        ]

        Rectangle {
            id: level

            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: Math.round(parent.height * tile.fill)
            color: tile.theme.accent
            opacity: 0.32
        }

        Rectangle {
            id: light

            anchors.fill: parent
            color: tile.theme.accent
            opacity: 0

            NumberAnimation on opacity {
                id: blink

                running: false
                from: 0.7
                to: 0
                duration: tile.dur(500)
                easing.type: Easing.OutCubic
            }
        }

        Column {
            anchors.centerIn: parent
            spacing: tile.dot * 2

            PixelGlyph {
                anchors.horizontalCenter: parent.horizontalCenter
                rows: tile.modelData.glyph
                pixel: tile.dot
                color: tile.ink
                Accessible.ignored: true
            }

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: `<font color="${tile.theme.muted}">${tile.modelData.key}</font> ${tile.modelData.label}`
                textFormat: Text.StyledText
                color: tile.ink
                font { family: tile.fontFamily; pixelSize: Math.max(9, Math.round(Math.min(tile.width * 0.09, tile.height * 0.13))) }
            }
        }

        MouseArea {
            id: area

            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
        }
    }

    // What shows between the tiles.
    Rectangle {
        id: ground

        anchors { fill: parent; margins: 1 }
        color: box.theme.deep

        Column {
            spacing: 1

            Repeater {
                model: box.actions

                Tile {
                    theme: box.theme
                    motion: box.motion
                    fontFamily: box.fontFamily
                    keyed: box.keyed === modelData.id
                    visible: box.allowed.includes(modelData.id)
                    width: ground.width
                    height: Math.floor((ground.height + 1) / Math.max(1, box.allowed.length)) - 1
                    onFired: {
                        box.proxy[modelData.call]()
                        box.activated(modelData.id)
                    }
                }
            }
        }
    }
}
