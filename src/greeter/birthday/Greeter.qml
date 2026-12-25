pragma ComponentBehavior: Bound

import QtQuick
import "components"

// The login screen. Everything it shows comes from its properties, so it runs the same under
// SDDM (Main.qml) and in the tests and the preview harness. Keys: Enter logs in, Esc clears,
// Up/Down change the user, Tab edits the name, F10 the session, F9 the keyboard layout, and F1,
// F2 or F3 held for 0.7 s sleep, reboot or power off.
//
// Phases: intro (the ASCII prints; the boxes draw in by column, then the strip), ready, and
// leaving (the boxes glitch out while the ASCII unprints). A key or a click ends the intro at
// once, and the key still reaches the password.
FocusScope {
    id: root

    component NameEntry: QtObject {
        required property string name
    }

    property var proxy: null
    property var users: null
    property var sessions: null
    property var kbd: null
    property var cfg: null
    property bool primary: true
    property url dataDir
    property string hostName

    readonly property GreeterPalette theme: GreeterPalette { cfg: root.cfg }
    readonly property GreeterMotion motion: GreeterMotion { cfg: root.cfg }
    readonly property LoginController login: LoginController {
        proxy: root.proxy
        userName: root.userName
        sessionIndex: root.sessionIndex
        password: entry.text
        onClearRequested: entry.clear()
        onFailed: root.glitchError()
        onSucceeded: root.leave()
    }
    // intro | ready | leaving
    readonly property string phase: stage.phase

    readonly property var userNames: namesOf(userList)
    readonly property var sessionNames: namesOf(sessionList)
    // SDDM's last user: by index, else by name, else the first.
    readonly property int startUser: {
        const n = userNames.length
        if (!users || n === 0)
            return 0
        if (users.lastIndex >= 0 && users.lastIndex < n)
            return users.lastIndex
        return Math.max(0, userNames.indexOf(users.lastUser ?? ""))
    }
    property int userIndex: startUser
    property int sessionIndex: sessions && sessions.lastIndex >= 0 ? sessions.lastIndex : 0
    // A name typed by hand (Tab) that is not in the list.
    property string typedUser
    property bool editingUser: false
    readonly property string userName: typedUser !== "" ? typedUser : userNames[userIndex] ?? ""
    readonly property string sessionName: sessionNames[sessionIndex] ?? ""
    readonly property var layouts: kbd?.layouts ?? []
    readonly property string layoutName: layouts[kbd?.currentLayout ?? 0]?.shortName ?? ""
    readonly property bool capsLock: kbd?.capsLock ?? false
    readonly property int passwordLength: entry.length
    readonly property bool passwordFocused: entry.activeFocus
    readonly property string fontFamily: gallant.status === FontLoader.Ready ? gallant.font.family : "monospace"

    function namesOf(list: Instantiator): var {
        const out = []
        for (let i = 0; i < list.count; ++i) {
            const item = list.objectAt(i) as NameEntry
            out.push(item ? item.name : "")
        }
        return out
    }

    function startIntro() {
        field.startPrint()
        if (motion.reduced) {
            stage.phase = "ready"
            showStrip()
            return
        }
        stage.phase = "intro"
        // The lock's column stagger; each box then types its text.
        clock.draw(350)
        terminal.draw(440)
        power.draw(530)
        stripTimer.interval = motion.dur(620)
        stripTimer.start()
        introTimer.interval = motion.dur(1150)
        introTimer.start()
    }

    function skipIntro() {
        if (stage.phase !== "intro")
            return
        stripTimer.stop()
        introTimer.stop()
        field.finishPrint()
        clock.finishDraw()
        terminal.finishDraw()
        power.finishDraw()
        showStrip()
        stage.phase = "ready"
    }

    function showStrip() {
        stage.stripShown = true
        strip.revealed = true
    }

    function glitchError() {
        errorFx.play("error")
        const cw = field.cover.cellW, ch = field.cover.cellH
        field.tear(Qt.rect(board.x + terminal.x - 3 * cw, board.y + terminal.y - 3 * ch,
                           terminal.width + 6 * cw, terminal.height + 6 * ch))
    }

    function leave() {
        stage.phase = "leaving"
        errorFx.stop()
        closeFx.play("close")
        strip.revealed = false
        field.unprint()
    }

    // A ripple from the terminal for each character typed.
    function typed(length: int) {
        if (length > stage.typedLength)
            field.ripple(board.x + terminal.x + terminal.width / 2, board.y + terminal.y + terminal.height / 2)
        stage.typedLength = length
    }

    function cycleUser(step: int) {
        const n = userNames.length
        if (n < 2)
            return
        finishUserEdit(false)
        typedUser = ""
        userIndex = ((userIndex + step) % n + n) % n
    }

    function cycleSession(step: int) {
        const n = sessionNames.length
        if (n < 2)
            return
        sessionIndex = ((sessionIndex + step) % n + n) % n
    }

    function cycleLayout() {
        const n = layouts.length
        if (!kbd || n < 2)
            return
        kbd.currentLayout = (kbd.currentLayout + 1) % n
    }

    function editUser() {
        if (!primary || login.status === "verifying" || login.status === "granted")
            return
        editingUser = true
        const field = terminal.userField
        field.text = userName
        field.selectAll()
        field.forceActiveFocus()
    }

    // Back to the password; with commit, the typed name becomes the user (a listed one by index).
    function finishUserEdit(commit: bool) {
        if (!editingUser)
            return
        const name = terminal.userField.text.trim()
        editingUser = false
        if (commit && name !== "") {
            const i = userNames.indexOf(name)
            typedUser = i >= 0 ? "" : name
            if (i >= 0)
                userIndex = i
        }
        entry.forceActiveFocus()
    }

    // Runs before the focused field; keys it does not accept reach the field.
    function routeKey(event: KeyEvent, pressed: bool) {
        skipIntro()
        const hold = [Qt.Key_F1, Qt.Key_F2, Qt.Key_F3].indexOf(event.key)
        if (hold >= 0) {
            event.accepted = true
            if (event.isAutoRepeat)
                return
            power.keyed = pressed ? ["sleep", "reboot", "off"][hold] : ""
            return
        }
        if (!pressed)
            return
        switch (event.key) {
        case Qt.Key_Return:
        case Qt.Key_Enter:
            if (editingUser)
                finishUserEdit(true)
            else
                login.submit()
            break
        case Qt.Key_Escape:
            if (editingUser)
                finishUserEdit(false)
            else
                login.clear()
            break
        case Qt.Key_Tab:
        case Qt.Key_Backtab:
            if (editingUser)
                finishUserEdit(true)
            else
                editUser()
            break
        case Qt.Key_Up:
            cycleUser(-1)
            break
        case Qt.Key_Down:
            cycleUser(1)
            break
        case Qt.Key_F10:
            cycleSession(1)
            break
        case Qt.Key_F9:
            cycleLayout()
            break
        default:
            return
        }
        event.accepted = true
    }

    focus: true
    Component.onCompleted: startIntro()

    QtObject {
        id: stage

        property string phase: "intro"
        property bool stripShown: false
        property int typedLength: 0
    }

    Timer {
        id: stripTimer

        onTriggered: root.showStrip()
    }

    Timer {
        id: introTimer

        onTriggered: stage.phase = "ready"
    }

    FontLoader {
        id: gallant

        source: "fonts/GallantRasterTerm.ttf"
    }

    Instantiator {
        id: userList

        model: root.users
        delegate: NameEntry {}
    }

    Instantiator {
        id: sessionList

        model: root.sessions
        delegate: NameEntry {}
    }

    Board {
        id: places

        screenWidth: root.width
        screenHeight: root.height
    }

    AsciiField {
        id: field

        anchors.fill: parent
        theme: root.theme
        motion: root.motion
        dataDir: root.dataDir
    }

    // A click anywhere else ends the intro and returns to the password.
    MouseArea {
        anchors.fill: parent
        onPressed: {
            root.skipIntro()
            root.finishUserEdit(true)
            entry.forceActiveFocus()
        }
    }

    Item {
        id: board

        visible: root.primary
        x: places.x
        y: places.y
        width: places.width
        height: places.height

        ClockBox {
            id: clock

            theme: root.theme
            motion: root.motion
            fontFamily: root.fontFamily
            x: places.columns[0].x
            width: places.columns[0].width
            height: places.height
        }

        TerminalBox {
            id: terminal

            objectName: "terminal"
            theme: root.theme
            motion: root.motion
            fontFamily: root.fontFamily
            login: root.login
            userName: root.userName
            passwordLength: root.passwordLength
            capsLock: root.capsLock
            editingUser: root.editingUser
            keyRouter: router
            x: places.columns[1].x
            width: places.columns[1].width
            height: places.height
            onUserLineClicked: root.userNames.length > 1 ? root.cycleUser(1) : root.editUser()
        }

        PowerColumn {
            id: power

            objectName: "power"
            theme: root.theme
            motion: root.motion
            fontFamily: root.fontFamily
            proxy: root.proxy
            x: places.columns[2].x
            width: places.columns[2].width
            height: places.height
        }

        Cyberpsychosis {
            id: errorFx

            objectName: "cyber"
            target: terminal
            theme: root.theme
            motion: root.motion
            cell: Math.max(4, field.cover.cellW)
        }
    }

    Cyberpsychosis {
        id: closeFx

        objectName: "cyber-close"
        target: board
        theme: root.theme
        motion: root.motion
        cell: Math.max(4, field.cover.cellW)
        onFinished: stage.stripShown = false
    }

    StatusStrip {
        id: strip

        objectName: "strip"
        visible: root.primary && stage.stripShown
        revealed: false
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: places.margin
        width: implicitWidth
        height: implicitHeight
        theme: root.theme
        motion: root.motion
        fontFamily: root.fontFamily
        sessionName: root.sessionName
        layoutName: root.layoutName
        hostName: root.hostName
        capsLock: root.capsLock
        sessionSwitchable: root.sessionNames.length > 1
        layoutSwitchable: root.layouts.length > 1
        onSessionClicked: root.cycleSession(1)
        onLayoutClicked: root.cycleLayout()
    }

    // The password is typed here and never drawn: the terminal shows only its length.
    TextInput {
        id: entry

        objectName: "password"
        focus: true
        enabled: root.primary
        width: 1
        height: 1
        opacity: 0
        echoMode: TextInput.Password
        readOnly: root.login.status === "verifying" || root.login.status === "granted"
        inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
            | Qt.ImhHiddenText
        Keys.forwardTo: [router]
        Accessible.name: qsTr("Password")
        onTextChanged: root.typed(length)
        Accessible.passwordEdit: true
    }

    Item {
        id: router

        Keys.onPressed: event => root.routeKey(event, true)
        Keys.onReleased: event => root.routeKey(event, false)
    }
}
