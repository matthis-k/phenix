import QtQuick
import QtTest
import ".."

Item {
    width: 400
    height: 150

    StyledSlider { id: slider; x: 8; width: 180; from: 0; to: 150; stepSize: 1; value: 65 }
    SliderValueEntry {
        id: entry
        x: 196
        width: 44
        slider: slider
        displayText: slider.value + "%"
        ink: "#cdd6f4"
        onValueEntered: value => slider.value = value
    }

    SignalSpy { id: entered; target: entry; signalName: "valueEntered" }

    TestCase {
        name: "SliderValueEntry"
        when: windowShown
        function cleanup() {
            entry.editing = false;
            slider.value = 65;
            entered.clear();
        }
        function change(text) {
            mouseClick(entry);
            verify(entry.editing);
            const editor = findChild(entry, "exactSliderValue");
            verify(editor.activeFocus);
            editor.text = text;
        }
        function test_rangeShowsRealMaximum() {
            compare(entry.rangeText, "65% / 150%");
            slider.to = 190;
            compare(entry.rangeText, "65% / 190%");
            entry.readingAvailable = false;
            compare(entry.rangeText, "65%");
            entry.readingAvailable = true;
            slider.to = 100;
            compare(entry.rangeText, "65%");
            slider.value = 100;
            compare(entry.rangeText, "100%");
            slider.to = 150;
        }
        function test_enterExactAndOvershoot() {
            change("125");
            keyClick(Qt.Key_Return);
            compare(entered.count, 1);
            compare(slider.value, 125);
            verify(!entry.editing);
        }
        function test_escapeInvalidAndBlur() {
            change("99");
            keyClick(Qt.Key_Escape);
            verify(!entry.editing);
            change("151");
            keyClick(Qt.Key_Return);
            verify(!entry.editing);
            change("80");
            slider.forceActiveFocus();
            verify(!entry.editing);
            compare(entered.count, 0);
            compare(slider.value, 65);
        }
        function test_keyboard() {
            entry.forceActiveFocus();
            keyClick(Qt.Key_Space);
            verify(entry.editing);
        }
    }
}
