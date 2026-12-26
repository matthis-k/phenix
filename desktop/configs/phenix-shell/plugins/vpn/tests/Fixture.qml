pragma Singleton
import QtQml
QtObject {
    property var calls: []
    property bool installed: true
    property bool enabled: false
    property string target: "default"
    property int failure: 0
    property string phase: "waiting"
    property string issue: ""

    function reply(command) {
        calls = calls.concat([command]);
        if (command[0] === "sh") {
            if (!installed) return { code: 125 };
            const input = command.slice(4);
            if (input[0] !== "intent" && failure) return { code: failure };
            if (input[0] === "connect") {
                enabled = true;
                if (input.length > 1) target = input[1];
            } else if (input[0] === "disconnect") {
                enabled = false;
            }
            return { code: 0, text: JSON.stringify({ enabled: enabled, target: target, phase: enabled ? phase : "off", issue: issue, retrySeconds: 11 }) };
        }
        const responses = {
            status: "Status: Disconnected\n", countries: "Germany, Sweden\n", groups: "Dedicated IP, P2P\n"
        };
        return { code: 0, text: responses[command[1]] || "" };
    }
}
