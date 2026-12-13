import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import qs.services
import qs.components

ColumnLayout {
    id: root

    property var tabSwipeTarget: null
    property bool pickerOpen: false
    property bool searchOpen: false
    property bool showGroups: false
    property var focusedCountry: null
    property var pendingSwitch: null
    property var lastRequested: null
    readonly property bool searching: locationSearch.trim().length > 0
    onPickerOpenChanged: {
        if (pickerOpen)
            forceActiveFocus();
        else {
            searchOpen = false;
            locationSearch = "";
            focusedCountry = null;
            pendingSwitch = null;
            showGroups = false;
        }
    }

    function dismissPickerLayer() {
        if (pendingSwitch) {
            pendingSwitch = null;
            return true;
        }
        if (closeSearch()) return true;
        if (focusedCountry) {
            focusedCountry = null;
            forceActiveFocus();
            return true;
        }
        return false;
    }

    function browse(destination) {
        closeSearch();
        showGroups = false;
        focusedCountry = destination;
        forceActiveFocus();
    }

    function openSearch(initialText) {
        locationSearch = initialText;
        searchOpen = true;
        search.forceActiveFocus();
        search.cursorPosition = search.length;
    }

    function closeSearch() {
        if (!searchOpen)
            return false;
        searchOpen = false;
        locationSearch = "";
        if (pickerOpen)
            forceActiveFocus();
        return true;
    }

    Keys.onPressed: event => {
        if (!pickerOpen || searchOpen || VpnService.busy)
            return;
        const chord = Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier;
        if (event.key === Qt.Key_F && event.modifiers === Qt.ControlModifier) {
            openSearch("");
        } else if (event.text.trim() && (event.modifiers & chord) === 0) {
            openSearch(event.text);
        } else {
            return;
        }
        event.accepted = true;
    }

    property bool detailed: false
    property string locationSearch: ""
    readonly property var matches: {
        const query = locationSearch.trim().toLowerCase();
        if (!query)
            return [];
        return VpnService.destinations.filter(d => (d.label + " " + d.subtext).toLowerCase().includes(query)
            || String(d.value || "").replace(/_/g, " ").toLowerCase().includes(query));
    }
    readonly property bool failedConnect: !VpnService.busy && VpnService.currentOperationKind === "connect"
        && VpnService.currentOperationLastError !== ""
    readonly property var activeDestination: VpnService.destinations.find(d =>
        d.kind === "country" && locationKey(d.name) === locationKey(VpnService.country))
    readonly property var retryTarget: failedConnect && lastRequested
        && locationKey(lastRequested.id === "fastest" ? "fastest" : targetLabel(lastRequested))
            === locationKey(VpnService.currentOperationTarget) ? lastRequested : null
    readonly property string effectiveId: VpnService.connecting ? lastRequested?.id || ""
        : VpnService.connected ? activeDestination?.id || "" : ""
    readonly property string actionText: pendingSwitch ? qsTr("Switch") : retryTarget ? qsTr("Retry")
        : VpnService.requested ? qsTr("Disconnect") : qsTr("Connect")
    readonly property string currentLocation: VpnService.currentOperationTarget === "fastest"
        ? qsTr("Fastest server") : VpnService.currentOperationTarget.replace(/_/g, " ")
    readonly property var groups: VpnService.destinations.filter(d => d.kind === "group")
        .sort((a, b) => Number(isDedicated(b)) - Number(isDedicated(a)) || a.label.localeCompare(b.label))

    spacing: Config.spacing.xs

    function locationKey(value) {
        return String(value || "").replace(/_/g, " ").trim().toLowerCase();
    }

    function isDedicated(destination) {
        return destination.kind === "group" && locationKey(destination.value) === "dedicated ip";
    }

    function targetLabel(destination) {
        return destination.city ? destination.label + ", " + destination.countryLabel : destination.label;
    }

    function choose(destination, confirmed = false) {
        if (!destination || !VpnService.available || (VpnService.busy && !VpnService.managed)) return;
        if (VpnService.onDedicatedIp && !isDedicated(destination) && !confirmed) {
            pendingSwitch = destination;
            return;
        }
        const sameCity = destination.kind === "city" && destination.id === activeDestination?.id
            && locationKey(destination.city) === locationKey(VpnService.city);
        if (VpnService.connected && (VpnService.onDedicatedIp ? isDedicated(destination) : sameCity))
            return;

        if (VpnService.connect(destination.id, destination.city)) {
            lastRequested = destination;
            pendingSwitch = null;
            closeSearch();
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8

        Icon {
            implicitSize: 20
            iconName: VpnService.iconName
            color: VpnService.iconColor
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            spacing: 2

            Text {
                Layout.fillWidth: true
                objectName: "vpnStatus"
                text: VpnService.managed ? VpnService.statusText
                    : VpnService.connecting ? qsTr("Connecting…")
                    : VpnService.busy ? qsTr("Working…")
                    : VpnService.connected ? qsTr("Connected") : qsTr("Not connected")
                color: VpnService.iconColor
                font.pixelSize: 13
                font.bold: true
                elide: Text.ElideRight
            }

            MarqueeLabel {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                motionEnabled: Config.behaviour.animation.enabled
                objectName: "vpnLocation"
                text: VpnService.connecting ? root.currentLocation
                    : root.pendingSwitch ? qsTr("Dedicated IP → %1").arg(root.targetLabel(root.pendingSwitch))
                    : root.retryTarget ? root.currentLocation
                    : VpnService.managed && VpnService.statusDetail ? VpnService.statusDetail
                    : VpnService.connected ? [VpnService.onDedicatedIp ? qsTr("Dedicated IP") : "", VpnService.city,
                        VpnService.country].filter(Boolean).join(", ")
                    : qsTr("Fastest server")
                color: Config.styling.text1
                font.pixelSize: 12
            }
        }

        SmallButton {
            objectName: "vpnPrimaryAction"
            visible: !VpnService.busy || VpnService.managed
            text: root.actionText
            backgroundColor: Config.styling.bg3
            enabled: VpnService.available
            onClicked: {
                if (root.pendingSwitch)
                    root.choose(root.pendingSwitch, true);
                else if (root.retryTarget)
                    root.choose(root.retryTarget);
                else if (VpnService.managed || VpnService.requested)
                    VpnService.toggle();
                else
                    root.choose(VpnService.destinations[0]);
            }
        }

        SmallButton {
            visible: VpnService.needsSignIn
            text: qsTr("Sign in")
            onClicked: VpnService.signIn()
        }

        SmallButton {
            objectName: "vpnCancelSwitch"
            visible: !!root.pendingSwitch
            text: qsTr("Cancel")
            onClicked: root.pendingSwitch = null
        }

        DashboardIconButton {
            objectName: "vpnOpenSearch"
            visible: !root.searchOpen && (!VpnService.busy || VpnService.managed) && !root.pendingSwitch
            implicitWidth: 32
            implicitHeight: 30
            iconName: "system-search-symbolic"
            accessibleName: qsTr("Search countries or groups")
            toolTipText: accessibleName
            onClicked: root.openSearch("")
        }

        BusyIndicator {
            running: VpnService.busy
            visible: running
            Layout.preferredWidth: 26
            Layout.preferredHeight: 26
            Accessible.name: qsTr("VPN operation in progress")
        }
    }

    Text {
        Layout.fillWidth: true
        objectName: "vpnError"
        visible: !VpnService.busy && VpnService.currentOperationLastError !== ""
        text: VpnService.currentOperationLastError
        color: Config.styling.critical
        wrapMode: Text.Wrap
        font.pixelSize: 12
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.pickerOpen
        enabled: (!VpnService.busy || VpnService.managed) && !root.pendingSwitch
        spacing: Config.spacing.xs

        RowLayout {
            visible: root.searchOpen
            Layout.fillWidth: true
            spacing: 4

            TextField {
                id: search
                objectName: "vpnSearch"
                Layout.fillWidth: true
                Layout.preferredHeight: 30
                text: root.locationSearch
                placeholderText: qsTr("Search countries or groups")
                color: Config.styling.text0
                placeholderTextColor: Config.styling.text2
                selectedTextColor: Config.styling.selectionText
                selectionColor: Config.styling.selectionBackgroundActive
                Accessible.name: placeholderText
                onTextEdited: root.locationSearch = text
                onAccepted: if (root.matches.length > 0) root.choose(root.matches[0])

                background: Rectangle {
                    color: Config.styling.bg3
                    border.color: search.activeFocus ? Config.styling.primaryAccent : Config.styling.bg5
                    border.width: 1
                }
            }

            DashboardIconButton {
                objectName: "vpnCloseSearch"
                implicitWidth: 32
                implicitHeight: 30
                iconName: "window-close-symbolic"
                accessibleName: qsTr("Close search")
                toolTipText: accessibleName
                onClicked: root.closeSearch()
            }
        }

        RowLayout {
            visible: !root.searching && !root.focusedCountry
            Layout.fillWidth: true
            spacing: Config.spacing.xxs

            SmallButton {
                Layout.fillWidth: true
                text: qsTr("Locations")
                active: !root.showGroups
                onClicked: root.showGroups = false
            }

            SmallButton {
                objectName: "vpnGroups"
                Layout.fillWidth: true
                text: qsTr("Groups")
                active: root.showGroups
                onClicked: root.showGroups = true
            }
        }

        RowLayout {
            visible: !root.searching && !!root.focusedCountry
            Layout.fillWidth: true

            SmallButton {
                objectName: "vpnBackToMap"
                text: qsTr("‹ Map")
                accessibleName: qsTr("Back to country map")
                onClicked: {
                    root.focusedCountry = null;
                    root.forceActiveFocus();
                }
            }

            Text {
                Layout.fillWidth: true
                text: root.focusedCountry?.label || ""
                color: Config.styling.text0
                font.pixelSize: 13
                font.bold: true
                elide: Text.ElideRight
            }
        }

        Loader {
            Layout.fillWidth: true
            active: root.pickerOpen
            visible: !root.searching && !root.showGroups
            sourceComponent: countryMap
        }

        Loader {
            id: cityPicker
            Layout.fillWidth: true
            active: root.pickerOpen && !!root.focusedCountry
            visible: active && !root.searching
            sourceComponent: Component {
                VpnCityList {
                    country: root.focusedCountry
                    selectedId: VpnService.connecting ? root.lastRequested?.rowId || ""
                        : VpnService.connected && root.activeDestination?.id === country?.id
                            ? "city-" + root.locationKey(VpnService.city) : ""
                    tabSwipeTarget: root.tabSwipeTarget
                    onLocationSelected: destination => root.choose(destination)
                }
            }
        }

        Loader {
            Layout.fillWidth: true
            active: root.pickerOpen && (root.searching || root.showGroups)
            visible: active
            sourceComponent: destinationList
        }
    }

    Component {
        id: countryMap
        VpnCountryMap {
            destinations: VpnService.destinations
            selectedId: root.effectiveId
            focusedCountry: root.focusedCountry
            cityDestinations: cityPicker.item?.destinations || []
            currentCity: VpnService.connecting ? root.lastRequested?.city || ""
                : root.activeDestination?.id === root.focusedCountry?.id && VpnService.connected ? VpnService.city : ""
            cityConnected: VpnService.connected && !VpnService.connecting
            connectedCountry: VpnService.connected ? VpnService.country : ""
            onCountrySelected: destination => root.choose(destination)
            onCitySelected: destination => root.choose(destination)
            onBrowseCountry: destination => root.browse(destination)
        }
    }

    Component {
        id: destinationList
        VpnDestinationList {
            matches: root.searching ? root.matches : root.groups
            emptyText: root.searching ? qsTr("No matching destinations") : qsTr("No server groups reported")
            selectedId: VpnService.onDedicatedIp
                ? root.groups.find(d => root.isDedicated(d))?.id || "" : root.effectiveId
            tabSwipeTarget: root.tabSwipeTarget
            onDestinationSelected: destination => root.choose(destination)
            onBrowseCountry: destination => root.browse(destination)
        }
    }

    Text {
        Layout.fillWidth: true
        visible: root.detailed && VpnService.connected && text !== ""
        text: [VpnService.server, VpnService.technology, VpnService.protocol].filter(Boolean).join(" · ")
        color: Config.styling.text1
        font.pixelSize: 11
        elide: Text.ElideRight
    }

    SmallButton {
        visible: VpnService.needsSignIn
        objectName: "vpn-sign-in"
        text: qsTr("Sign in")
        onClicked: VpnService.signIn()
    }

    NetworkMetricsRow {
        Layout.fillWidth: true
        visible: root.detailed && VpnService.connected
        downloadRate: Stats.vpnRxBytesPerSecond
        uploadRate: Stats.vpnTxBytesPerSecond
        accentColor: Config.colors.mauve
    }
}
