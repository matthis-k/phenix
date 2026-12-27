import QtQuick
import QtTest
import qs.services
import "../qs/plugins/vpn"
import "../qs/services/domains" as Model

Item {
    width: 320
    height: 330
    Item {
        id: testRoot
        width: 280
        height: 300
    }
    TestCase {
        id: test
        name: "ManagedVpn"
        Component {
            id: panelComponent
            VpnSection {
                vpnState: VpnDomain {
                    backend: VpnService
                    cityLookupComponent: Component { VpnCityDirectory {} }
                }
                traffic: Model.TrafficState {}
            }
        }
        when: windowShown

        function initTestCase() {
            NordVPN.refreshIntent();
            NordVPN.refreshDestinations();
            tryCompare(NordVPN, "intentBackend", "managed");
            tryVerify(() => VpnService.destinations.some(d => d.id === "country-Germany"));
        }

        function init() {
            Fixture.installed = true;
            Fixture.failure = 0;
            Fixture.phase = "waiting";
            Fixture.issue = "";
            NordVPN.managedPhase = "off";
            NordVPN.managedIssue = "";
            NordVPN.pendingIntent = null;
            NordVPN.queuedIntent = null;
            Fixture.calls = [];
            Fixture.enabled = false;
            Fixture.target = "default";
            NordVPN.intentBackend = "managed";
            NordVPN.desiredEnabled = false;
            NordVPN.desiredTarget = "default";
            NordVPN.desiredRevision = "initial";
            NordVPN.snapshotLive = false;
            NordVPN.currentOperationRunning = false;
            NordVPN.currentOperationLastError = "";
        }

        function test_snapshot_updates_details_and_countdown_without_commands() {
            const data = {revision: "initial", enabled: true, target: "Germany", phase: "connected",
                publishedMs: Date.now(), details: "Status: Connected\nCity: Berlin\nCountry: Germany"};
            NordVPN.acceptSnapshot(JSON.stringify(data));
            verify(NordVPN.snapshotLive);
            compare(VpnService.location, "Berlin, Germany");
            verify(VpnService.connected);
            data.phase = "retrying";
            data.details = "";
            data.retrySeconds = 12;
            data.publishedMs = Date.now() - 2000;
            NordVPN.acceptSnapshot(JSON.stringify(data));
            compare(VpnService.connected, false);
            compare(NordVPN.retrySeconds, 10);
            tryCompare(NordVPN, "retrySeconds", 9, 1800);
            compare(Fixture.calls.length, 0);
        }

        function test_snapshot_that_lasts_until_the_next_change_does_not_expire() {
            NordVPN.acceptSnapshot(JSON.stringify({revision: "initial", enabled: true, target: "Germany",
                phase: "connected", untilChange: true, publishedMs: Date.now() - 3600000,
                details: "Status: Connected\nCity: Berlin\nCountry: Germany"}));
            verify(NordVPN.snapshotLive);
            verify(VpnService.connected);
        }

        function test_stale_snapshot_and_pending_command_cannot_restore_connection() {
            const data = {revision: "initial", enabled: true, target: "Germany", phase: "connected",
                publishedMs: Date.now() - 36000, details: "Status: Connected"};
            NordVPN.acceptSnapshot(JSON.stringify(data));
            compare(VpnService.state, "off");
            NordVPN.pendingIntent = ["disconnect"];
            data.publishedMs = Date.now();
            NordVPN.acceptSnapshot(JSON.stringify(data));
            compare(VpnService.requested, false);
            compare(NordVPN.managedPhase, "off");
            verify(!NordVPN.snapshotLive);
        }

        function test_selected_destination_can_wait_offline_and_toggle_cancels() {
            VpnService.connect("group-Dedicated_IP");
            tryVerify(() => VpnService.requested && VpnService.waiting);
            compare(NordVPN.desiredTarget, "Dedicated_IP");
            compare(VpnService.connected, false);
            compare(VpnService.state, "waiting");
            VpnService.toggle();
            tryVerify(() => !VpnService.requested);
            compare(Fixture.target, "Dedicated_IP");
            compare(Fixture.calls.filter(c => c[0] === "sh").map(c => c.slice(4)), [["connect", "Dedicated_IP"], ["disconnect"]]);
        }

        function test_toggling_offline_is_optimistic_and_last_request_wins() {
            VpnService.connect("country-Germany");
            compare(VpnService.requested, true);
            VpnService.toggle();
            compare(VpnService.requested, false);
            VpnService.connect("country-Sweden");
            compare(VpnService.requested, true);
            compare(VpnService.target, "Sweden");
            tryCompare(NordVPN, "desiredTarget", "Sweden");
            tryCompare(VpnService, "state", "waiting");
            verify(Fixture.enabled);
        }

        function test_visible_hangups_and_contextual_sign_in() {
            Fixture.issue = "portal";
            VpnService.connect("group-Dedicated_IP");
            tryCompare(VpnService, "statusText", "Sign in to the network");
            compare(VpnService.needsSignIn, false);
            Fixture.phase = "retrying";
            Fixture.issue = "timeout";
            NordVPN.refreshIntent();
            tryCompare(VpnService, "statusText", "Connection timed out · retry in 11 s");
            Fixture.phase = "sign-in";
            NordVPN.refreshIntent();
            tryCompare(VpnService, "needsSignIn", true);
            VpnService.signIn();
            verify(Fixture.calls.some(c => c[0] === "nordvpn-gui"));
            Fixture.phase = "connected";
            NordVPN.refreshIntent();
            tryCompare(VpnService, "state", "connected");
            compare(VpnService.needsSignIn, false);
        }

        function test_visible_section_compact_button_and_status() {
            const panel = createTemporaryObject(panelComponent, testRoot, {
                width: 235
            });
            verify(panel !== null);
            const label = findChild(panel, "vpnStatus");
            const power = findChild(panel, "vpnPrimaryAction");
            const login = findChild(panel, "vpn-sign-in");
            verify(label && power && login);
            compare(power.text, "Connect");
            tryVerify(() => power.width > 0 && power.height > 0);
            mouseClick(power, power.width / 2, power.height / 2);
            compare(power.text, "Disconnect");
            tryCompare(label, "text", "Waiting for internet");
            compare(login.visible, false);
            Fixture.phase = "retrying";
            Fixture.issue = "timeout";
            NordVPN.refreshIntent();
            tryCompare(label, "text", "Connection timed out · retry in 11 s");
            verify(label.width > 0);
            verify(label.contentWidth <= label.width + 1);
            Fixture.phase = "sign-in";
            NordVPN.refreshIntent();
            tryCompare(login, "visible", true);
            verify(login.enabled);
            tryVerify(() => power.width > 0 && power.height > 0);
            mouseClick(power, power.width / 2, power.height / 2);
            compare(power.text, "Connect");
            tryCompare(label, "text", "Disconnected");
            compare(login.visible, false);
        }

        function test_fastest_is_explicit_and_unknown_never_goes_to_default() {
            VpnService.connect("not-a-provider-destination");
            compare(Fixture.calls.length, 0);
            VpnService.connect("fastest");
            tryCompare(NordVPN, "desiredTarget", "fastest");
        }

        function test_managed_error_does_not_fall_back_to_vendor_command() {
            Fixture.failure = 1;
            VpnService.connect("country-Germany");
            tryVerify(() => NordVPN.currentOperationLastError.length > 0);
            compare(VpnService.requested, false);
            verify(!Fixture.calls.some(c => c[0] === "nordvpn" && c[1] === "connect"));
        }

        function test_legacy_fallback_if_module_is_not_installed() {
            Fixture.installed = false;
            VpnService.connect("country-Sweden");
            tryVerify(() => Fixture.calls.some(c => c[0] === "nordvpn" && c[1] === "connect" && c[2] === "Sweden"));
        }
    }
}
