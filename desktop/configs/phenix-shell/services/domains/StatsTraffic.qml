import QtQml

// The link rates that the Stats service measures.
TrafficState {
    required property QtObject backend
    physicalRatesAvailable: backend.physicalRatesAvailable
    primaryInterface: backend.primaryInterface
    rxBytesPerSecond: backend.rxBytesPerSecond
    txBytesPerSecond: backend.txBytesPerSecond
    vpnRatesAvailable: backend.vpnRatesAvailable
    vpnRxBytesPerSecond: backend.vpnRxBytesPerSecond
    vpnTxBytesPerSecond: backend.vpnTxBytesPerSecond
}
