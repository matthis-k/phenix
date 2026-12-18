import QtQuick
import QtQuick.Controls

Item {
    id:host
    required property var registration
    required property var services
    readonly property Popup presenter:loader.status===Loader.Ready&&
        loader.item instanceof Popup&&typeof loader.item.openFor==="function"?loader.item:null
    readonly property bool opened:!!presenter&&presenter.visible
    readonly property string capability:presenter?registration.capability:""
    function supports(tool) {
        return !!tool && !!capability && !!tool.surfaces && tool.surfaces.includes(capability)
    }
    function present(tool,position) {
        if(presenter&&services.owns(tool))return presenter.openFor(tool,position)
        return false
    }
    function dismiss(){if(opened)presenter.close()}
    function reload(){
        dismiss()
        if(registration)loader.setSource(registration.component,{services:host.services})
        else loader.source=""
    }
    Connections {
        target:host.presenter
        function onClosed(){
            Qt.callLater(()=>{if(!host.opened)host.services.returnFocus()})
        }
    }
    onRegistrationChanged:reload()
    Component.onCompleted:reload()
    Loader {
        id:loader
        onLoaded:if(host.presenter)host.presenter.modal=true
    }
}
