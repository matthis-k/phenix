pragma Singleton

import Quickshell
import Quickshell.Io

// GIO owns application visibility and desktop IDs. All launcher queries reuse
// this snapshot; installing or removing an app does not require polling.
Singleton {
    id: root

    property var entries: []

    Process {
        running: !TestMode.isActive
        command: ["phenix-desktop-launch", "--watch"]
        stdout: SplitParser {
            onRead: line => {
                try {
                    const catalog = JSON.parse(line);
                    if (Array.isArray(catalog))
                        root.entries = catalog;
                } catch (error) {
                    console.warn("Desktop application catalog:", error);
                }
            }
        }
    }
}
