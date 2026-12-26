import QtQml

// Plain Qt typing test: the full native QML replay separately wires the real features.
QtObject {
    required property QtObject network
    property var added: []
}
