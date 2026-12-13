import QtQuick
import QtTest
import ".." as ShellStyle

TestCase {
    name: "ClockFormat"
    ShellStyle.ClockFormat {
        id: clock
        date: new Date(2026, 11, 13, 16, 41)
        formatLocaleName: "de_DE.UTF-8"
        messageLocaleName: "en_US.UTF-8"
    }

    function test_locale_categories_stay_independent() {
        compare(clock.dateText, "Sunday, 13. December 2026");
        compare(clock.timeText, "16:41");
        clock.messageLocaleName = "de_DE.UTF-8";
        compare(clock.dateText, "Sonntag, 13. Dezember 2026");
        clock.formatLocaleName = "en_US.UTF-8";
        clock.messageLocaleName = "en_US.UTF-8";
        compare(clock.timeText.replace(/\s+/g, " "), "4:41 PM");
    }
}
