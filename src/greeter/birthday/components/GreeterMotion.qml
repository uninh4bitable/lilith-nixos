import QtQuick
import "config.js" as Config

// Durations and curves for the login, as lib/Motion.qml gives them to the shell: every duration
// times the user's animation speed (motionScale). reduceMotion, or speed 0, makes every change
// land at once and stops the loops.
QtObject {
    id: root

    property var cfg: null

    readonly property real speed: Config.real(cfg, "motionScale", "1.0", 0, 3)
    readonly property bool reduced: Config.flag(cfg, "reduceMotion", "false") || speed === 0

    readonly property int micro: dur(150)
    readonly property int fast: dur(200)
    readonly property int standard: dur(300)
    readonly property int gentle: dur(400)
    readonly property int slow: dur(600)

    readonly property int easeOut: Easing.OutCubic
    readonly property int easeMove: Easing.InOutCubic
    readonly property int easeArrive: Easing.OutExpo

    function dur(ms: int): int {
        return root.reduced ? 0 : Math.round(ms * root.speed)
    }
}
