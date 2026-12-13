import qs.services

StatusIcon {
    id: root
    statusGlyph: ["unavailable", "blocked", "disabled"].includes(BluetoothService.state)
        ? "bluetooth-off" : "bluetooth"
    label: qsTr("Bluetooth")
    iconName: BluetoothService.iconName
    hoverStatus: {
        switch (BluetoothService.state) {
        case "unavailable": return qsTr("No Bluetooth adapter");
        case "blocked": return qsTr("Bluetooth blocked");
        case "disabled": return qsTr("Bluetooth disabled");
        case "connected": {
            const devices = BluetoothService.connectedDevices;
            const names = devices.slice(0, 2).map(device => BluetoothService.displayName(device));
            if (devices.length > names.length)
                names.push(qsTr("+%n more", "", devices.length - names.length));
            return names.length ? qsTr("Connected: %1").arg(names.join(", ")) : qsTr("Connected");
        }
        default: return BluetoothService.scanning ? qsTr("Scanning for devices…") : qsTr("On · No devices connected");
        }
    }
    tabName: "bluetooth"
}
