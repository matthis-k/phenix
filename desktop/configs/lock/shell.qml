import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Services.Pam
import Quickshell.Wayland
import "theme" as ShellStyle
import "style/Phenix/Style" as UI
import "services" as Local
import "media" as Media

ShellRoot {
    id: root

    readonly property ShellStyle.PhenixTheme shellTheme: Local.Config.colors
    UI.ThemeBinding {
        tones: Local.Config.controlTones
        motion: Local.Config.motion.palette
        radius: root.shellTheme.radius
        controlHeight: root.shellTheme.controlHeight
        unit: root.shellTheme.unit
        density: root.shellTheme.density
    }

    Component.onCompleted: {
        Quickshell.watchFiles = false;
        startLock();
    }

    readonly property string locale: Quickshell.env("LC_ALL") || Quickshell.env("LC_MESSAGES") || Quickshell.env("LANG")
    readonly property string timeLocaleName: Quickshell.env("LC_ALL") || Quickshell.env("LC_TIME") || Quickshell.env("PHENIX_DEFAULT_TIME_LOCALE") || Quickshell.env("LANG")
    UI.ClockFormat {
        id: clockFormat
        date: clock.date
        formatLocaleName: root.timeLocaleName
        messageLocaleName: root.locale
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
    property string retryNotice: ""
    readonly property bool showWallpaper: Quickshell.env("PHENIX_LOCK_BACKGROUND") !== "blurred"
    readonly property string captureHelper: Quickshell.env("PHENIX_LOCK_CAPTURE_HELPER")
    readonly property string blurredFile: Quickshell.env("PHENIX_LOCK_BLURRED_FILE")
    readonly property string runtimeDirectory: Quickshell.env("XDG_RUNTIME_DIR")
    readonly property string blurredSource: {
        if (showWallpaper || !blurReady)
            return "";
        const prefix = runtimeDirectory.replace(/\/+$/, "") + "/";
        if (prefix === "/" || !prefix.startsWith("/") || !blurredFile.startsWith(prefix))
            return "";
        const parts = blurredFile.slice(1).split("/");
        if (parts.some(part => part === "" || part === "." || part === ".." || !/^[a-zA-Z0-9._-]+$/.test(part)))
            return "";
        return "file:///" + parts.join("/");
    }
    readonly property bool useWallpaper: blurredSource === ""
    readonly property url artworkSource: useWallpaper ? Qt.resolvedUrl("assets/rising-phenix.svg") : blurredSource
    readonly property string keyboardLayout: Quickshell.env("PHENIX_LOCK_KEYBOARD") || (Quickshell.env("XKB_DEFAULT_LAYOUT") || "").split(",")[0] || ""
    readonly property string keyboardVariant: (Quickshell.env("XKB_DEFAULT_VARIANT") || "").split(",")[0] || ""
    readonly property string busctl: Quickshell.env("PHENIX_LOCK_BUSCTL")
    property string powerStatus: ""

    function logindCall(method: string): list<string> {
        return [busctl, "--system", "--allow-interactive-authorization=no", "call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", method];
    }

    function canPower(action: string): bool {
        return action === "PowerOff" ? shutdown.available : action === "Reboot" ? restart.available : action === "Hibernate" ? hibernate.available : false;
    }

    function confirmPower(action: string): void {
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
            console.warn("Lock background capture exceeded its deadline");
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

    function begin(notice: string): void {
        if (!sessionLock.secure || pam.active || !root.lockRequested)
            return;
        root.retryNotice = notice;
        root.status = notice || qsTr("Starting authentication…");
        responseDeadline.restart();
        if (!pam.start()) {
            responseDeadline.stop();
            root.status = qsTr("Could not start authentication. Try again.");
        }
    }

    function submit(response: string): void {
        if (sessionLock.secure && root.canRespond && response.length > 0) {
            root.responding = true;
            root.status = "Checking…";
            responseDeadline.restart();
            pam.respond(response);
        }
    }

    // A stuck verifier must not leave the secure session unusable. Only a PAM
    // Success result can unlock; aborting an attempt never changes the lock.
    Timer {
        id: responseDeadline
        interval: 20000
        onTriggered: {
            if (!pam.active || !sessionLock.secure)
                return;
            const submitted = root.responding;
            pam.abort();
            root.responding = false;
            root.status = qsTr("Authentication timed out. Try again.");
            // Prepare a new prompt once. Never loop on a stalled startup.
            if (submitted)
                Qt.callLater(root.begin, root.status);
        }
    }

    PamContext {
        id: pam

        // Unset user authenticates the real user running the locker.
        config: "phenix-lock"

        onPamMessage: {
            if (responseRequired) {
                responseDeadline.stop();
                // All responses are masked, even if a PAM module requests echo.
                root.responding = false;
                const duplicate = String(message || "").trim().replace(/:\s*$/, "").toLocaleLowerCase() === qsTr("Password").toLocaleLowerCase();
                root.status = duplicate ? root.retryNotice : message;
                root.retryNotice = "";
            } else if (message) {
                root.status = message;
            }
        }

        onCompleted: result => {
            responseDeadline.stop();
            const submitted = root.responding;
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

            root.status = result === PamResult.Error ? qsTr("Authentication is unavailable. Try again.") : qsTr("Authentication failed. Try again.");
            // A rejected password should leave a focused, empty field.
            // Do not automatically retry errors, lockouts, or unprompted failures.
            if (submitted && result === PamResult.Failed)
                Qt.callLater(root.begin, root.status);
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
            color: root.shellTheme.mantle

            Item {
                anchors.fill: parent

                // The helper exposes only processed blur; raw pixels never reach QML.
                Rectangle {
                    anchors.left: parent.left
                    anchors.right: sidebar.left
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    color: root.shellTheme.crust
                    clip: true

                    Image {
                        anchors.centerIn: parent
                        width: parent.width
                        // Keep the entire bird on unusually narrow displays.
                        height: root.useWallpaper ? Math.min(parent.height, width / 0.63) : parent.height
                        source: root.artworkSource
                        cache: root.useWallpaper
                        sourceSize.width: root.useWallpaper ? Math.min(3840, Math.ceil(Math.max(width, height * 16 / 9))) : 0
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        visible: width > 0
                        onStatusChanged: {
                            if (status === Image.Ready && root.lockRequested && !root.showWallpaper && root.useWallpaper)
                                console.warn("Phenix lock loaded the fallback wallpaper");
                        }
                    }
                }

                UI.AuthSidebar {
                    id: sidebar
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    timeText: clockFormat.timeText
                    dateText: clockFormat.dateText
                    heading: qsTr("Session locked")

                    fields: [
                        UI.PasswordField {
                            id: password
                            Layout.fillWidth: true
                            focus: true
                            enabled: sessionLock.secure
                            readOnly: !root.canRespond
                            placeholderText: qsTr("Password")
                            inputMethodHints: Qt.ImhHiddenText | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText

                            onAccepted: {
                                const response = text;
                                clear();
                                root.submit(response);
                            }
                            // The lock does not need clipboard or selection shortcuts.
                            Keys.onPressed: event => {
                                if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && !pam.active) {
                                    root.begin("");
                                    event.accepted = true;
                                    return;
                                }
                                if (event.matches(StandardKey.Paste) || event.matches(StandardKey.Copy) || event.matches(StandardKey.Cut)) {
                                    event.accepted = true;
                                }
                            }
                        },
                        Label {
                            Layout.fillWidth: true
                            visible: text.length > 0
                            color: root.shellTheme.subtext1
                            wrapMode: Text.Wrap
                            text: root.status
                        },
                        UI.PlainButton {
                            Layout.fillWidth: true
                            primary: true
                            enabled: sessionLock.secure && (!pam.active || (root.canRespond && password.length > 0))
                            text: pam.active ? (root.canRespond ? qsTr("Unlock") : qsTr("Checking…")) : qsTr("Authenticate")
                            onClicked: {
                                if (pam.active)
                                    password.accepted();
                                else
                                    root.begin("");
                            }
                        },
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
                    ]
                    media: [
                        Media.MediaPlayerCard {
                            id: media
                            Layout.fillWidth: true
                            Layout.preferredHeight: root.shellTheme.controlHeight + root.shellTheme.layout.lg
                            visible: sessionLock.secure && !!media.playback?.source?.trackTitle
                            compact: true
                            monitoring: visible
                            allowDetails: false
                            allowRaise: false
                            allowArtwork: false
                            metadataLimit: 256
                            localIconDirectory: Qt.resolvedUrl("media/icons/").toString()
                            playback: Media.PrimaryMprisPlayer.primary
                        }
                    ]
                    options: [
                        UI.AuthInputStatus {
                            Layout.fillWidth: true
                            layoutName: root.keyboardLayout
                            layoutVariant: root.keyboardVariant
                            formatsLocale: clockFormat.formatLocale.name
                            interfaceLocale: root.locale
                        },
                        ShellStyle.AuthPowerRow {
                            theme: root.shellTheme
                            id: sessionPower
                            Layout.fillWidth: true
                            canHibernate: hibernate.available
                            canRestart: restart.available
                            canShutdown: shutdown.available
                            busy: powerRequest.running
                            status: root.powerStatus
                            onConfirmed: operation => root.confirmPower(operation)
                        }
                    ]
                }
                Shortcut {
                    sequence: "Escape"
                    enabled: sessionPower.pendingAction !== ""
                    onActivated: sessionPower.cancelConfirmation()
                }
            }
        }

        onSecureChanged: {
            root.powerStatus = "";
            if (secure) {
                // Start the PAM worker outside the initial surface setup.
                Qt.callLater(root.begin, "");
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
