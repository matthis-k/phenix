import QtQuick

QtObject {
    required property date date
    required property string formatLocaleName
    required property string messageLocaleName

    readonly property var formatLocale: locale(formatLocaleName)
    readonly property var messageLocale: locale(messageLocaleName)

    // The time locale chooses the pattern; the UI locale supplies word names.
    readonly property string dateText: date.toLocaleDateString(messageLocale, formatLocale.dateFormat(Locale.LongFormat))
    readonly property string timeText: date.toLocaleTimeString(messageLocale, formatLocale.timeFormat(Locale.ShortFormat))

    function locale(name: string): var {
        return name ? Qt.locale(name.split(".")[0]) : Qt.locale();
    }
}
