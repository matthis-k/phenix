import QtQml

// A set shared by all surfaces on one Shell. A preview can construct its own.
QtObject {
    required property NetworkDomain network
    // What plugins put in the slot "features".
    property list<Feature> added

    function feature(role) { return added.find(feature => feature.domain.role === role)?.domain ?? null; }
}
