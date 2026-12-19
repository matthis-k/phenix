pragma Singleton

import QtQml

QtObject {
    readonly property var behaviour: ({animation: {enabled: true}})
    readonly property var motion: ({micro: 10, short: 60, medium: 120, long: 180})
}
