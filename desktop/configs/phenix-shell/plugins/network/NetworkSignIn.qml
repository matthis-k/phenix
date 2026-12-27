import QtQuick
import Quickshell.Io

// Offers the login page of a network that asks for one, as hotel and train
// Wi-Fi does. NetworkManager finds out by requesting a small known page. Such a
// network answers with a redirect to its login page, so opening the same address
// in the browser leads there.
Item {
    id: root

    required property string connectivity
    required property string networkName

    // One notification for each stay on such a network, also if it is dismissed.
    property bool offered: false
    property string notificationId: ""
    property string address: fallbackAddress
    readonly property string fallbackAddress: "http://nmcheck.gnome.org/check_network_status.txt"

    onConnectivityChanged: update()
    onNetworkNameChanged: {
        withdraw();
        update();
    }
    Component.onCompleted: update()

    function update() {
        if (connectivity === "portal") {
            if (offered)
                return;
            offered = true;
            addressProbe.exec({ command: ["busctl", "get-property", "org.freedesktop.NetworkManager",
                "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "ConnectivityCheckUri"] });
        } else if (connectivity !== "limited") {
            // Networks can block everything for a moment during the login.
            withdraw();
        }
    }

    function withdraw() {
        offered = false;
        recheck.stop();
        if (notificationId) {
            closing.exec({ command: ["busctl", "--user", "call", "org.freedesktop.Notifications",
                "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "CloseNotification",
                "u", notificationId] });
            notificationId = "";
        }
    }

    function offer() {
        if (!offered)
            return;
        notice.exec({ command: ["notify-send", "--app-name", qsTr("Network"),
            "--icon", "network-wireless-symbolic", "--print-id", "--expire-time", "0",
            "--action", "default=" + qsTr("Open login page"),
            networkName ? qsTr("Sign in to %1").arg(networkName) : qsTr("Sign in to the network"),
            qsTr("This network needs a login before you can use the internet.")] });
    }

    function readNotice(line) {
        if (line.trim() === "default") {
            opening.exec({ command: ["xdg-open", address] });
            recheck.interval = 5000;
            recheck.restart();
        } else if (/^\d+$/.test(line.trim())) {
            notificationId = line.trim();
            // The network may have been left while the notification appeared.
            if (!offered)
                withdraw();
        }
    }

    Process {
        id: addressProbe
        stdout: StdioCollector { id: addressOutput; waitForEnd: true }
        onExited: {
            // Browsers do not get redirected from an encrypted address.
            const match = /"(http:\/\/[^"]+)"/.exec(addressOutput.text);
            root.address = match ? match[1] : root.fallbackAddress;
            root.offer();
        }
    }

    Process {
        id: notice
        stdout: SplitParser { onRead: line => root.readNotice(line) }
        onExited: root.notificationId = ""
    }

    Process { id: opening }
    Process { id: closing }
    Process { id: check }

    // Nothing announces a finished login, so ask NetworkManager, less and less often.
    Timer {
        id: recheck
        onTriggered: {
            check.exec({ command: ["nmcli", "networking", "connectivity", "check"] });
            if (interval < 320000) {
                interval *= 2;
                start();
            }
        }
    }
}
