import QtQml
import qs.services

QtObject {
    id: view

    property string path
    property bool watchChanges
    property bool printErrors
    property string fixtureText: ""
    signal fileChanged()
    signal loadFailed(int error)
    signal loaded()

    Component.onCompleted: {
        Fixture.registerFileView(view);
        view.reload();
    }
    onPathChanged: view.reload()

    function text() { return view.fixtureText; }

    function reload() {
        if (!view.path)
            return;
        const value = Fixture.fileText(view.path);
        if (value === null) {
            view.loadFailed(1);
            return;
        }
        view.fixtureText = value;
        view.loaded();
    }
}
