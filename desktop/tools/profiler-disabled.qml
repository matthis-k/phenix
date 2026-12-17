pragma Singleton
import QtQml

// Release-only API shim: no clock, storage, statistics or per-call wrappers.
QtObject {
    readonly property bool devMode: false
    readonly property bool installed: false
    readonly property string mode: "off"
    readonly property bool recording: false
    readonly property bool countersEnabled: false
    readonly property bool spansEnabled: false
    readonly property bool detailedEnabled: false
    readonly property int maxEvents: 0
    readonly property int maxSamplesPerName: 0

    signal modeChangedForProfiler(string mode)

    function applySettings(settings) {}
    function profiled(name, fn, options) { return fn }
    readonly property var noOpScope: ({
        fn: function(name, fn, options) { return fn },
        begin: function(name) { return null },
        end: function(span) {}
    })
    function scope(prefix, defaults) { return noOpScope }

    function unavailable() {
        return { ok: false, error: "Profiling was not included in this package; use phenix-shell-profiled" }
    }
    function enable() { return unavailable() }
    function disable() { return { ok: true, mode: "off" } }
    function toggle() { return unavailable() }
    function setMode(nextMode) { return nextMode === "off" ? disable() : unavailable() }
    function reset() { return { ok: true } }
    function status() {
        return { available: false, installed: false, mode: "off", recording: false,
                 countersEnabled: false, spansEnabled: false, detailedEnabled: false,
                 maxEvents: 0, eventCount: 0, droppedEventCount: 0 }
    }
    function collect(options) { return unavailable() }
    function report(options) { return unavailable().error }
    function flamegraph(options) { return "" }
}
