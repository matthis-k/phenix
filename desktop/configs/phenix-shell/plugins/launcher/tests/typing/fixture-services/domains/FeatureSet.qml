import QtQml

// Plain Qt typing test: the full native QML replay separately wires the real features.
QtObject {
    required property QtObject network
    property var added: []
    required property QtObject notifications
    required property QtObject audio
    required property QtObject energy
    required property QtObject stats
}
