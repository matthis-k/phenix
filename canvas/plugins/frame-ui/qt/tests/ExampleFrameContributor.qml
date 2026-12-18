import QtQuick

Item {
    required property var services
    required property var chrome
    readonly property var actions: [{id:"example",label:"Add example"}]
    readonly property var providers: []
    function invokeAction(id) {
        if(id!=="example")return false
        chrome.invocations++
        return true
    }
}
