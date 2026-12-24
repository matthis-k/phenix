import QtQuick

// Keep the viewport, gestures and kinetic motion owned by Qt's Flickable.
// Only constrain the axes which have actual overflow; no extra scroll animation.
QtObject {
    id: root

    required property Flickable viewport
    property bool scrollingAllowed: true
    property int direction: Flickable.VerticalFlick

    readonly property bool horizontalOverflow: viewport !== null
        && direction !== Flickable.VerticalFlick
        && viewport.contentWidth + viewport.leftMargin + viewport.rightMargin > viewport.width
    readonly property bool verticalOverflow: viewport !== null
        && direction !== Flickable.HorizontalFlick
        && viewport.contentHeight + viewport.topMargin + viewport.bottomMargin > viewport.height
    readonly property bool canScroll: scrollingAllowed && (horizontalOverflow || verticalOverflow)

    // Wayland reports finger scrolling as pixel deltas followed by ScrollEnd.
    // Preserve native input and hand off only an actual high-resolution gesture.
    property TouchpadMomentum touchpadMomentum: TouchpadMomentum {
        viewport: root.viewport
        horizontal: root.direction === Flickable.HorizontalFlick
            || (root.horizontalOverflow && !root.verticalOverflow)
        enabled: root.canScroll && String(Qt.platform.pluginName).startsWith("wayland")
    }

    property Binding interactionBinding: Binding {
        target: root.viewport
        property: "interactive"
        when: root.viewport !== null
        value: root.canScroll
    }

    property Binding directionBinding: Binding {
        target: root.viewport
        property: "flickableDirection"
        when: root.viewport !== null
        value: root.direction
    }

    property Binding boundsBinding: Binding {
        target: root.viewport
        property: "boundsBehavior"
        when: root.viewport !== null
        value: Flickable.StopAtBounds
    }

    // Content may shrink (or the viewport grow) during a kinetic scroll.
    // Cancel the native flick before restoring the lost axis to its valid origin.
    onHorizontalOverflowChanged: {
        if (!horizontalOverflow && viewport) {
            viewport.cancelFlick()
            viewport.contentX = viewport.originX - viewport.leftMargin
        }
    }

    onVerticalOverflowChanged: {
        if (!verticalOverflow && viewport) {
            viewport.cancelFlick()
            viewport.contentY = viewport.originY - viewport.topMargin
        }
    }

    onCanScrollChanged: {
        if (!canScroll && viewport)
            viewport.cancelFlick()
    }
}
