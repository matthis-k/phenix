import QtQuick
import Quickshell.Io

// City discovery uses the installed client's current protocol and server catalogue.
Item {
    id: root

    required property string country
    property string state: "loading"
    property var cities: []
    property string requestedCountry: ""
    onCountryChanged: {
        state = "loading";
        cities = [];
        Qt.callLater(load);
    }

    function load() {
        if (lookup.running || country === "") return;
        requestedCountry = country;
        state = "loading";
        cities = [];
        deadline.restart();
        lookup.exec({ command: ["nordvpn", "cities", country.replace(/ /g, "_")] });
    }

    Timer {
        id: deadline
        interval: 8000
        onTriggered: {
            root.state = "error";
            lookup.running = false;
        }
    }

    Process {
        id: lookup
        stdout: StdioCollector { id: output }
        onExited: exitCode => {
            if (root.state !== "loading") return;
            deadline.stop();
            if (root.requestedCountry !== root.country) {
                Qt.callLater(root.load);
                return;
            }
            if (exitCode !== 0) {
                root.state = "error";
                return;
            }
            // NordVPN pads columns with at least four spaces; a city name can contain one.
            root.cities = [...new Set(output.text.split(/[\r\n]+| {2,}/)
                .map(city => city.trim()).filter(city => city !== ""))];
            root.state = "ready";
        }
    }
}
