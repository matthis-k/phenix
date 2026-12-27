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
    // The name of a connection, such as a VPN, that is on but needs internet first.
    property string waiting: ""

    property string address: ""
    readonly property string fallbackAddress: "http://nmcheck.gnome.org/check_network_status.txt"

    // Networks can block everything for a moment during the login, so the offer
    // stays until there is internet or no network.
    property bool needed: false
    readonly property string title: !needed || !address ? ""
        : networkName ? qsTr("Sign in to %1").arg(networkName) : qsTr("Sign in to the network")
    // The offer made last. A dismissed one does not come back on the same network.
    property string offeredTitle: ""
    property string notificationId: ""

    onConnectivityChanged: update()
    onTitleChanged: sync()
    Component.onCompleted: update()

    function update() {
        if (connectivity === "portal" && !needed) {
            needed = true;
            addressProbe.exec({ command: ["busctl", "get-property", "org.freedesktop.NetworkManager",
                "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "ConnectivityCheckUri"] });
        } else if (connectivity !== "portal" && connectivity !== "limited") {
            needed = false;
            recheck.stop();
        }
    }

    // Goes one step towards showing `title`. Each finished step calls it again.
    function sync() {
        if (title === offeredTitle)
            return;
        if (notificationId) {
            const id = notificationId;
            notificationId = "";
            closing.exec({ command: ["busctl", "--user", "call", "org.freedesktop.Notifications",
                "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "CloseNotification", "u", id] });
        } else if (!notice.running) {
            offeredTitle = title;
            if (title)
                notice.exec({ command: ["notify-send", "--app-name", qsTr("Network"),
                    "--icon", "network-wireless-symbolic", "--print-id", "--expire-time", "0",
                    "--action", "default=" + qsTr("Open login page"), title,
                    waiting ? qsTr("This network needs a login. %1 waits until then, so your traffic is not protected.").arg(waiting)
                        : qsTr("This network needs a login before you can use the internet.")] });
        }
    }

    function readNotice(line) {
        if (line.trim() === "default") {
            opening.exec({ command: ["xdg-open", address] });
            recheck.interval = 5000;
            recheck.restart();
        } else if (/^\d+$/.test(line.trim())) {
            notificationId = line.trim();
            sync();
        }
    }

    Process {
        id: addressProbe
        stdout: StdioCollector { id: addressOutput; waitForEnd: true }
        onExited: {
            // Browsers do not get redirected from an encrypted address.
            const match = /"(http:\/\/[^"]+)"/.exec(addressOutput.text);
            root.address = match ? match[1] : root.fallbackAddress;
        }
    }

    Process {
        id: notice
        stdout: SplitParser { onRead: line => root.readNotice(line) }
        onExited: {
            root.notificationId = "";
            root.sync();
        }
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
