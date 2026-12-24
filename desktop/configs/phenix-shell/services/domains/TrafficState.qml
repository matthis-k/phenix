import QtQml

QtObject {
    property bool physicalRatesAvailable: false
    property string primaryInterface: ""
    property real rxBytesPerSecond: 0
    property real txBytesPerSecond: 0
    property bool vpnRatesAvailable: false
    property real vpnRxBytesPerSecond: 0
    property real vpnTxBytesPerSecond: 0

    function formatRate(bytesPerSecond: real): string {
        const absValue = Math.abs(bytesPerSecond || 0);
        if (absValue >= 1024 * 1024)
            return `${(bytesPerSecond / (1024 * 1024)).toFixed(1)} MiB/s`;
        if (absValue >= 1024)
            return `${(bytesPerSecond / 1024).toFixed(1)} KiB/s`;
        return `${Math.round(bytesPerSecond || 0)} B/s`;
    }
}
