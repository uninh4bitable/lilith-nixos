import QtQuick

// The conversation with SDDM. submit() hands over the name, the password and the session; SDDM
// answers loginFailed or loginSucceeded. A denial stays on screen for 1.2 s (not scaled: it is
// there to be read), then the prompt returns. Another Enter while SDDM is busy, or a second
// loginFailed for the same attempt, changes nothing. The password lives in the field, so a
// clear is a request to it (clearRequested).
QtObject {
    id: login

    component State: QtObject {
        property string status: "idle"
    }

    property var proxy: null
    property string userName
    property int sessionIndex
    property string password
    property string notice
    // idle | verifying | denied | granted
    readonly property string status: run.status

    readonly property State run: State {}

    readonly property Timer denial: Timer {
        interval: 1200
        onTriggered: {
            if (login.run.status === "denied")
                login.run.status = "idle"
        }
    }

    readonly property Connections replies: Connections {
        target: login.proxy
        ignoreUnknownSignals: true

        function onLoginFailed() {
            if (login.run.status !== "verifying")
                return
            login.run.status = "denied"
            login.clear()
            login.denial.restart()
            login.failed()
        }

        function onLoginSucceeded() {
            if (login.run.status === "granted")
                return
            login.denial.stop()
            login.run.status = "granted"
            login.succeeded()
        }

        function onInformationMessage(message: string) {
            login.notice = message
        }
    }

    signal failed()
    signal succeeded()
    signal clearRequested()

    function submit() {
        if (!proxy || (run.status !== "idle" && run.status !== "denied"))
            return
        denial.stop()
        notice = ""
        run.status = "verifying"
        proxy.login(userName, password, sessionIndex)
    }

    function clear() {
        clearRequested()
    }
}
