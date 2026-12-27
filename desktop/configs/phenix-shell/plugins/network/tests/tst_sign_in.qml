import QtQuick
import QtTest
import Quickshell.Io
import "../qs/plugins/network"

TestCase {
    id: test
    name: "NetworkSignIn"

    Component {
        id: component
        NetworkSignIn { connectivity: "none"; networkName: "Hotel" }
    }

    property var signIn

    function init() {
        Commands.calls = [];
        Commands.property = 's "http://check.example/page"';
        signIn = createTemporaryObject(component, test);
    }

    function calls(name) { return Commands.calls.filter(command => command[0] === name); }

    // What notify-send prints and when it ends, played by hand.
    function notice() { return Commands.notice; }
    function closed() { return calls("busctl").filter(command => command.includes("CloseNotification")).map(command => command[command.length - 1]); }

    function test_offers_the_page_once_and_opens_it() {
        signIn.connectivity = "portal";
        tryVerify(() => calls("notify-send").length === 1);
        verify(calls("notify-send")[0].includes("Sign in to Hotel"));
        signIn.connectivity = "limited";
        signIn.connectivity = "portal";
        notice().stdout.read("7");
        notice().stdout.read("default");
        compare(calls("xdg-open"), [["xdg-open", "http://check.example/page"]]);
        notice().finish();
        wait(50);
        compare(calls("notify-send").length, 1);
    }

    function test_says_that_the_vpn_waits() {
        signIn.waiting = "VPN";
        signIn.connectivity = "portal";
        tryVerify(() => calls("notify-send").length === 1);
        const text = calls("notify-send")[0];
        verify(text[text.length - 1].includes("VPN waits until then"));
    }

    function test_disappears_after_the_login() {
        signIn.connectivity = "portal";
        tryVerify(() => calls("notify-send").length === 1);
        notice().stdout.read("7");
        signIn.connectivity = "full";
        compare(closed(), ["7"]);
        notice().finish();
        signIn.connectivity = "portal";
        tryVerify(() => calls("notify-send").length === 2);
    }

    function test_network_name_that_comes_late_replaces_the_notification() {
        signIn.networkName = "";
        signIn.connectivity = "portal";
        tryVerify(() => calls("notify-send").length === 1);
        signIn.networkName = "Hotel";
        compare(closed(), []);
        notice().stdout.read("7");
        compare(closed(), ["7"]);
        compare(calls("notify-send").length, 1);
        notice().finish();
        verify(calls("notify-send")[1].includes("Sign in to Hotel"));
    }

    function test_leaving_at_once_shows_nothing() {
        signIn.connectivity = "portal";
        signIn.connectivity = "none";
        wait(50);
        compare(calls("notify-send").length, 0);
    }

    function test_encrypted_check_address_is_not_opened() {
        Commands.property = 's "https://check.example/page"';
        signIn.connectivity = "portal";
        tryVerify(() => calls("notify-send").length === 1);
        notice().stdout.read("default");
        verify(calls("xdg-open")[0][1].startsWith("http://"));
    }
}
