import QtQml
QtObject {
    readonly property var tabOrder: ["overview", "wifi", "audio"]
    readonly property var byRole: ({overview:{accent:"#89b4fa"}, wifi:{accent:"#89b4fa"}, audio:{accent:"#89b4fa"}})
    function navigationGlyph(tab) { return "view-grid-symbolic"; }
    function searchLabel(tab) { return tab === "wifi" ? "Wi-Fi" : tab; }
}
