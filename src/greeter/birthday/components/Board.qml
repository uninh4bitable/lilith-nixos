import QtQuick

// Where the boxes of the login stand: a strip of five by two squares in the middle of the screen,
// cut 2 : 2 : 1 for the clock, the terminal and the power column. Two squares are less than a third
// of the height, so the field stays in sight; on a narrow screen the width decides.
QtObject {
    property real screenWidth
    property real screenHeight

    readonly property var shares: [2, 2, 1]
    readonly property real side: Math.min(screenHeight * 0.1533, screenWidth * 0.176)
    readonly property real gap: side * 0.08
    // To the edges of the screen, for what stands there.
    readonly property int margin: Math.round(Math.max(screenWidth, 1600) / 320)

    readonly property var columns: {
        let at = 0
        return shares.map(share => {
            const column = { x: Math.round(at), width: Math.round(share * side) }
            at += share * side + gap
            return column
        })
    }
    readonly property int width: columns[2].x + columns[2].width
    readonly property int height: Math.round(side * 2 + gap)
    readonly property int x: Math.round((screenWidth - width) / 2)
    readonly property int y: Math.round((screenHeight - height) / 2)
}
