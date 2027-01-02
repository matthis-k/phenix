import QtQml
import Quickshell
import Quickshell.Io

// One run of file-actions.sh, which goes on when the launcher closes.
Process {
    id: root

    required property var args
    // Called once with what it printed and the problem, or an empty text.
    required property var onDone

    stdout: StdioCollector { id: output }
    stderr: StdioCollector { id: problem }
    onExited: code => {
        const text = problem.text.trim();
        onDone(output.text, code === 0 ? "" : text.slice(text.lastIndexOf("\n") + 1) || qsTr("That didn't work"));
        root.destroy();
    }
    Component.onCompleted: exec({ command: ["bash", Quickshell.shellPath("plugins/launcher/file-actions.sh"), ...args] })
}
