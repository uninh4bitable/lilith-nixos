import QtQuick
import "config.js" as Config

// The login's palette and ASCII grid, from SDDM's theme config: theme.conf (Crimson Red,
// DESIGN_SYSTEM.md ▸ Palette) merged with the shell's export, theme.conf.user. Every value is
// checked and kept within range; anything missing or malformed keeps its default, so the login
// is the rice's even before the first export.
QtObject {
    id: root

    property var cfg: null

    // Also the contents of theme.conf (tst_palette checks the two agree).
    readonly property var defaults: ({
        version: "1", theme: "crimson",
        ground: "#0b0303", face: "#1e0909", raised: "#310c0e", deep: "#591215",
        muted: "#9b272b", secondary: "#c7292e", text: "#e03b41", accent: "#fb373e",
        highlight: "#fb373e", urgent: "#ff685c", border: "#1e0909", borderFocus: "#fb373e",
        onAccent: "#0b0303", ink: "#fb373e",
        paper: "false", light: "false",
        cols: "384", rows: "108", cellWidth: "5", cellHeight: "10",
        outputWidth: "1920", outputHeight: "1080",
        ramp: "12", gamma: "0.35", cellGround: "0.2", bold: "0.3",
        clock24: "true", clockSeconds: "false", reduceMotion: "false", motionScale: "1.0"
    })

    readonly property string themeId: Config.word(cfg, "theme", defaults.theme)

    readonly property color ground: colour("ground")
    readonly property color face: colour("face")
    readonly property color raised: colour("raised")
    readonly property color deep: colour("deep")
    readonly property color muted: colour("muted")
    readonly property color secondary: colour("secondary")
    readonly property color text: colour("text")
    readonly property color accent: colour("accent")
    readonly property color highlight: colour("highlight")
    readonly property color urgent: colour("urgent")
    readonly property color border: colour("border")
    readonly property color borderFocus: colour("borderFocus")
    // Ink on an accent fill (key onAccent; a QML name may not start with "on" + capital).
    readonly property color textOnAccent: colour("onAccent")
    // The ASCII field's ink on Paper (ground -> ink); the dark themes glow ground -> deep -> accent.
    readonly property color ink: colour("ink")

    readonly property bool paper: Config.flag(cfg, "paper", defaults.paper)
    readonly property bool light: Config.flag(cfg, "light", defaults.light)
    readonly property bool clock24: Config.flag(cfg, "clock24", defaults.clock24)
    readonly property bool clockSeconds: Config.flag(cfg, "clockSeconds", defaults.clockSeconds)

    // The ASCII grid as the export rendered it for an output of outputWidth x outputHeight.
    readonly property int cols: Config.integer(cfg, "cols", defaults.cols, 1, 2048)
    readonly property int rows: Config.integer(cfg, "rows", defaults.rows, 1, 1024)
    readonly property int cellWidth: Config.integer(cfg, "cellWidth", defaults.cellWidth, 1, 64)
    readonly property int cellHeight: Config.integer(cfg, "cellHeight", defaults.cellHeight, 1, 64)
    readonly property int outputWidth: Config.integer(cfg, "outputWidth", defaults.outputWidth, 1, 16384)
    readonly property int outputHeight: Config.integer(cfg, "outputHeight", defaults.outputHeight, 1, 16384)
    readonly property int rampCount: Config.integer(cfg, "ramp", defaults.ramp, 2, 32)
    readonly property real gamma: Config.real(cfg, "gamma", defaults.gamma, 0.05, 4)
    readonly property real cellGround: Config.real(cfg, "cellGround", defaults.cellGround, 0, 1)

    function colour(key: string): color {
        return Config.colour(root.cfg, key, root.defaults[key])
    }
}
