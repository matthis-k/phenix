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

    Component.onCompleted: Quickshell.watchFiles = false

    // There is no unlock IPC and there is no non-Wayland fallback.
    property bool lockRequested: true
    property bool responding: false
    readonly property bool canRespond: pam.active && pam.responseRequired && !responding
    property string status: ""
    property bool showWallpaper: Quickshell.env("PHENIX_LOCK_BACKGROUND") === "wallpaper"

    // Keep the Wayland client alive after unlock so the compositor can
    // process unlock_and_destroy. IPC permits locking only.
    IpcHandler {
        target: "phenixLock"

        function request(): void {
            if (root.lockRequested)
                return;
            root.lockRequested = true;
            root.status = "";
            sessionLock.locked = true;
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
                const duplicate = String(message || "").trim().replace(/:\s*$/, "").toLocaleLowerCase()
                    === qsTr("Password").toLocaleLowerCase();
                root.status = duplicate ? "" : message;
            } else if (message) {
                root.status = message;
            }
        }

        onCompleted: result => {
            root.responding = false;
            if (result === PamResult.Success && sessionLock.secure) {
                root.lockRequested = false;
                sessionLock.locked = false;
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
        running: root.lockRequested && !sessionLock.secure
        onTriggered: Qt.exit(1)
    }

    WlSessionLock {
        id: sessionLock
        locked: true

        surface: WlSessionLockSurface {
            color: theme.mantle

            Item {
                anchors.fill: parent

                // Both choices are immutable artwork. Never source the backdrop
                // from the desktop, a screen capture, or compositor blur.
                Image {
                    anchors.fill: parent
                    source: root.showWallpaper ? "assets/rising-phenix.svg" : "assets/rising-phenix-blurred.jpg"
                    sourceSize: root.showWallpaper ? Qt.size(Math.min(3840, Math.max(320, width)), 0) : Qt.size(0, 0)
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                }

                Shortcut {
                    sequence: "Alt+B"
                    enabled: sessionLock.secure
                    onActivated: root.showWallpaper = !root.showWallpaper
                }

                ShellStyle.PlainButton {
                    theme: root.shellTheme
                    anchors.top: parent.top
                    anchors.right: parent.right
                    anchors.margins: theme.sectionGap
                    text: root.showWallpaper ? qsTr("Blur wallpaper") : qsTr("Show wallpaper")
                    enabled: sessionLock.secure
                    onClicked: root.showWallpaper = !root.showWallpaper
                }

                Rectangle {
                    anchors.fill: unlockForm
                    anchors.margins: -theme.unit * 4
                    radius: theme.radius
                    color: theme.mantle
                    border.color: theme.surface2
                }

                ColumnLayout {
                    id: unlockForm
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(336, Math.max(0, parent.width - theme.unit * 12))
                    // Give the centered Rising illustration room on wider displays.
                    x: parent.width >= 880 ? parent.width - width - theme.panelInset : (parent.width - width) / 2
                    spacing: theme.sectionGap

                    Label {
                        text: "Session locked"
                        color: theme.text
                        font.pixelSize: 24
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

                Rectangle {
                    id: media
                    readonly property var player: Media.PrimaryMprisPlayer.primary
                    anchors.left: parent.left
                    anchors.bottom: parent.bottom
                    anchors.margins: theme.sectionGap
                    width: Math.min(336, Math.max(0, parent.width - 2 * anchors.margins))
                    height: mediaContent.implicitHeight + 4 * theme.unit
                    visible: sessionLock.secure && parent.height >= 440 && !!player?.trackTitle
                    radius: theme.radius
                    color: theme.mantle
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
            }
        }

        onSecureChanged: {
            if (secure)
                root.begin();
        }
    }
}
