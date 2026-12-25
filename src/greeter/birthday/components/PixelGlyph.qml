pragma ComponentBehavior: Bound

import QtQuick

// A small pixel-art glyph (the padlock, the power icons): rows of '#' (lit) and '.' (dark), one
// square per lit pixel, without antialiasing, so it stays crisp at any whole pixel size.
Item {
    id: root

    property var rows: []
    property real pixel: 2
    property color color: "white"

    readonly property int columns: rows.reduce((m, r) => Math.max(m, r.length), 0)
    readonly property var lit: {
        const out = []
        for (let y = 0; y < rows.length; ++y) {
            for (let x = 0; x < rows[y].length; ++x) {
                if (rows[y][x] === "#")
                    out.push({ x: x, y: y })
            }
        }
        return out
    }

    implicitWidth: columns * pixel
    implicitHeight: rows.length * pixel

    Repeater {
        model: root.lit

        Rectangle {
            required property var modelData

            x: modelData.x * root.pixel
            y: modelData.y * root.pixel
            width: root.pixel
            height: root.pixel
            color: root.color
            antialiasing: false
        }
    }
}
