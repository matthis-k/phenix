import QtQuick
import QtQuick.Layouts
import Phenix.Style as UI

Window {
    id: window

    required property SecretRequest request
    readonly property bool creating: request.creating
    readonly property bool mismatch: creating && repeated.text !== password.text
    readonly property int fittedHeight: Math.ceil(content.implicitHeight) + 40
    readonly property var theme: UI.PhenixConfig.controlTheme

    function submit(): void {
        if (!submitButton.enabled)
            return;
        const secret = password.text;
        password.clear();
        repeated.clear();
        request.accept(secret);
    }

    onClosing: close => {
        close.accepted = false;
        request.reject();
    }

    title: creating ? qsTr("Create keyring") : qsTr("Unlock keyring")
    visible: true
    color: UI.PhenixConfig.tones.window
    // A fixed size makes tiling compositors float the window.
    width: 400
    height: fittedHeight
    minimumWidth: width
    maximumWidth: width
    minimumHeight: fittedHeight
    maximumHeight: fittedHeight

    component Message: Text {
        Layout.fillWidth: true
        color: window.theme.subtext1
        font.pixelSize: 13
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }

    Shortcut {
        sequence: "Escape"
        onActivated: window.request.reject()
    }

    ColumnLayout {
        id: content
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: 20
        spacing: 12

        Text {
            Layout.fillWidth: true
            text: window.title
            color: window.theme.text
            font.pixelSize: 18
            font.bold: true
        }

        Message {
            text: window.creating
                ? qsTr("Choose a password for the keyring “%1”. Use your login password to have it unlock when you log in with it.").arg(window.request.collection)
                : qsTr("An application wants to use the keyring “%1”.").arg(window.request.collection)
        }

        UI.PasswordField {
            id: password
            objectName: "password"
            Layout.fillWidth: true
            focus: true
            enabled: !(window.request.busy)
            placeholderText: qsTr("Password")
            inputMethodHints: Qt.ImhHiddenText | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
            onAccepted: window.creating ? repeated.forceActiveFocus() : window.submit()
            onEnabledChanged: if (enabled) forceActiveFocus()
        }

        UI.PasswordField {
            id: repeated
            objectName: "repeated"
            Layout.fillWidth: true
            visible: window.creating
            enabled: password.enabled
            placeholderText: qsTr("Repeat password")
            inputMethodHints: password.inputMethodHints
            // Only the button creates a keyring without a password.
            onAccepted: if (password.length > 0) window.submit()
        }

        Message {
            text: {
                if (window.mismatch && repeated.length > 0)
                    return qsTr("The passwords do not match.");
                if (window.creating && password.length === 0)
                    return qsTr("Without a password, anyone who can read your files can read the keyring.");
                return window.request.error;
            }
            visible: text !== ""
            color: window.theme.text
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 4
            spacing: 8
            uniformCellSizes: true

            UI.PlainButton {
                Layout.fillWidth: true
                text: qsTr("Cancel")
                onClicked: window.request.reject()
            }
            UI.PlainButton {
                id: submitButton
                Layout.fillWidth: true
                primary: password.length > 0
                enabled: password.enabled && !window.mismatch && (window.creating || password.length > 0)
                text: !window.creating ? qsTr("Unlock")
                    : password.length > 0 ? qsTr("Create") : qsTr("No password")
                onClicked: window.submit()
            }
        }
    }
}
