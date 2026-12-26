pragma Singleton
import QtQml
QtObject {
    function log() {}
    function scope() { return {debug: log, info: log, trace: log, warn: log, error: log, enabled: function() { return false; }} }
}
