import QtQuick

// The clock: block digits in the accent over the ISO date (with AM/PM in
// 12-hour mode), in a raster box. It ticks at the next minute, or second when seconds show, and
// only while it is shown.
RasterBox {
    id: box

    property date now: new Date()
    readonly property string suffix: theme.clock24 ? "" : now.getHours() < 12 ? " AM" : " PM"
    readonly property string dateText: Qt.formatDate(now, "yyyy-MM-dd") + suffix
    readonly property string digitsText: timeText(now)
    // Cells across the digits, separators one wide, one between glyphs.
    readonly property int cellsWide: {
        let n = 0
        for (const ch of digitsText)
            n += (ch === ":" ? 1 : 3) + 1
        return Math.max(1, n - 1)
    }

    function timeText(d: date): string {
        const pad = n => (n < 10 ? "0" : "") + n
        const h = d.getHours()
        let t = (theme.clock24 ? pad(h) : String((h + 11) % 12 + 1)) + ":" + pad(d.getMinutes())
        if (theme.clockSeconds)
            t += ":" + pad(d.getSeconds())
        return t
    }

    // Lights the digits cell by cell (the intro).
    function lightUp() {
        digits.lightUp()
    }

    function sync() {
        now = new Date()
        const ms = now.getMilliseconds()
        tick.interval = (theme.clockSeconds ? 1000 - ms : 60000 - now.getSeconds() * 1000 - ms) + 15
    }

    Component.onCompleted: sync()
    onDrawnChanged: {
        if (drawn)
            lightUp()
    }

    Column {
        anchors.centerIn: parent
        spacing: Math.round(digits.cell * 0.8)

        RasterDigits {
            id: digits

            objectName: "digits"

            anchors.horizontalCenter: parent.horizontalCenter
            motion: box.motion
            text: box.digitsText
            color: box.theme.accent
            cell: Math.max(3, Math.floor(Math.min(box.width * 0.84 / (box.cellsWide * aspect),
                                                  box.height * 0.5 / 5)))
        }

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: box.dateText
            color: box.theme.text
            font.family: box.fontFamily
            font.pixelSize: 16
        }
    }

    Timer {
        id: tick

        running: box.visible
        onTriggered: {
            box.sync()
            restart()
        }
    }
}
