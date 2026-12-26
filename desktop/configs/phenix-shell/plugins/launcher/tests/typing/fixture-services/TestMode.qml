pragma Singleton
import QtQml
QtObject {
    property bool isActive: true
    function fixturePath(name) { return name; }
    function loadFixtureSync(path) {
        return [
            { name: "Thunar File Manager", genericName: "File Manager", desktopName: "thunar.desktop", actions: [{id:"open-home",name:"Home"},{id:"open-trash",name:"Trash"}] },
            { name: "Firefox", desktopName: "firefox.desktop", actions: [{id:"new",name:"New"},{id:"private-window",name:"New Private Window"}] },
            { name: "Firefox ESR", desktopName: "firefox-esr.desktop", actions: [{id:"new-window",name:"New Window"}] },
            { name: "Aurora Browser", desktopName: "aurora-browser.desktop", actions: [{id:"new-window",name:"New Window"}] },
            { name: "Nimbus Terminal", desktopName: "nimbus-terminal.desktop", actions: [{id:"new-window",name:"New Window"}, {id:"new-tab",name:"New Tab"}] },
            { name: "Nimbus Notes", desktopName: "nimbus-notes.desktop", actions: [{id:"new-window",name:"New Window"}] },
            { name: "Zeta Utility", desktopName: "zeta.desktop", actions: [
                {id:"settings",name:"Settings"},
                {id:"uninstall",name:"Uninstall"},
                {id:"show-in-folder",name:"Show in Folder"}
            ] }
        ];
    }
}
