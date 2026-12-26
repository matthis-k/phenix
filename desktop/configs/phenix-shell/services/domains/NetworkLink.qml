import QtQuick

// A connection that a plugin adds to networking, such as a VPN. Plugins put it
// in the slot "network.links". The bar shows its state on the network icon, the
// dashboard has a tile, a row on the network page and `detailView` behind it.
ToggleDomain {
    property bool available: false
    property bool connected: false
    property bool connecting: false
    // One line for tooltips, and a small picture for it.
    property string summary: status
    property url emblem
    // The row on the network page.
    property string networkSubtitle: ""
    property string networkStatus: ""
    // Its root needs `property var page`. That becomes the network page, with
    // `traffic`, `detailed` and `tabSwipeTarget`. It may have closeLocalView(),
    // which returns whether it closed something.
    property Component detailView: null
    readonly property bool shown: available || connecting || connected

    page: "wifi"
}
