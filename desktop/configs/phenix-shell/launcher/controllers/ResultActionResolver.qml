import QtQml
import qs.services
import "../logic/"

QtObject {
    readonly property var tracer: Logger.scope("launcher.resultAction", { category: "launcher" })
    readonly property var prof: Profiler.scope("launcher.resultAction", { category: "launcher" })
    id: root

    property var controller: null
    property var actionController: null
    property var controlHandler: null
    required property var commandExecutor

    function _activateResultAction(result, actionId) {
        if (!result || !root.controller || !root.controller.actions) {
            tracer.debug("activateResultAction", function() { return { reason: "no result", actionId: actionId || "" }; });
            return false;
        }
        var outcome = root.controller.actions._activateResultAction(result, actionId);
        return !!(outcome && outcome.success);
    }

    readonly property var activateResultAction: prof.fn("activateResultAction", _activateResultAction)

    function actionFor(result, actionId) {
        if (result.switchActions && result.switchActions[actionId])
            return result.switchActions[actionId];
        var actions = result.actions || [];
        for (var i = 0; i < actions.length; i += 1) {
            if (actions[i] && actions[i].id === actionId)
                return actions[i];
        }
        return null;
    }
}
