
// Thin adapter for existing fixed-gap rows. New groups can use ControlGroup.
ControlGroup {
    property real spacing: 0

    preferredGap: spacing
    joinMode: spacing === 0 ? "joined" : "separate"
}
