import QtQuick
import qs.services

Item {
    id: process

    property var stdout
    property bool running: false
    signal exited(int exitCode)

    function exec(options) {
        running = true;
        const command = options.command || [];
        if (command[command.length - 1] === "info")
            Fixture.startProbe(process);
        else
            Fixture.startSet(process, command);
    }

    function finish(response) {
        running = false;
        if (process.stdout) {
            process.stdout.text = response.text || "";
            process.stdout.streamFinished();
        }
        process.exited(response.code || 0);
    }
}
