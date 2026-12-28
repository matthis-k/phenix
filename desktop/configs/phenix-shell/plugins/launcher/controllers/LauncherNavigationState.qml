import QtQuick
import QtQml
import QtQml.Models
import qs.services
Item {
    readonly property var tracer: Logger.scope("launcher.navState", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher.navState", { category: "launcher" })
    id: root

    property var controller: null
    property var results: []
    property string resultsQuery: ""
    property int selectedIndex: 0
    property int selectedActionIndex: 0
    property var lastQuery: null
    property var lastDirective: null
    property var lastEvaluatedRoot: null

    readonly property var expandedNodeIds: collapseState.expandedNodeIds
    readonly property var collapsedResultIndices: collapseState.collapsedResultIndices
    readonly property var currentTreeView: treeAdapter.currentTreeView
    readonly property string currentTreeKey: treeAdapter.currentTreeKey
    readonly property int treeVisualRow: treeAdapter.treeVisualRow
    readonly property bool inTree: treeAdapter.inTree
    property var resultTreeViews: ({})
    property var resultView: null
    property string activeNodeKey: ""
    property string pendingSelectionKey: ""

    NavigationTargets {
        id: targets
        controller: root.controller
    }

    TreeViewSelectionAdapter {
        id: treeAdapter
        controller: root.controller
        property alias resultTreeViews: root.resultTreeViews
        property alias resultView: root.resultView
    }

    CollapseState {
        id: collapseState
        controller: root.controller
    }

    function rowKey(row) {
        return targets.rowKey(row);
    }

    function walkRows(rows, visitor) {
        targets.walkRows(rows, visitor);
    }

    function findRowByKey(rows, key) {
        return targets.findRowByKey(rows, key);
    }

    function findParentResultByKey(key) {
        return targets.findParentResultByKey(results, key);
    }

    function findInChildren(row, key) {
        return targets.findInChildren(row, key);
    }

    function hasActivation(row) {
        if (!row)
            return false;

        if (row.selectable === false)
            return false;

        return !!((row.actions && row.actions.length > 0)
            || row.hasAction
            || row.canExecuteNow
            || row.executable
            || row.switchActions
            || row.control
            || row.filterable);
    }

    function isSelectable(row) {
        if (!root.hasActivation(row))
            return false;

        if (root.queryIsEmptyForSelection())
            return true;

        return (row.ownScore || 0) > 0
            || !!row.ownVisible
            || row.explicitBrowseChild === true;
    }

    function isRowSelectable(row) {
        return root.isSelectable(row);
    }

    function selectRoot(index) {
        const row = results[index];
        if (!root.isSelectable(row))
            return false;
        root.applyNavigationTarget({ row, key: targets.rowKey(row), parentIndex: index, depth: 0 });
        return true;
    }

    function canSelectTreeRow(parentIndex, key) {
        const parent = results[parentIndex];
        return key !== targets.rowKey(parent) && root.isSelectable(targets.findInChildren(parent, key));
    }

    function selectedResult() {
        return selectedIndex >= 0 ? results[selectedIndex] : null;
    }

    function clearSearchOutputState() {
        lastQuery = null;
        lastDirective = null;
        lastEvaluatedRoot = null;
    }

    function clearResults() {
        tracer.info("clearResults", function() { return { prevCount: results.length }; });
        results = [];
        resultsQuery = "";
        resetSelection();
    }

    function refreshResults() {
        results = results.map(function(row) { return Object.assign({}, row); });
    }

    function patchRow(key, patch) {
        if (!key)
            return false;
        var found = false;
        function visit(row) {
            if (found || !row)
                return row;
            if (root.rowKey(row) === key) {
                found = true;
                return Object.assign({}, row, patch);
            }
            var children = row.children || [];
            if (children.length === 0)
                return row;
            var next = children.map(visit);
            return next.some(function(child, index) { return child !== children[index]; })
                ? Object.assign({}, row, { children: next }) : row;
        }
        var updated = results.map(visit);
        if (found)
            results = updated;
        return found;
    }

    function findResultByKey(key) {
        if (!key)
            return null;
        return targets.findRowByKey(results, key);
    }

    function selectResultByKey(key) {
        if (!key)
            return false;
        var flatTargets = root.navigationTargets();
        var target = flatTargets.find(function(item) { return item.key === key; });
        if (!target)
            return false;
        root.applyNavigationTarget(target);
        return true;
    }

    function resetSelection() {
        tracer.trace("resetSelection", function() { return {}; });
        selectedIndex = -1;
        selectedActionIndex = 0;
        activeNodeKey = "";
        pendingSelectionKey = "";
        treeAdapter.clear();
    }

    function resetTreeNavigation() {
        treeAdapter.clear();
        activeNodeKey = "";
    }

    function queryIsEmptyForSelection() {
        if (lastQuery && lastQuery.isEmpty !== undefined)
            return !!lastQuery.isEmpty;
        return !controller || !controller.query || controller.query.trim().length === 0;
    }

    function _setResults(newResults, sourceQuery) {
        tracer.info("setResults", function() { return { count: (newResults || []).length, query: sourceQuery, prevCount: results.length, sameQuery: (sourceQuery || "") === (resultsQuery || "") }; });
        var sameQuery = (sourceQuery || "") === (resultsQuery || "");
        var previousActiveKey = sameQuery ? (activeNodeKey || pendingSelectionKey) : "";
        var previousAction = selectedActionIndex;
        var oldResults = results;

        for (var previousIndex = 0; previousIndex < oldResults.length; previousIndex += 1) {
            var previousKey = targets.rowKey(oldResults[previousIndex]);
            if (!previousActiveKey && sameQuery && previousIndex === selectedIndex)
                previousActiveKey = previousKey;
        }

        // While results still arrive, the selection stays on the best one
        // unless the user has moved it.
        if (previousActiveKey && oldResults[0]?.metadata?.partial) {
            var oldTargets = targets.flatten(oldResults, collapseState.collapsedResultIndices, root.isRowSelectable);
            if (oldTargets[0]?.key === previousActiveKey)
                previousActiveKey = "";
        }

        resultTreeViews = {};
        treeAdapter.registeredRootKeys = {};
        results = newResults || [];
        resultsQuery = sourceQuery || "";
        selectedActionIndex = 0;
        treeAdapter.clear();
        if (!sameQuery)
            pendingSelectionKey = "";
        collapseState.collapsedResultIndices = collapseState.preserveCollapsedState(
            oldResults, results, function(r) { return targets.rowKey(r); }
        );

        var flatTargets = targets.flatten(results, collapseState.collapsedResultIndices, root.isRowSelectable);
        var selectedTarget = previousActiveKey
            ? flatTargets.find(function(t) { return t.key === previousActiveKey; })
            : null;
        if (previousActiveKey && !selectedTarget)
            pendingSelectionKey = previousActiveKey;
        else if (selectedTarget)
            pendingSelectionKey = "";
        // An advisory first row requires deliberate navigation. Do not select
        // a lower-ranked action (e.g. Web) behind the suggestion either.
        var firstTarget = flatTargets[0];
        if (!selectedTarget && !previousActiveKey && firstTarget && firstTarget.row.metadata?.explicitSelection !== true)
            selectedTarget = firstTarget;
        tracer.debug("setResults", function() { return { flatTargets: flatTargets.length, selectedKey: (selectedTarget || {}).key, prevActiveKey: previousActiveKey }; });
        root.applyNavigationTarget(selectedTarget || null);
        // Results that still arrive do not move the chosen action.
        if (previousActiveKey && activeNodeKey === previousActiveKey)
            selectedActionIndex = previousAction;
    }

    // Select a row that comes with the next results of this query.
    function expectSelection(key) {
        root.applyNavigationTarget(null);
        pendingSelectionKey = key;
    }

    readonly property var setResults: prof.fn("setResults", _setResults)

    function registerResultTreeView(index, treeView, resultKey) {
        const currentKey = targets.rowKey(results[index]);
        if (!currentKey || (resultKey && currentKey !== resultKey)) return;
        treeAdapter.registerTreeView(index, treeView, currentKey);
    }

    function _moveSelection(delta) {
        tracer.trace("moveSelection", function() { return { delta: delta, activeNodeKey: activeNodeKey, results: results.length }; });
        var flatTargets = root.navigationTargets();
        var nextTarget = targets.stepTarget(flatTargets, activeNodeKey, delta);
        if (!nextTarget) {
            tracer.debug("moveSelection", function() { return { action: "clear", reason: "no targets", delta: delta }; });
            root.applyNavigationTarget(null);
            return;
        }
        root.applyNavigationTarget(nextTarget);
    }

    readonly property var moveSelection: prof.fn("moveSelection", _moveSelection)

    function navigationTargets() {
        const mapped = {};
        return targets.flatten(results, collapseState.collapsedResultIndices, root.isRowSelectable, (index, key) => {
            if (!(index in mapped)) mapped[index] = treeAdapter.visibleKeys(index, targets.rowKey(results[index]));
            return mapped[index] ? mapped[index].has(key) : null;
        });
    }

    function resolveTreeViewAtIndex(index) {
        return treeAdapter.resolveTreeViewAtIndex(index);
    }

    function _applyNavigationTarget(target) {
        if (!target) {
            tracer.debug("applyNavigationTarget", function() { return { action: "clear", reason: "null target" }; });
            selectedIndex = -1;
            treeAdapter.clear();
            activeNodeKey = "";
            return;
        }
        var isTree = target.isTreeChild || target.depth > 0 || target.treeDepth > 0;
        tracer.trace("applyNavigationTarget", function() { return { key: target.key, parentIndex: target.parentIndex, depth: target.depth || target.treeDepth, isTree: isTree }; });
        selectedIndex = target.parentIndex;
        selectedActionIndex = 0;
        // A row that becomes active restores the tree's selection, so leave the
        // tree first.
        if (!isTree)
            treeAdapter.clear();
        activeNodeKey = target.key;
        if (isTree)
            treeAdapter.syncSelection(target.parentIndex, target.key);
    }

    readonly property var applyNavigationTarget: prof.fn("applyNavigationTarget", _applyNavigationTarget)

    function noteTreeCurrent(parentIndex, view, visualRow, key) {
        if (!key || parentIndex < 0 || !view || visualRow < 0 || !root.canSelectTreeRow(parentIndex, key))
            return false;
        selectedIndex = parentIndex;
        if (activeNodeKey !== key)
            selectedActionIndex = 0;
        activeNodeKey = key;
        treeAdapter.currentTreeView = view;
        treeAdapter.currentTreeKey = key;
        treeAdapter.treeVisualRow = visualRow;
        return true;
    }

    function syncTreeSelection(parentIndex, key) {
        return treeAdapter.syncSelection(parentIndex, key);
    }

    function findTreeVisualRow(treeView, key) {
        return treeAdapter.findVisualRow(treeView, key);
    }

    function enterTree(result, treeView) {
        return treeAdapter.enterTree(result, treeView);
    }

    function exitTree() {
        treeAdapter.clear();
    }

    function isInTree() {
        return treeAdapter.inTree;
    }

    function moveInTree(delta) {
        treeAdapter.moveInTree(delta);
    }

    function treeCollapseSelected() {
        if (root.isInTree()) {
            return treeAdapter.treeCollapseSelected();
        } else {
            return collapseState.toggleCollapseResultTree(selectedIndex);
        }
    }

    function treeExpandSelected() {
        if (root.isInTree()) {
            return treeAdapter.treeExpandSelected();
        } else {
            return collapseState.toggleExpandResultTree(selectedIndex);
        }
    }

    function toggleCollapseResultTree() {
        return root.treeCollapseSelected();
    }

    function toggleExpandResultTree() {
        return root.treeExpandSelected();
    }

    function treeToggleSelected() {
        return treeAdapter.treeToggleSelected();
    }

    function findTreeRowData(key) {
        return key ? targets.findRowByKey(results, key) : null;
    }

}
