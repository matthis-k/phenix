import QtQml

// A set shared by all surfaces on one Shell. A preview can construct its own.
QtObject {
    required property NetworkDomain network
    // A Feature for each plugin that brings one.
    property list<Feature> added
    required property NotificationsDomain notifications
    required property AudioDomain audio
    required property EnergyDomain energy
    required property StatsDomain stats
}
