import QtQuick
import "SidebarLayout.js" as SidebarLayout

QtObject {
    id: navigation
    required property real capacity
    required property var layouts
    property string branch: ""
    property var remembered: ({})
    property real span: 0
    property real snapWidth: 0
    property bool resizing: false
    readonly property var presentation: SidebarLayout.fitting(layouts, Math.min(capacity, Math.max(0, span)))
    readonly property var dragPresentation: SidebarLayout.fitting(layouts, Math.min(capacity, snapWidth))
    property real dragFloor: 0
    signal branchRemembered(var branches)

    function branchState(key) { return remembered[key] || ({tool:""}) }
    function remember(key, state) {
        const next = Object.assign({}, remembered)
        next[key] = state
        remembered = next
        branchRemembered(next)
    }
    function resizeTo(width) { span = Math.max(0, Math.min(capacity, width)) }
    function begin(floor) {
        dragFloor = floor
        snapWidth = presentation.minimum
        resizing = true
    }
    function preview(width) {
        if (resizing) snapWidth = SidebarLayout.latched(layouts, width, snapWidth, dragFloor, capacity)
    }
    function settle(width, dragged) {
        if (dragged) preview(width)
        span = dragged ? snapWidth : Math.max(0, Math.min(capacity, width))
        resizing = false
        return span
    }
    function request(mode) {
        const layout = layouts.find(entry => entry.mode === mode)
        if (layout) resizeTo(layout.minimum)
    }
    function selectFamily(key, close, railWidth) {
        branch = close ? "" : key
        resizeTo(close ? 0 : railWidth)
    }
    function selectRoot(key, hasMenu) {
        branch = key
        resizeTo(0)
        if (hasMenu) request("quick")
    }
    function selectMember(key, hasMenu, keepFull) {
        branch = key
        request(hasMenu ? (keepFull ? "full" : "quick") : "family")
    }
    function toggleSettings(key, fold, familyInset) {
        branch = key
        if (fold) resizeTo(familyInset)
        else request("quick")
    }
    function followTool(key, previousMode, hasMenu, familyInset) {
        if (branch) branch = key
        if (previousMode === "full" || previousMode === "quick") {
            if (hasMenu) request(previousMode)
            else resizeTo(familyInset)
        }
    }
}
