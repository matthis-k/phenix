import QtQuick

Item {
    id:host
    // The plugin that fills the sidebar slot, if any.
    property var entry:null
    required property var services
    readonly property Item presenter:loader.status===Loader.Ready&&loader.item instanceof Item?loader.item:null
    readonly property string capability:presenter?"canvas.surface.sidebar":""
    readonly property Item inspectorMount:presenter?.inspectorMount||null
    readonly property Item utilityMount:presenter?.utilityMount||null
    readonly property var familyLayouts:presenter?.familyLayouts||[]
    readonly property var settingsLayouts:presenter?.settingsLayouts||[]
    readonly property bool hasToolLayouts:familyLayouts.length>0||settingsLayouts.length>0
    function supports(tool) {
        return !!tool && !!capability && !!tool.surfaces && tool.surfaces.includes(capability)
    }
    function reload(){
        if(entry)loader.setSource(entry.component,{services:host.services})
        else loader.source=""
    }
    onEntryChanged:reload()
    Component.onCompleted:reload()
    Loader{id:loader}
}
