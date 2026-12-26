//@ pragma UseQApplication
import QtQml
import Quickshell
import qs.kernel

ShellRoot {
    Plugins { id: plugins }

    Component.onCompleted: Shell.start(plugins.list)
}
