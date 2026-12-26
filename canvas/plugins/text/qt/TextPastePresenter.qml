pragma ComponentBehavior: Bound
import QtQuick
Item {
    required property var services
    required property var chrome
    // Makes the font known by name to the inline editor.
    FontLoader { source: "FuzzyBubbles-Regular.ttf" }
    readonly property var resourceFormats:[{mime:"text/plain",label:qsTr("Text"),
        input:source=>textInput(source)}]
    function textInput(source) {
        if(source.length>8192||source.split("\n").length>128)return null
        // Text boxes validate the UTF-8 byte limit too.
        let bytes=0
        for(const ch of source){const cp=ch.codePointAt(0);bytes+=cp<128?1:cp<2048?2:cp<65536?3:4}
        return bytes<=8192 ? {action:"paste",text:source} : null
    }
    function plainTextChoice(source) {
        const input=textInput(source)
        return input ? {label:qsTr("Paste as text"),input,
            resource:{kind:"text",mime:"text/plain",label:qsTr("Text"),text:source}} : null
    }
    function invokeClipboard(input, point) {
        return services.actionResult("phenix.text.edit",
            Object.assign({},input,{screen:{x:point.x,y:point.y}}))
    }
}
