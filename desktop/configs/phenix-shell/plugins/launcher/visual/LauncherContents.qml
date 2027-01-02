pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import qs.services
import qs.components as Components
import ".." as Launcher
import Phenix.Style as UI

Components.SemanticColumn {
    id: root
    required property QtObject controller
    required property QtObject resultTransitions
    required property Component resultDelegate
    property int rowHeight: 56
    property int iconSize: 32
    property int visibleResultRows: 12
    // The space on the screen. Longer results scroll.
    property real maximumHeight: Infinity
    property bool showSubtitles: true
    property bool showActionHint: true
    property bool showEvidence: false
    property bool inputFocused: false
    required property Item cornerSurface
    readonly property int searchHeight: 32

    readonly property alias inputField: input
    readonly property alias resultsViewport: resultsFrame
    readonly property alias resultItems: resultsList
    signal inputKey(var event, bool hasSelection)
    signal queryEdited(string text)
    signal snapshotRequested()
    signal closeRequested()
    group: Components.SemanticColumn.Launcher
    height: implicitHeight

    UI.SearchField {
        id: input
        placeholderText: qsTr("Search apps, ? for sources")
        text: root.controller.query
        focus: root.inputFocused
        Layout.fillWidth: true
        Layout.preferredHeight: root.searchHeight
        idleBorder: Config.styling.bg4
        cornerOf: root.cornerSurface
        onTextEdited: root.queryEdited(text)
        Keys.onPressed: event => root.inputKey(event, (input.selectedText || "").length > 0)
    }

    Launcher.LauncherFeedback {
        id: feedback
        Layout.fillWidth: true
        query: root.controller.query || ""
        loading: root.controller.searchPending
        settled: root.controller.resultsCurrent
        resultCount: root.controller.results ? root.controller.results.length : 0
    }

    UI.ActionList {
        id: actionMenu

        objectName: "launcherActionMenu"
        visible: root.controller.actions && root.controller.actions.actionMenuOpen
        Layout.fillWidth: true
        Layout.preferredHeight: visible ? Math.min(naturalHeight, root.rowHeight * 4) : 0
        sections: visible ? root.controller.actions.actionMenuSections : []
        minimumTarget: Math.min(32, Config.controlMetrics.hitHeight)
        wrapTab: true
        paletteAnchor: root
        onActionRequested: function(actionId) {
            if (root.controller && root.controller.actions)
                root.controller.actions.activateMenuItem(actionId);
            Qt.callLater(function() {
                if (root && root.inputField && root.controller && root.controller.actions &&
                        root.controller.actions.actionMenuOpen)
                    root.inputField.forceActiveFocus();
            });
        }
        Keys.onEscapePressed: function(event) {
            if (root.controller && root.controller.actions) {
                root.controller.actions.closeActionMenu();
                event.accepted = true;
            }
        }
    }

    Connections {
        target: root.controller.actions
        // A row took the keyboard for its text field.
        function onQuestionChanged() { if (!root.controller.actions.question) input.forceActiveFocus(); }
    }

    Item {
        id: resultsFrame
        readonly property real heightLimit: Math.max(root.rowHeight,
            Math.min(root.rowHeight * root.visibleResultRows, root.maximumHeight - y))
        readonly property real targetHeight: {
            const contentHeight = root.resultTransitions.contentHeight || resultsList.contentHeight || 0;
            const bootstrapHeight = root.resultTransitions.hasActiveItems ? root.rowHeight : 0;
            return Math.min(Math.max(contentHeight, bootstrapHeight), heightLimit);
        }

        visible: targetHeight > 0 || resultsList.contentHeight > 0
        clip: true
        Layout.fillWidth: true
        Layout.preferredHeight: targetHeight
        Layout.maximumHeight: heightLimit

        function ensureActiveVisible() {
            if (root.controller.selectedIndex < 0)
                return;

            var current = resultsList.itemAtIndex(root.controller.selectedIndex);
            if (!current)
                return;

            var y = current.y;
            var height = current.height;

            if (root.controller.navigation.isInTree()) {
                var treeRowH = 44;
                if (current.item && current.item.treeRowHeight)
                    treeRowH = current.item.treeRowHeight;
                y += root.rowHeight + Math.max(0, root.controller.treeVisualRow) * treeRowH;
                height = treeRowH;
            }

            if (y < resultsList.contentY)
                resultsList.contentY = y;
            else if (y + height > resultsList.contentY + resultsList.height)
                resultsList.contentY = Math.max(0, Math.min(y, y + height - resultsList.height));
        }

        Connections {
            target: root.controller
            function onActiveNodeKeyChanged() { Qt.callLater(resultsFrame.ensureActiveVisible); }
            function onTreeVisualRowChanged() { Qt.callLater(resultsFrame.ensureActiveVisible); }
            function onResultsChanged() {
                root.snapshotRequested();
                Qt.callLater(resultsFrame.ensureActiveVisible);
            }
        }

        PositionedResultList {
            id: resultsList
            enabled: root.controller.resultsCurrent
            anchors.fill: parent
            coordinator: root.resultTransitions
            resultDelegate: root.resultDelegate
            controller: root.controller
            iconSize: root.iconSize
            visibleResultRows: root.visibleResultRows
            showSubtitles: root.showSubtitles
            showActionHint: root.showActionHint
            showEvidence: root.showEvidence
            estimatedRowHeight: root.rowHeight

            onCloseRequested: root.closeRequested()
        }
    }
}
