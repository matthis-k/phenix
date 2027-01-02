import QtQuick
import qs.components

// Takes the text that an action asks for, in place of the row's title. Enter
// runs the action and Escape leaves the row as it was.
PlainTextField {
    id: root

    required property var actions
    readonly property var question: actions?.question ?? null

    objectName: "launcherRowQuestion"
    placeholderText: question?.hint ?? ""
    implicitHeight: 28
    topPadding: 0
    bottomPadding: 0
    verticalAlignment: TextInput.AlignVCenter
    onAccepted: actions.answer(text)
    Keys.onEscapePressed: event => {
        actions.question = null;
        event.accepted = true;
    }
    Component.onCompleted: {
        text = question?.text ?? "";
        select(0, question?.selected ?? 0);
        forceActiveFocus();
    }
}
