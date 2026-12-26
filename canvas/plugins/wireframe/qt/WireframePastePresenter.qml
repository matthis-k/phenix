pragma ComponentBehavior: Bound
import QtQuick
import Phenix.Canvas

Item {
    required property var services
    required property var chrome

    readonly property var indexTypes:[{id:"phenix.wireframe.screen",label:qsTr("Wireframe")}]
    readonly property var actions:[{id:"newWireframe",order:60,label:qsTr("Wireframe")}]
    function invokeAction(id){
        return id==="newWireframe"&&services.actionResult("phenix.wireframe.edit",{action:"blank"}).ok
    }

    readonly property var resourceFormats:[{mime:"application/x-phenix-wireframe",label:qsTr("Wireframe"),
        input:source=>({action:"paste_wireframe",source})}]
    function clipboardChoices(snapshot) {
        const source = snapshot.hasUrls ? snapshot.fileText : snapshot.text
        if (!source) return null
        const format = WireframeClipboard.format(source)
        if (!format) return null
        return {choices:[{label:format === 1 ? qsTr("Paste as wireframe") : qsTr("Paste Figma wireframe"),
            input:{action:"paste_wireframe",source:source},
            resource:{kind:"text",mime:"application/x-phenix-wireframe",label:qsTr("Wireframe"),text:source}}]}
    }
    function invokeClipboard(input, point) {
        return services.actionResult("phenix.wireframe.edit",
            Object.assign({},input,{screen:{x:point.x,y:point.y}}))
    }
}
