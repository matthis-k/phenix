import QtQuick
import qs.services
Item {
    id: process
    property var stdout
    property bool running: false
    signal exited(int exitCode)
    function exec(options) {
        running = true;
        const cmd = Fixture.reply(options.command);
        Qt.callLater(() => {
            if (process.stdout) {
                process.stdout.text = cmd.text || "";
                process.stdout.streamFinished();
            }
            process.running = false;
            process.exited(cmd.code);
        });
    }
}
