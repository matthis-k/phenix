import QtQml
import qs.services
import "../logic/"

QtObject {
    readonly property var tracer: Logger.scope("launcher.controlInteraction", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher.controlInteraction", { category: "launcher" })
    id: root

    property var controller: null
    property var targetResolver: null
    required property var commandExecutor

    function _selectedTarget() {
        return root.targetResolver ? root.targetResolver.selectedActionTarget() : null;
    }

    function synchronizeTreeSwitchState(result) {
        if (!result || !root.controller || !root.controller.actions)
            return;
        if (!root.controller.isInTree() || !root.controller.currentTreeKey)
            return;
        root.controller.actions.scheduleRefresh();
    }

    function _adjustSelectedValue(delta, coarse) {
        var result = root._selectedTarget();
        if (!result || !root.controller || !root.controller.actions) {
            tracer.debug("adjustSelectedValue", function() { return { reason: "no target", delta: delta }; });
            return false;
        }
        var key = root.controller.rowKey(result);
        var success = root.controller.actions.adjustByKey(key, delta, !!coarse);
        tracer.trace("adjustSelectedValue", function() {
            return { delta: delta, coarse: !!coarse, targetId: key, success: success };
        });
        return !!success;
    }

    readonly property var adjustSelectedValue: prof.fn("adjustSelectedValue", _adjustSelectedValue)

    function toggleSelectedSwitch() {
        var result = root._selectedTarget();
        if (!result || !root.controller || !root.controller.actions) {
            tracer.debug("toggleSelectedSwitch", function() { return { reason: "no target" }; });
            return false;
        }
        var key = root.controller.rowKey(result);
        var success = root.controller.actions.toggleByKey(key);
        tracer.info("toggleSelectedSwitch", function() {
            return { targetId: key, success: !!success };
        });
        return !!success;
    }

    function toggleSelectedMute() {
        if (root.controller && root.controller.actions && typeof root.controller.actions.toggleByKey === "function") {
            var result = root._selectedTarget();
            if (!result)
                return false;
            return root.controller.actions.toggleByKey(root.controller.rowKey(result));
        }
        return root.toggleSelectedSwitch();
    }

    function _refreshSwitchResult(result, action) {
        if (!root.controller || !root.controller.actions)
            return false;
        return root.controller.actions.refreshSwitchResult(result, action);
    }

    readonly property var refreshSwitchResult: prof.fn("refreshSwitchResult", _refreshSwitchResult)
}
