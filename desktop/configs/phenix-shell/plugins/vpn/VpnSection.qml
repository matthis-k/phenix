import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import qs.services
import qs.components
import "../../services/domains" as Model

SemanticColumn {
    id: root
    required property VpnDomain vpnState
    required property Model.TrafficState traffic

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

    function closeLocalView() {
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
        if (!pickerOpen || searchOpen || root.vpnState.busy)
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
        return root.vpnState.destinations.filter(d => (d.label + " " + d.subtext).toLowerCase().includes(query)
            || String(d.value || "").replace(/_/g, " ").toLowerCase().includes(query));
    }
    readonly property bool failedConnect: vpnState.failedConnect
    readonly property var activeDestination: vpnState.activeDestination
    readonly property var retryTarget: failedConnect && lastRequested
        && root.vpnState.locationKey(lastRequested.id === "fastest" ? "fastest" : targetLabel(lastRequested))
            === root.vpnState.locationKey(root.vpnState.currentOperationTarget) ? lastRequested : null
    readonly property string effectiveId: root.vpnState.connecting ? lastRequested?.id || ""
        : root.vpnState.connected ? activeDestination?.id || "" : ""
    readonly property string actionText: pendingSwitch ? qsTr("Switch") : retryTarget ? qsTr("Retry")
        : root.vpnState.requested ? qsTr("Disconnect") : qsTr("Connect")
    readonly property string operationLocation: vpnState.operationLocation
    readonly property var groups: vpnState.groups.slice()
        .sort((a, b) => Number(isDedicated(b)) - Number(isDedicated(a)) || a.label.localeCompare(b.label))


    function isDedicated(destination) {
        return destination.kind === "group" && root.vpnState.locationKey(destination.value) === "dedicated ip";
    }

    function targetLabel(destination) {
        return destination.city ? destination.label + ", " + destination.countryLabel : destination.label;
    }

    function choose(destination, confirmed = false) {
        if (!destination || !root.vpnState.available || (root.vpnState.busy && !root.vpnState.managed)) return;
        if (root.vpnState.onDedicatedIp && !isDedicated(destination) && !confirmed) {
            pendingSwitch = destination;
            return;
        }
        const sameCity = destination.kind === "city" && destination.id === activeDestination?.id
            && root.vpnState.locationKey(destination.city) === root.vpnState.locationKey(root.vpnState.city);
        if (root.vpnState.connected && (root.vpnState.onDedicatedIp ? isDedicated(destination) : sameCity))
            return;

        if (root.vpnState.connect(destination.id, destination.city)) {
            lastRequested = destination;
            pendingSwitch = null;
            closeSearch();
        }
    }

    SemanticRow {
        Layout.fillWidth: true

        Icon {
            implicitSize: 20
            iconName: root.vpnState.glyph
            color: root.vpnState.accent
        }

        SemanticColumn {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            group: SemanticColumn.TextPair

            Text {
                Layout.fillWidth: true
                objectName: "vpnStatus"
                text: root.vpnState.managed ? root.vpnState.statusText
                    : root.vpnState.connecting ? qsTr("Connecting…")
                    : root.vpnState.busy ? qsTr("Working…")
                    : root.vpnState.connected ? qsTr("Connected") : qsTr("Not connected")
                color: root.vpnState.accent
                font.pixelSize: 13
                font.bold: true
                elide: Text.ElideRight
            }

            MarqueeLabel {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                motionEnabled: Config.behaviour.animation.enabled
                objectName: "vpnLocation"
                text: root.vpnState.connected ? [root.vpnState.onDedicatedIp ? qsTr("Dedicated IP") : "", root.vpnState.city,
                        root.vpnState.country].filter(Boolean).join(", ")
                    : root.vpnState.connecting || root.retryTarget ? root.operationLocation
                    : root.vpnState.managed && root.vpnState.statusDetail ? root.vpnState.statusDetail
                    : qsTr("Fastest server")
                color: Config.styling.text1
                font.pixelSize: 12
            }
        }

        SmallButton {
            objectName: "vpnPrimaryAction"
            visible: !root.vpnState.busy || root.vpnState.managed
            text: root.actionText
            treatment: root.pendingSwitch || root.retryTarget || !root.vpnState.requested
                ? ActionButton.Tonal : ActionButton.Outlined
            enabled: root.vpnState.available
            onClicked: {
                if (root.pendingSwitch)
                    root.choose(root.pendingSwitch, true);
                else if (root.retryTarget)
                    root.choose(root.retryTarget, true);
                else if (root.vpnState.managed || root.vpnState.requested)
                    root.vpnState.toggle();
                else
                    root.choose(root.vpnState.destinations[0]);
            }
        }

        SmallButton {
            visible: root.vpnState.needsSignIn
            treatment: ActionButton.Tonal
            text: qsTr("Sign in")
            onClicked: root.vpnState.signIn()
        }

        SmallButton {
            objectName: "vpnCancelSwitch"
            treatment: ActionButton.Outlined
            visible: !!root.pendingSwitch
            text: qsTr("Cancel")
            onClicked: root.pendingSwitch = null
        }

        DashboardIconButton {
            objectName: "vpnOpenSearch"
            visible: !root.searchOpen && (!root.vpnState.busy || root.vpnState.managed) && !root.pendingSwitch
            implicitWidth: 32
            implicitHeight: 30
            iconName: "system-search-symbolic"
            accessibleName: qsTr("Search countries or groups")
            accessibleDescription: qsTr("Type a country or press Ctrl+F")
            toolTipText: qsTr("Search countries or groups (Ctrl+F)")
            onClicked: root.openSearch("")
        }

        BusyIndicator {
            running: root.vpnState.busy
            visible: running
            Layout.preferredWidth: 26
            Layout.preferredHeight: 26
            Accessible.name: qsTr("VPN operation in progress")
        }
    }

    SemanticLabel {
        Layout.fillWidth: true
        visible: !!root.pendingSwitch
        objectName: "vpnProposedDestination"
        text: root.pendingSwitch ? qsTr("Switch to %1?").arg(root.targetLabel(root.pendingSwitch)) : ""
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }

    Text {
        Layout.fillWidth: true
        objectName: "vpnError"
        visible: !root.vpnState.busy && root.vpnState.currentOperationLastError !== ""
        text: root.vpnState.connected && root.retryTarget
            ? qsTr("%1: %2").arg(root.targetLabel(root.retryTarget)).arg(root.vpnState.currentOperationLastError)
            : root.vpnState.currentOperationLastError
        textFormat: Text.PlainText
        color: Config.styling.critical
        wrapMode: Text.Wrap
        font.pixelSize: 12
    }

    SemanticColumn {
        Layout.fillWidth: true
        visible: root.pickerOpen
        enabled: (!root.vpnState.busy || root.vpnState.managed) && !root.pendingSwitch

        SemanticRow {
            visible: root.searchOpen
            Layout.fillWidth: true
            group: SemanticRow.Compact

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
                    color: Config.controlTones.control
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

        SemanticLabel {
            Layout.fillWidth: true
            visible: !root.searchOpen && !root.focusedCountry && !root.showGroups
            role: SemanticLabel.Caption
            text: qsTr("Type a country or press Ctrl+F to search.")
            wrapMode: Text.Wrap
        }

        ControlGroup {
            visible: !root.searching && !root.focusedCountry
            Layout.fillWidth: true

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

            SemanticLabel {
                role: SemanticLabel.Heading
                Layout.fillWidth: true
                text: root.focusedCountry?.label || ""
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
            id: cityLookup
            active: cityPicker.active
            visible: false
            sourceComponent: root.vpnState.cityLookupComponent

            Binding {
                target: cityLookup.item
                property: "country"
                value: root.focusedCountry?.value ?? ""
                when: !!cityLookup.item
            }
        }

        Loader {
            id: cityPicker
            Layout.fillWidth: true
            active: root.pickerOpen && !!root.focusedCountry
            visible: active && !root.searching
            sourceComponent: Component {
                VpnCityList {
                    country: root.focusedCountry
                    directory: cityLookup.item
                    selectedId: root.vpnState.connecting ? root.lastRequested?.rowId || ""
                        : root.vpnState.connected && root.activeDestination?.id === country?.id
                            ? "city-" + root.vpnState.locationKey(root.vpnState.city) : ""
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
            destinations: root.vpnState.destinations
            selectedId: root.effectiveId
            focusedCountry: root.focusedCountry
            cityDestinations: cityPicker.item?.destinations || []
            currentCity: root.vpnState.connecting ? root.lastRequested?.city || ""
                : root.activeDestination?.id === root.focusedCountry?.id && root.vpnState.connected ? root.vpnState.city : ""
            cityConnected: root.vpnState.connected && !root.vpnState.connecting
            connectedCountry: root.vpnState.connected ? root.vpnState.country : ""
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
            selectedId: root.vpnState.onDedicatedIp
                ? root.groups.find(d => root.isDedicated(d))?.id || "" : root.effectiveId
            tabSwipeTarget: root.tabSwipeTarget
            onDestinationSelected: destination => root.choose(destination)
            onBrowseCountry: destination => root.browse(destination)
        }
    }

    SemanticLabel {
        role: SemanticLabel.Caption
        Layout.fillWidth: true
        visible: root.detailed && root.vpnState.connected && text !== ""
        text: [root.vpnState.server, root.vpnState.technology, root.vpnState.protocol].filter(Boolean).join(" · ")
        elide: Text.ElideRight
    }

    SmallButton {
        visible: root.vpnState.needsSignIn
        objectName: "vpn-sign-in"
        treatment: ActionButton.Tonal
        text: qsTr("Sign in")
        onClicked: root.vpnState.signIn()
    }

    NetworkMetricsRow {
        Layout.fillWidth: true
        visible: root.detailed && root.vpnState.connected
        ratesAvailable: root.traffic?.vpnRatesAvailable ?? false
        downloadText: root.traffic?.formatRate(root.traffic.vpnRxBytesPerSecond) ?? ""
        uploadText: root.traffic?.formatRate(root.traffic.vpnTxBytesPerSecond) ?? ""
        accentColor: Config.colors.mauve
    }
}
