pragma Singleton

import QtQml
import qs.services
import "domains" as Model

// Session commands are shared by the shell, but not owned by Power & Display.
QtObject {
    readonly property Model.SessionState presentation: Model.SessionState {
        busy: SessionController.busy
        pendingOperation: SessionController.pendingOperation
        lastError: SessionController.lastError
    }

    function execute(operation) { return SessionController.execute(operation); }
    function executePayload(payload) { return SessionController.executePayload(payload); }
}
