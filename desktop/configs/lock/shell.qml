import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Services.Pam
import Quickshell.Wayland
import "theme" as ShellStyle
import "media" as Media

ShellRoot {
    id: root

    readonly property alias shellTheme: theme
    ShellStyle.PhenixTheme {
        id: theme
    }

    Component.onCompleted: {
        Quickshell.watchFiles = false;
        startLock();
    }

    SystemClock {
        id: clock
        precision: SystemClock.Minutes
    }

    // There is no unlock IPC and there is no non-Wayland fallback.
    property bool lockRequested: false
    property bool lockIssued: false
    property bool blurReady: false
    property bool responding: false
    readonly property bool canRespond: pam.active && pam.responseRequired && !responding
    property string status: ""
    readonly property bool showWallpaper: Quickshell.env("PHENIX_LOCK_BACKGROUND") !== "blurred"
    readonly property string captureHelper: Quickshell.env("PHENIX_LOCK_CAPTURE_HELPER")
    readonly property string blurredFile: Quickshell.env("PHENIX_LOCK_BLURRED_FILE")
    readonly property string runtimeDirectory: Quickshell.env("XDG_RUNTIME_DIR")
    readonly property url artworkSource: {
        if (showWallpaper)
            return Qt.resolvedUrl("assets/rising-phenix.svg");
        if (!blurReady)
            return "";
        const prefix = runtimeDirectory.replace(/\/+$/, "") + "/";
        if (prefix === "/" || !prefix.startsWith("/") || !blurredFile.startsWith(prefix))
            return "";
        const parts = blurredFile.slice(1).split("/");
        if (parts.some(part => part === "" || part === "." || part === ".." || !/^[a-zA-Z0-9._-]+$/.test(part)))
            return "";
        return "file:///" + parts.join("/");
    }
    readonly property string keyboardLayout: Quickshell.env("PHENIX_LOCK_KEYBOARD") || Quickshell.env("XKB_DEFAULT_LAYOUT").split(",")[0] || ""
    readonly property string keyboardVariant: Quickshell.env("XKB_DEFAULT_VARIANT").split(",")[0] || ""
    readonly property string busctl: Quickshell.env("PHENIX_LOCK_BUSCTL")
    property string powerConfirmation: ""
    property string powerStatus: ""

    function logindCall(method: string): list<string> {
        return [busctl, "--system", "--allow-interactive-authorization=no", "call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", method];
    }

    function choosePower(action: string): void {
        if (sessionLock.secure && canPower(action) && !powerRequest.running) {
            root.powerConfirmation = action;
            root.powerStatus = "";
        }
    }

    function canPower(action: string): bool {
        return action === "PowerOff" ? shutdown.available : action === "Reboot" ? restart.available : action === "Hibernate" ? hibernate.available : false;
    }

    function confirmPower(): void {
        const action = root.powerConfirmation;
        root.powerConfirmation = "";
        if (!sessionLock.secure || !canPower(action) || powerRequest.running)
            return;
        root.powerStatus = qsTr("Sending request…");
        powerRequest.command = root.logindCall(action).concat(["b", "false"]);
        powerRequest.running = true;
    }

    component PowerCapability: Process {
        id: capability
        required property string method
        property bool available: false
        command: root.logindCall("Can" + method)
        stdout: StdioCollector {
            onStreamFinished: capability.available = sessionLock.secure && text.trim() === 's "yes"'
        }
        onExited: (code, _status) => {
            if (code !== 0)
                available = false;
        }
    }

    PowerCapability {
        id: shutdown
        method: "PowerOff"
    }
    PowerCapability {
        id: restart
        method: "Reboot"
    }
    PowerCapability {
        id: hibernate
        method: "Hibernate"
    }

    Process {
        id: powerRequest
        onExited: (code, _status) => {
            root.powerStatus = code === 0 ? qsTr("Request sent") : qsTr("Request declined");
        }
    }

    function startLock(): void {
        if (lockRequested)
            return;
        lockRequested = true;
        blurReady = false;
        root.status = "";
        if (!showWallpaper && captureHelper.startsWith("/") && !capture.running && !clearCapture.running) {
            capture.running = true;
            captureDeadline.start();
        } else {
            issueLock();
        }
    }

    function issueLock(): void {
        if (!lockRequested || lockIssued)
            return;
        lockIssued = true;
        sessionLock.locked = true;
    }

    Process {
        id: capture
        command: [root.captureHelper, "capture"]
        onExited: (code, _status) => {
            if (!root.lockRequested || root.lockIssued)
                return;
            captureDeadline.stop();
            root.blurReady = code === 0;
            root.issueLock();
        }
    }

    Timer {
        id: captureDeadline
        interval: 900
        onTriggered: {
            root.issueLock();
            capture.running = false;
        }
    }

    Process {
        id: clearCapture
        command: [root.captureHelper, "clear"]
    }

    // The persistent Wayland client accepts lock requests only.
    IpcHandler {
        target: "phenixLock"
        function request(): void {
            root.startLock();
        }
    }

    function begin(): void {
        if (!sessionLock.secure || pam.active || !root.lockRequested)
            return;
        root.status = "Starting authentication…";
        if (!pam.start())
            root.status = "Could not start authentication. Try again.";
    }

    function submit(response: string): void {
        if (sessionLock.secure && root.canRespond && response.length > 0) {
            root.responding = true;
            root.status = "Checking…";
            pam.respond(response);
        }
    }

    PamContext {
        id: pam

        // Unset user authenticates the real user running the locker.
        config: "phenix-lock"

        onPamMessage: {
            if (responseRequired) {
                // All responses are masked, even if a PAM module requests echo.
                root.responding = false;
                const duplicate = String(message || "").trim().replace(/:\s*$/, "").toLocaleLowerCase() === qsTr("Password").toLocaleLowerCase();
                root.status = duplicate ? "" : message;
            } else if (message) {
                root.status = message;
            }
        }

        onCompleted: result => {
            root.responding = false;
            if (result === PamResult.Success && sessionLock.secure) {
                root.lockRequested = false;
                root.lockIssued = false;
                root.blurReady = false;
                sessionLock.locked = false;
                if (!root.showWallpaper && root.captureHelper.startsWith("/"))
                    clearCapture.running = true;
                return;
            }

            root.status = result === PamResult.Error ? "Authentication is unavailable. Try again." : "Authentication failed. Try again.";
        }
    }

    // Only the compositor can confirm that all outputs are locked. Never
    // request credentials before confirmation, or present a desktop overlay
    // that could be mistaken for a lock on an unsupported compositor.
    Timer {
        interval: 10000
        running: root.lockIssued && !sessionLock.secure
        onTriggered: Qt.exit(1)
    }

    WlSessionLock {
        id: sessionLock

        surface: WlSessionLockSurface {
            color: theme.mantle

            Item {
                anchors.fill: parent

                // The helper exposes only processed blur; raw pixels never reach QML.
                Rectangle {
                    anchors.left: parent.left
                    anchors.right: sidebar.left
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    color: theme.crust
                    clip: true

                    Image {
                        anchors.centerIn: parent
                        width: parent.width
                        // Keep the entire bird on unusually narrow displays.
                        height: root.showWallpaper ? Math.min(parent.height, width / 0.63) : parent.height
                        source: root.artworkSource
                        cache: root.showWallpaper
                        sourceSize.width: root.showWallpaper ? Math.min(3840, Math.ceil(Math.max(width, height * 16 / 9))) : 0
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        visible: width > 0
                    }
                }

                Rectangle {
                    id: sidebar
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    width: Math.min(parent.width, Math.max(360, Math.min(440, parent.width / 4)))
                    color: theme.mantle

                    Rectangle {
                        width: 1
                        height: parent.height
                        color: theme.surface0
                    }

                    ScrollView {
                        id: viewport
                        anchors.fill: parent
                        contentWidth: availableWidth
                        contentHeight: pane.implicitHeight
                        clip: true

                        ColumnLayout {
                            id: pane
                            readonly property int inset: Math.min(theme.panelInset + theme.unit * 2, Math.floor(width / 8))
                            width: viewport.availableWidth
                            height: Math.max(viewport.availableHeight, implicitHeight)
                            spacing: theme.unit * 3

                            ColumnLayout {
                                Layout.fillWidth: true
                                Layout.leftMargin: pane.inset
                                Layout.rightMargin: pane.inset
                                Layout.topMargin: Math.min(64, Math.max(theme.sectionGap, viewport.availableHeight * 0.082))
                                spacing: 0

                                Text {
                                    Layout.fillWidth: true
                                    elide: Text.ElideRight
                                    text: {
                                        const locale = Qt.locale();
                                        const format = locale.timeFormat(Locale.ShortFormat).replace(/([:.]\s*)s{1,2}\b/g, "");
                                        return clock.date.toLocaleTimeString(locale, format);
                                    }
                                    color: theme.text
                                    font.pixelSize: Math.min(68, Math.floor(sidebar.width / 6))
                                }

                                Text {
                                    Layout.fillWidth: true
                                    elide: Text.ElideRight
                                    text: clock.date.toLocaleDateString(Qt.locale(), "dddd, d MMMM")
                                    color: theme.subtext1
                                    font.pixelSize: 17
                                }
                            }

                            Item {
                                Layout.fillHeight: true
                            }

                            ColumnLayout {
                                id: unlockForm
                                Layout.fillWidth: true
                                Layout.leftMargin: pane.inset
                                Layout.rightMargin: pane.inset
                                spacing: theme.unit * 3

                                Label {
                                    text: qsTr("Session locked")
                                    color: theme.text
                                    font.pixelSize: 25
                                    font.weight: Font.DemiBold
                                }

                                ShellStyle.PlainTextField {
                                    id: password
                                    theme: root.shellTheme
                                    Layout.fillWidth: true
                                    Layout.minimumHeight: Math.max(40, theme.controlHeight + theme.unit * 4)
                                    focus: true
                                    enabled: sessionLock.secure
                                    readOnly: !root.canRespond
                                    placeholderText: "Password"
                                    echoMode: TextInput.Password
                                    passwordMaskDelay: 0
                                    selectByMouse: false
                                    inputMethodHints: Qt.ImhHiddenText | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText

                                    onAccepted: {
                                        const response = text;
                                        clear();
                                        root.submit(response);
                                    }
                                    // The lock does not need clipboard or selection shortcuts.
                                    Keys.onPressed: event => {
                                        if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && !pam.active) {
                                            root.begin();
                                            event.accepted = true;
                                            return;
                                        }
                                        if (event.matches(StandardKey.Paste) || event.matches(StandardKey.Copy) || event.matches(StandardKey.Cut)) {
                                            event.accepted = true;
                                        }
                                    }
                                }

                                Label {
                                    Layout.fillWidth: true
                                    visible: text.length > 0
                                    color: theme.subtext1
                                    wrapMode: Text.Wrap
                                    text: root.status
                                }

                                ShellStyle.PlainButton {
                                    theme: root.shellTheme
                                    Layout.fillWidth: true
                                    Layout.minimumHeight: Math.max(36, theme.controlHeight + theme.unit * 3)
                                    enabled: sessionLock.secure && (!pam.active || (root.canRespond && password.length > 0))
                                    text: pam.active ? (root.canRespond ? "Unlock" : "Checking…") : "Authenticate"
                                    onClicked: {
                                        if (pam.active)
                                            password.accepted();
                                        else
                                            root.begin();
                                    }
                                }

                                Connections {
                                    target: pam
                                    function onPamMessage(): void {
                                        if (pam.responseRequired)
                                            password.forceActiveFocus();
                                    }
                                    function onResponseRequiredChanged(): void {
                                        if (!pam.responseRequired)
                                            password.clear();
                                    }
                                    function onCompleted(): void {
                                        password.clear();
                                        if (root.lockRequested)
                                            password.forceActiveFocus();
                                    }
                                }
                            }

                            Item {
                                Layout.fillHeight: true
                            }

                            Rectangle {
                                id: media
                                readonly property var player: Media.PrimaryMprisPlayer.primary
                                Layout.fillWidth: true
                                Layout.leftMargin: pane.inset
                                Layout.rightMargin: pane.inset
                                Layout.preferredHeight: mediaContent.implicitHeight + 4 * theme.unit
                                visible: sessionLock.secure && !!player?.trackTitle
                                radius: theme.radius
                                color: theme.base
                                border.color: theme.surface2

                                function metadata(value: string): string {
                                    return value.slice(0, 256).replace(/[\r\n\t]+/g, " ");
                                }

                                ColumnLayout {
                                    id: mediaContent
                                    anchors.fill: parent
                                    anchors.margins: 2 * theme.unit
                                    spacing: theme.unit

                                    Label {
                                        Layout.fillWidth: true
                                        color: theme.text
                                        textFormat: Text.PlainText
                                        text: media.visible ? media.metadata(media.player?.trackTitle ?? "") : ""
                                        elide: Text.ElideRight
                                    }

                                    Label {
                                        Layout.fillWidth: true
                                        visible: text.length > 0
                                        color: theme.subtext1
                                        textFormat: Text.PlainText
                                        text: media.visible ? media.metadata(media.player?.trackArtist ?? "") : ""
                                        elide: Text.ElideRight
                                    }

                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: theme.unit

                                        ShellStyle.PlainButton {
                                            theme: root.shellTheme
                                            Layout.fillWidth: true
                                            enabled: !!media.player?.canGoPrevious
                                            text: qsTr("Previous")
                                            onClicked: Media.PrimaryMprisPlayer.previous()
                                        }

                                        ShellStyle.PlainButton {
                                            theme: root.shellTheme
                                            Layout.fillWidth: true
                                            enabled: !!media.player?.canTogglePlaying
                                            text: media.player?.isPlaying ? qsTr("Pause") : qsTr("Play")
                                            onClicked: Media.PrimaryMprisPlayer.playPause()
                                        }

                                        ShellStyle.PlainButton {
                                            theme: root.shellTheme
                                            Layout.fillWidth: true
                                            enabled: !!media.player?.canGoNext
                                            text: qsTr("Next")
                                            onClicked: Media.PrimaryMprisPlayer.next()
                                        }
                                    }
                                }
                            }

                            ColumnLayout {
                                Layout.leftMargin: pane.inset
                                Layout.rightMargin: pane.inset
                                Layout.bottomMargin: pane.inset
                                Layout.fillWidth: true
                                spacing: theme.unit * 2

                                Label {
                                    Layout.fillWidth: true
                                    color: theme.subtext1
                                    text: root.keyboardLayout ? qsTr("Keyboard: %1").arg(root.keyboardLayout.toUpperCase() + (root.keyboardVariant ? " (" + root.keyboardVariant + ")" : "")) : qsTr("Keyboard layout unavailable")
                                    Accessible.description: qsTr("Configured keyboard layout")
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: theme.unit * 2
                                    visible: root.powerConfirmation === "" && (shutdown.available || restart.available || hibernate.available)
                                    Accessible.role: Accessible.Grouping
                                    Accessible.name: qsTr("Session")
                                    ShellStyle.LockSessionIconButton {
                                        Layout.fillWidth: true
                                        Layout.preferredWidth: 1
                                        theme: root.shellTheme
                                        visible: shutdown.available
                                        iconName: "system-shutdown-symbolic"
                                        accent: theme.red
                                        text: qsTr("Shutdown")
                                        onClicked: root.choosePower("PowerOff")
                                    }
                                    ShellStyle.LockSessionIconButton {
                                        Layout.fillWidth: true
                                        Layout.preferredWidth: 1
                                        theme: root.shellTheme
                                        visible: restart.available
                                        iconName: "system-reboot-symbolic"
                                        accent: theme.peach
                                        text: qsTr("Restart")
                                        onClicked: root.choosePower("Reboot")
                                    }
                                    ShellStyle.LockSessionIconButton {
                                        Layout.fillWidth: true
                                        Layout.preferredWidth: 1
                                        theme: root.shellTheme
                                        visible: hibernate.available
                                        iconName: "system-suspend-hibernate-symbolic"
                                        fallbackIconName: "weather-clear-night-symbolic"
                                        accent: theme.sapphire
                                        text: qsTr("Hibernate")
                                        onClicked: root.choosePower("Hibernate")
                                    }
                                }

                                Label {
                                    Layout.fillWidth: true
                                    visible: root.powerConfirmation !== "" || root.powerStatus !== ""
                                    color: theme.subtext1
                                    wrapMode: Text.Wrap
                                    text: root.powerConfirmation === "PowerOff" ? qsTr("Shut down this computer?") : root.powerConfirmation === "Reboot" ? qsTr("Restart this computer?") : root.powerConfirmation === "Hibernate" ? qsTr("Hibernate this computer?") : root.powerStatus
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    visible: root.powerConfirmation !== ""
                                    spacing: theme.unit * 2
                                    ShellStyle.PlainButton {
                                        Layout.fillWidth: true
                                        theme: root.shellTheme
                                        text: qsTr("Cancel")
                                        onClicked: {
                                            root.powerConfirmation = "";
                                            password.forceActiveFocus();
                                        }
                                    }
                                    ShellStyle.PlainButton {
                                        Layout.fillWidth: true
                                        theme: root.shellTheme
                                        text: qsTr("Confirm")
                                        onClicked: root.confirmPower()
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        onSecureChanged: {
            root.powerConfirmation = "";
            root.powerStatus = "";
            if (secure) {
                root.begin();
                if (root.busctl.startsWith("/")) {
                    shutdown.running = true;
                    restart.running = true;
                    hibernate.running = true;
                }
            } else {
                shutdown.available = false;
                restart.available = false;
                hibernate.available = false;
            }
        }
    }
}
