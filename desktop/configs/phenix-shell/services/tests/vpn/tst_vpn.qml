import QtQuick
import QtTest
import qs.services
import "../ui" as UI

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
            UI.VpnSection {}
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
            NordVPN.currentOperationRunning = false;
            NordVPN.currentOperationLastError = "";
        }

        function test_selected_destination_can_wait_offline_and_toggle_cancels() {
            VpnService.connect("dedicated");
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
            VpnService.connect("dedicated");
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
            const label = findChild(panel, "vpn-status-label");
            const power = findChild(panel, "vpn-power");
            const login = findChild(panel, "vpn-sign-in");
            verify(label && power && login);
            compare(power.text, "Turn on");
            tryVerify(() => power.width > 0 && power.height > 0);
            mouseClick(power, power.width / 2, power.height / 2);
            compare(power.text, "Turn off");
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
            compare(power.text, "Turn on");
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
