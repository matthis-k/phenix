pragma Singleton
import QtQml
QtObject {
    property bool isActive: true
    function fixturePath(name) { return name; }
    function loadFixtureSync(path) {
        return [
            { name: "Aurora Browser", desktopName: "aurora-browser.desktop", actions: [{id:"new-window",name:"New Window"}] },
            { name: "Nimbus Terminal", desktopName: "nimbus-terminal.desktop", actions: [{id:"new-window",name:"New Window"}, {id:"new-tab",name:"New Tab"}] }
        ];
    }
}
