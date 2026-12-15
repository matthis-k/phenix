pragma Singleton
import QtQml
QtObject {
    function metricsFor() { return {count:0,lastUsed:0}; }
    function record() {}
}
