import QtQuick
import QtTest
import ".." as ShellStyle

Item {
    width: 420
    height: 100

    ShellStyle.PasswordField {
        id: field
        width: 280
        text: "fixture password"
        theme: ({
            unit: 4, controlHeight: 28, radius: 12, text: "#fff",
            subtext1: "#aaa", crust: "#111", blue: "#68a", base: "#222",
            surface0: "#333", surface1: "#555"
        })
    }

    Item {
        id: elsewhere
        focus: true
    }

    TestCase {
        name: "PasswordField"
        when: windowShown

        function test_peek_is_momentary_and_keeps_password_echo_mode() {
            field.forceActiveFocus();
            tryCompare(field, "activeFocus", true);
            const peek = findChild(field, "passwordPeek");
            verify(peek !== null);
            compare(field.echoMode, TextInput.Password);
            compare(field.revealing, false);

            mousePress(peek, peek.width / 2, peek.height / 2);
            tryCompare(field, "revealing", true);
            compare(field.echoMode, TextInput.Password);
            mouseRelease(peek, peek.width / 2, peek.height / 2);
            tryCompare(field, "revealing", false);

            mousePress(peek, peek.width / 2, peek.height / 2);
            tryCompare(field, "revealing", true);
            elsewhere.forceActiveFocus();
            tryCompare(field, "revealing", false);
            mouseRelease(peek, peek.width / 2, peek.height / 2);
            compare(field.echoMode, TextInput.Password);
        }

        function test_empty_field_leaves_the_trailing_slot_available() {
            field.text = "";
            const peek = findChild(field, "passwordPeek");
            compare(peek.visible, false);
            compare(field.revealing, false);
            field.text = "fixture password";
        }
    }
}
