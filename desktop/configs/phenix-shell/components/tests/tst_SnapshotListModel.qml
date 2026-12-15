import QtQuick
import QtTest
import ".." as Shell

Item {
    id: scene
    width: 300
    height: 300

    QtObject { id: liveEndpoint }

    Shell.SnapshotListModel {
        id: snapshots
        keyOf: entry => String(entry.id)
    }

    Repeater {
        id: rows
        model: snapshots.model
        delegate: Item {
            required property string key
            required property var payload
        }
    }

    TestCase {
        name: "SnapshotListModel"
        when: windowShown

        function test_keeps_delegate_on_refresh_reorder_and_removal() {
            snapshots.items = [
                { id: 1, volume: 20, raw: liveEndpoint },
                { id: 2, volume: 40 }
            ];
            tryCompare(rows, "count", 2);
            const first = rows.itemAt(0);
            const second = rows.itemAt(1);
            compare(first.payload.raw, liveEndpoint);

            snapshots.items = [
                { id: 2, volume: 45 },
                { id: 1, volume: 25, raw: liveEndpoint },
                { id: 3, volume: 100 }
            ];
            tryCompare(rows, "count", 3);
            compare(rows.itemAt(0), second);
            compare(rows.itemAt(1), first);
            compare(first.payload.volume, 25);
            compare(first.payload.raw, liveEndpoint);
            compare(second.payload.volume, 45);

            snapshots.items = [{ id: 2, volume: 45 }];
            tryCompare(rows, "count", 1);
            compare(rows.itemAt(0), second);
        }
    }
}
