import QtQuick

// SDDM's entry point. It hands SDDM's context objects (sddm, userModel, sessionModel, keyboard,
// config, primaryScreen) to the greeter, which never names them itself: the tests and the preview
// harness give it stand-ins.
Greeter {
    // SDDM's context properties, which qmllint cannot see.
    // qmllint disable unqualified
    proxy: sddm
    users: userModel
    sessions: sessionModel
    kbd: keyboard
    cfg: config
    primary: primaryScreen
    hostName: sddm.hostName
    // qmllint enable unqualified
    // Written by the shell's theme export (apply-app-theme.py write_greeter); fixed names only.
    dataDir: "file:///var/lib/birthday-greeter/"
}
