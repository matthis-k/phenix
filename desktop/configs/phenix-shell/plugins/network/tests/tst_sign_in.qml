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

    function test_offers_the_page_once_and_opens_it() {
        signIn.connectivity = "portal";
        tryVerify(() => calls("notify-send").length === 1);
        verify(calls("notify-send")[0].includes("Sign in to Hotel"));
        signIn.connectivity = "limited";
        signIn.connectivity = "portal";
        signIn.readNotice("7");
        signIn.readNotice("default");
        compare(calls("xdg-open"), [["xdg-open", "http://check.example/page"]]);
        wait(50);
        compare(calls("notify-send").length, 1);
    }

    function test_disappears_after_the_login() {
        signIn.connectivity = "portal";
        tryVerify(() => calls("notify-send").length === 1);
        signIn.readNotice("7");
        signIn.connectivity = "full";
        const closing = calls("busctl").filter(command => command.includes("CloseNotification"));
        compare(closing.length, 1);
        compare(closing[0][closing[0].length - 1], "7");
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
        signIn.readNotice("default");
        verify(calls("xdg-open")[0][1].startsWith("http://"));
    }
}
