import QtQml
import qs.services

QtObject {
    readonly property var tracer: Logger.scope("launcher.targetResolver", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher.targetResolver", { category: "launcher" })
    id: root

    property var controller: null

    function selectedActionTarget() {
        if (!root.controller) {
            tracer.trace("selectedActionTarget", function() { return { reason: "no controller" }; });
            return null;
        }

        if (root.controller.currentTreeKey) {
            var treeRow = root.controller.findTreeRowData(root.controller.currentTreeKey);
            if (treeRow)
                return root.targetForKey(root.controller.currentTreeKey) || treeRow;
            return null;
        }
        return root.controller.selectedResult();
    }

    function targetForKey(key) {
        if (!root.controller || !key)
            return null;
        var row = null;
        if (typeof root.controller.findTreeRowData === "function")
            row = root.controller.findTreeRowData(key);
        if (!row && root.controller.results) {
            for (var i = 0; i < root.controller.results.length; i += 1) {
                if (root.controller.rowKey(root.controller.results[i]) === key) {
                    row = root.controller.results[i];
                    break;
                }
            }
        }
        if (!row)
            return null;
        var parent = typeof root.controller.findParentResultByKey === "function"
            ? root.controller.findParentResultByKey(key)
            : null;
        return Object.assign({}, row, {
            source: row.source || (parent ? parent.source || parent.backendId : ""),
            category: row.category || (parent ? parent.category : "")
        });
    }

    function _activateTreeRowByKey(key, actionId) {
        if (!root.controller || !root.controller.actions) {
            tracer.debug("activateTreeRowByKey", function() { return { key: key, reason: "no controller" }; });
            return false;
        }
        if (actionId)
            return root.controller.actions.dispatchActionByKey(key, actionId);
        var result = root.controller.actions.activateByKey(key, false);
        return !!(result && result.success);
    }

    readonly property var activateTreeRowByKey: prof.fn("activateTreeRowByKey", _activateTreeRowByKey)

    function treeActivateCurrent() {
        if (root.controller && root.controller.currentTreeKey)
            return root.activateTreeRowByKey(root.controller.currentTreeKey, null);
        return false;
    }
}
