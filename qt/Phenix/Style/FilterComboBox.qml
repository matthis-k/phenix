import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts

FocusScope {
    id: control
    property var theme: PhenixConfig.controlTheme
    property var choices: []
    property string idRole: "id"
    property string labelRole: "name"
    property string placeholderText: ""
    property bool openAbove: false
    property bool showAvatars: false
    property alias editText: input.text
    readonly property var matched: resolve(editText)
    readonly property string value: matched ? String(matched[idRole]) : editText.trim()
    readonly property bool custom: value !== "" && !matched
    readonly property var suggestions: {
        const needle = filtering ? editText.trim().toLocaleLowerCase() : "";
        if (!needle)
            return choices;
        return choices.filter(entry => String(entry[labelRole]).toLocaleLowerCase().includes(needle)
            || String(entry[idRole]).toLocaleLowerCase().includes(needle));
    }
    property bool edited: false
    property bool filtering: false
    property string explicitId: ""
    property int highlighted: -1
    property string _highlightedId: ""
    signal accepted()

    activeFocusOnTab: true
    implicitHeight: input.implicitHeight
    implicitWidth: 168

    function resolve(text) {
        const query = text.trim();
        if (!query)
            return null;
        const selected = choices.find(entry => String(entry[idRole]) === explicitId && String(entry[labelRole]) === query);
        if (selected)
            return selected;
        const exactId = choices.find(entry => String(entry[idRole]) === query);
        if (exactId)
            return exactId;
        const labels = choices.filter(entry => String(entry[labelRole]).toLocaleLowerCase() === query.toLocaleLowerCase());
        return labels.length === 1 ? labels[0] : null;
    }

    function useEntry(entry) {
        edited = true;
        explicitId = String(entry[idRole]);
        input.text = String(entry[labelRole]);
        menu.close();
        input.forceActiveFocus();
    }

    function selectText() {
        menu.close();
        input.forceActiveFocus(Qt.ShortcutFocusReason);
        input.selectAll();
    }

    function startWithFirst() {
        if (!edited && choices.length > 0) {
            const entry = choices.find(item => String(item[idRole]) === explicitId) || choices[0];
            explicitId = String(entry[idRole]);
            input.text = String(entry[labelRole]);
        }
    }

    function toggleMenu() {
        if (menu.opened) {
            menu.close();
        } else {
            filtering = false;
            highlighted = -1;
            if (suggestions.length > 0)
                menu.open();
        }
        input.forceActiveFocus();
    }

    onHighlightedChanged: {
        _highlightedId = highlighted >= 0 && highlighted < suggestions.length
            ? String(suggestions[highlighted][idRole]) : "";
    }
    onSuggestionsChanged: {
        // A provider can refresh or reorder while the user is navigating.
        // Never reinterpret the same index as a different choice.
        if (_highlightedId)
            highlighted = suggestions.findIndex(entry => String(entry[idRole]) === _highlightedId);
        if (!suggestions.length && menu?.opened)
            menu.close();
    }
    onChoicesChanged: startWithFirst()
    Component.onCompleted: startWithFirst()
    onEnabledChanged: if (!enabled) menu.close()

    PlainTextField {
        id: input
        anchors.fill: parent
        focus: true
        theme: control.theme
        placeholderText: control.placeholderText
        maximumLength: 256
        inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
        implicitHeight: theme.authControlHeight ?? Math.max(36, theme.controlHeight + theme.unit * 3)
        leftPadding: avatar.visible ? 42 : theme.unit * 3
        rightPadding: arrow.width + theme.unit
        selectByMouse: true

        onActiveFocusChanged: {
            if (!activeFocus)
                menu.close();
        }

        onTextEdited: {
            control.edited = true;
            control.explicitId = "";
            control.filtering = true;
            control.highlighted = -1;
            if (control.suggestions.length > 0)
                menu.open();
            else
                menu.close();
        }

        onAccepted: {
            if (menu.opened && control.highlighted >= 0 && control.highlighted < control.suggestions.length)
                control.useEntry(control.suggestions[control.highlighted]);
            else {
                menu.close();
                control.accepted();
            }
        }

        Keys.onDownPressed: event => {
            if (!menu.opened)
                control.toggleMenu();
            if (menu.opened && control.suggestions.length > 0)
                control.highlighted = (control.highlighted + 1) % control.suggestions.length;
            event.accepted = true;
        }
        Keys.onUpPressed: event => {
            if (menu.opened && control.suggestions.length > 0)
                control.highlighted = control.highlighted <= 0 ? control.suggestions.length - 1 : control.highlighted - 1;
            event.accepted = menu.opened;
        }
        Keys.onEscapePressed: event => {
            event.accepted = menu.opened;
            menu.close();
        }
        Keys.onTabPressed: event => {
            menu.close();
            event.accepted = false;
        }
    }

    component Avatar: Rectangle {
        required property var entry
        width: 26
        height: 26
        radius: 13
        color: control.theme.surface0
        Text {
            anchors.centerIn: parent
            visible: picture.status !== Image.Ready
            text: String(parent.entry?.[control.labelRole] ?? "?").slice(0, 1).toUpperCase()
            color: control.theme.blue
        }
        Image {
            id: picture
            anchors.fill: parent
            source: parent.entry?.avatar ?? ""
            sourceSize: Qt.size(52, 52)
            fillMode: Image.PreserveAspectFit
            asynchronous: true
        }
    }

    Avatar {
        id: avatar
        anchors.left: parent.left
        anchors.leftMargin: control.theme.unit * 2
        anchors.verticalCenter: parent.verticalCenter
        visible: control.showAvatars && !!entry
        entry: control.matched
    }

    Controls.ToolButton {
        id: arrow
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        width: 36
        height: control.height
        enabled: control.enabled && control.choices.length > 0
        focusPolicy: Qt.NoFocus
        Accessible.name: qsTr("Show suggestions")
        background: null
        contentItem: Text {
            text: "⌄"
            color: control.theme.subtext1
            font.pixelSize: 16
            verticalAlignment: Text.AlignVCenter
            horizontalAlignment: Text.AlignHCenter
        }
        onClicked: control.toggleMenu()
    }

    Controls.Popup {
        id: menu
        y: control.openAbove ? -height - 4 : control.height + 4
        width: control.width
        height: Math.min(208, control.suggestions.length * 38 + 8)
        padding: 4
        focus: false
        popupType: Controls.Popup.Item
        closePolicy: Controls.Popup.CloseOnEscape | Controls.Popup.CloseOnPressOutsideParent
        background: Rectangle {
            radius: Math.max(0, control.theme.radius - control.theme.unit)
            color: control.theme.base
            border.color: control.theme.surface1
        }
        contentItem: ListView {
            objectName: "filterComboSuggestions"
            clip: true
            model: control.suggestions
            currentIndex: control.highlighted
            delegate: Controls.ItemDelegate {
                required property int index
                required property var modelData
                width: ListView.view.width
                height: 38
                highlighted: index === control.highlighted
                focusPolicy: Qt.NoFocus
                Accessible.name: String(modelData[control.labelRole])
                background: Rectangle {
                    radius: Math.max(0, control.theme.radius - control.theme.unit * 2)
                    color: parent.highlighted || parent.hovered ? control.theme.surface0 : "transparent"
                }
                contentItem: RowLayout {
                    spacing: control.theme.unit * 2
                    Avatar {
                        visible: control.showAvatars
                        entry: modelData
                        Layout.preferredWidth: 26
                        Layout.preferredHeight: 26
                    }
                    Text {
                        Layout.fillWidth: true
                        text: String(modelData[control.labelRole])
                        textFormat: Text.PlainText
                        color: control.theme.text
                        elide: Text.ElideRight
                    }
                }
                onClicked: control.useEntry(modelData)
            }
        }
    }
}
