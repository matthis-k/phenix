import QtQuick

// A missing/invalid registration does not fall back to the bundled rail.
Item {
    id:host
    required property var registration
    required property var services
    readonly property Item presenter:loader.status===Loader.Ready&&loader.item instanceof Item?loader.item:null
    readonly property string capability:presenter?registration.capability:""
    readonly property Item inspectorMount:presenter?.inspectorMount||null
    readonly property Item utilityMount:presenter?.utilityMount||null
    readonly property var familyLayouts:presenter?.familyLayouts||[]
    readonly property var settingsLayouts:presenter?.settingsLayouts||[]
    readonly property bool hasToolLayouts:familyLayouts.length>0||settingsLayouts.length>0
    function supports(tool) {
        return !!tool && !!capability && !!tool.surfaces && tool.surfaces.includes(capability)
    }
    function reload(){
        if(registration)loader.setSource(registration.component,{services:host.services})
        else loader.source=""
    }
    onRegistrationChanged:reload()
    Component.onCompleted:reload()
    Loader{id:loader}
}
