pragma ComponentBehavior: Bound

import QtQuick

// Block digits on a 3x5 grid, as tty-clock draws them: a copy of the shell's
// components/common/RasterDigits.qml (same glyphs, cell and aspect), with cell transitions. When
// the text changes, cells that go dark leave at once and the new ones light 60-120 ms later in
// a scattered order; lightUp() lights every cell that way. The squares outlive a tick. Only
// digits and ':' are drawn.
Item {
    id: root

    property GreeterMotion motion: null
    property string text: "00:00"
    // Height of one cell in pixels; a glyph is 3 cells wide and 5 tall.
    property real cell: 12
    // Width / height of a cell: terminal characters are taller than wide.
    property real aspect: 0.65
    readonly property real cellWidth: Math.max(1, Math.round(cell * aspect))
    property real gap: 0
    property color color: "#fb373b"
    property bool animated: true

    // Rows top to bottom, three bits each (left to right).
    readonly property var glyphs: ({
        "0": [7, 5, 5, 5, 7], "1": [2, 2, 2, 2, 2], "2": [7, 1, 7, 4, 7], "3": [7, 1, 7, 1, 7],
        "4": [5, 5, 7, 1, 1], "5": [7, 4, 7, 1, 7], "6": [7, 4, 7, 5, 7], "7": [7, 1, 1, 1, 1],
        "8": [7, 5, 7, 5, 7], "9": [7, 5, 7, 1, 7]
    })

    // One entry per lit cell: column and row in cells (a separator column is one cell wide).
    readonly property var cells: run.cells
    readonly property int litCount: run.lit
    readonly property real contentWidth: {
        let w = 0
        for (let i = 0; i < text.length; i++)
            w += (text.charAt(i) === ":" ? 1 : 3) + 1
        return Math.max(0, w - 1) * cellWidth
    }

    implicitWidth: contentWidth
    implicitHeight: 5 * cell

    // The lit cells of `t`; with `every`, each cell a glyph could light (a digit's whole 3x5 block).
    function layout(t: string, every: bool): var {
        const out = []
        let gx = 0
        for (let i = 0; i < t.length; i++) {
            const ch = t.charAt(i)
            if (ch === ":") {
                out.push({ gx: gx, r: 1, key: gx + "," + 1 }, { gx: gx, r: 3, key: gx + "," + 3 })
                gx += 2
                continue
            }
            const rows = every && glyphs[ch] ? [7, 7, 7, 7, 7] : glyphs[ch]
            if (rows) {
                for (let r = 0; r < 5; r++) {
                    for (let c = 0; c < 3; c++) {
                        if (rows[r] & (4 >> c))
                            out.push({ gx: gx + c, r: r, key: (gx + c) + "," + r })
                    }
                }
            }
            gx += 4
        }
        return out
    }

    // A new time only relights squares; they are made again only when the shape changes
    // (9:59 -> 10:00), so the clock creates nothing while it ticks.
    function rebuild(spread: int) {
        run.spread = spread
        const cells = layout(text, false)
        const target = {}
        for (const c of cells)
            target[c.key] = true
        const shape = text.replace(/[0-9]/g, "0")
        if (shape !== run.shape) {
            run.before = Object.assign({}, run.litKeys)
            run.generation += 1
            run.shape = shape
            run.litKeys = {}
            run.lit = 0
            run.target = target
            run.cells = cells
            run.slots = layout(text, true)
        } else {
            run.target = target
            run.cells = cells
        }
    }

    // Every lit cell goes dark and comes back in a scattered order (the intro).
    function lightUp() {
        run.spread = 300
        const target = run.target
        run.target = {}
        run.target = target
    }

    onTextChanged: rebuild(60)
    Component.onCompleted: rebuild(60)

    QtObject {
        id: run

        property var slots: []
        property var cells: []
        property var target: ({})
        property var before: ({})
        property var litKeys: ({})
        property string shape: "-"
        property int generation: 0
        property int lit: 0
        property int spread: 60
    }

    Repeater {
        objectName: "squares"
        model: run.slots

        Rectangle {
            id: square

            required property var modelData
            readonly property bool wanted: run.target[modelData.key] === true
            property bool lit: false
            property int born: -1

            function setLit(on: bool) {
                // Squares of a replaced shape linger until deleted: they no longer count.
                if (lit === on || born !== run.generation)
                    return
                lit = on
                run.lit += on ? 1 : -1
                if (on)
                    run.litKeys[modelData.key] = true
                else
                    delete run.litKeys[modelData.key]
            }

            function follow(fresh: bool) {
                wait.stop()
                if (!wanted) {
                    setLit(false)
                    return
                }
                if (lit)
                    return
                if (!root.animated || !root.motion || root.motion.reduced || (fresh && run.before[modelData.key])) {
                    setLit(true)
                    return
                }
                let h = 7
                for (const ch of modelData.key)
                    h = (h * 31 + ch.charCodeAt(0)) % 997
                wait.interval = Math.max(1, root.motion.dur(60 + Math.round(h / 997 * run.spread)))
                wait.start()
            }

            x: modelData.gx * root.cellWidth
            y: modelData.r * root.cell
            width: root.cellWidth - root.gap
            height: root.cell - root.gap
            color: root.color
            antialiasing: false
            visible: lit

            onWantedChanged: follow(false)

            Timer {
                id: wait

                onTriggered: square.setLit(true)
            }

            Component.onCompleted: {
                born = run.generation
                follow(true)
            }
        }
    }
}
