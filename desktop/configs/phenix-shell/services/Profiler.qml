pragma Singleton
import QtQml

QtObject {
    id: root

    // Config pushes settings after its construction. Never resolve Config while
    // creating this singleton: Config itself uses Profiler.scope().
    property bool devMode: false
    property bool installed: false
    property string mode: "off"

    readonly property bool recording: mode !== "off"
    readonly property bool countersEnabled: mode === "counters" || mode === "spans" || mode === "detailed"
    readonly property bool spansEnabled: mode === "spans" || mode === "detailed"
    readonly property bool detailedEnabled: mode === "detailed"

    property int maxEvents: 50000
    property int maxSamplesPerName: 512
    property bool storeReady: false

    signal modeChangedForProfiler(string mode)

    function applySettings(settings) {
        const resize = maxEvents !== settings.maxEvents || maxSamplesPerName !== settings.maxSamplesPerName
        devMode = settings.devMode
        installed = settings.installed || devMode
        maxEvents = Math.max(1, settings.maxEvents || 50000)
        maxSamplesPerName = Math.max(1, settings.maxSamplesPerName || 512)
        if (resize)
            storeReady = false
        mode = settings.mode || (devMode ? "spans" : "off")
        if (mode !== "off")
            ensureStore()
    }

    // Only touch the store once measurement is actually requested.
    function ensureStore() {
        if (storeReady)
            return true
        try {
            if (typeof ProfilerStore.configure !== "function")
                return false
            ProfilerStore.configure({
                installed: installed || devMode,
                mode: mode,
                maxEvents: maxEvents,
                maxSamplesPerName: maxSamplesPerName
            })
            storeReady = true
            return true
        } catch (error) {
            console.warn("Profiler unavailable:", error)
            return false
        }
    }

    onModeChanged: {
        if (storeReady) {
            try { ProfilerStore.setMode(mode) }
            catch (error) { storeReady = false }
        } else if (mode !== "off") {
            ensureStore()
        }
        modeChangedForProfiler(mode)
    }

    function enable() {
        installed = true
        mode = "spans"
        return { ok: true, mode: mode }
    }

    function disable() {
        mode = "off"
        return { ok: true, mode: mode }
    }

    function toggle() {
        return recording ? disable() : enable()
    }

    function setMode(nextMode) {
        if (!["off", "counters", "spans", "detailed"].includes(nextMode)) {
            return {
                ok: false,
                error: "Invalid profiler mode: " + nextMode
            }
        }

        if (!installed && nextMode !== "off")
            installed = true

        mode = nextMode
        return { ok: true, mode: mode }
    }

    function reset() {
        if (!ensureStore())
            return { ok: false, error: "Profiler store unavailable" }
        ProfilerStore.reset()
        return { ok: true }
    }

    function status() {
        return {
            installed: installed,
            mode: mode,
            recording: recording,
            countersEnabled: countersEnabled,
            spansEnabled: spansEnabled,
            detailedEnabled: detailedEnabled,
            maxEvents: maxEvents,
            eventCount: storeReady ? ProfilerStore.eventCount : 0,
            droppedEventCount: storeReady ? ProfilerStore.droppedEventCount : 0
        }
    }

    function collect(options) {
        if (!ensureStore())
            return { ok: true, mode: mode, eventCount: 0, droppedEventCount: 0, stats: [] }
        return ProfilerStats.collect(options || {})
    }

    function report(options) {
        if (!ensureStore())
            return "Profiler unavailable"
        return ProfilerStats.textReport(options || {})
    }

    function flamegraph(options) {
        if (!ensureStore())
            return ""
        return ProfilerStats.flamegraph(options || {})
    }

    function profiled(name, fn, options) {
        // Construct wrappers without accessing the store. A wrapper remains
        // usable when the profiler is disabled, uninitialized or broken.
        const category = (options && options.category) || inferCategory(name)
        let nameId = null
        let categoryId = null

        return function profiledWrapper() {
            if (root.mode === "off" || !root.ensureStore())
                return fn.apply(this, arguments)

            let span = null
            let slowThresholdUs = 0
            try {
                if (nameId === null)
                    nameId = ProfilerStore.internName(name)
                if (categoryId === null)
                    categoryId = ProfilerStore.internCategory(category)
                slowThresholdUs = (options && options.slowThresholdUs) || root.slowThresholdForCategoryUs(categoryId)
                span = ProfilerStore.begin(nameId, categoryId)
            } catch (error) {
                return fn.apply(this, arguments)
            }

            try {
                return fn.apply(this, arguments)
            } catch (error) {
                try { ProfilerStore.markError(span) } catch (_) {}
                throw error
            } finally {
                try { ProfilerStore.end(span, slowThresholdUs) } catch (_) {}
            }
        }
    }

    function scope(prefix, defaults) {
        defaults = defaults || {}

        return {
            fn: function(name, fn, options) {
                return root.profiled(prefix + "." + name, fn, mergeOptions(defaults, options))
            },

            begin: function(name) {
                if (root.mode === "off" || !root.ensureStore())
                    return null

                const fullName = prefix + "." + name
                try {
                    return ProfilerStore.begin(
                        ProfilerStore.internName(fullName),
                        ProfilerStore.internCategory(defaults.category || root.inferCategory(fullName))
                    )
                } catch (_) {
                    return null
                }
            },

            end: function(span) {
                if (span !== null && span !== undefined) {
                    try { ProfilerStore.end(span, 0) } catch (_) {}
                }
            }
        }
    }

    function mergeOptions(a, b) {
        if (!b)
            return a

        const result = {}
        for (const key in a)
            result[key] = a[key]
        for (const key in b)
            result[key] = b[key]
        return result
    }

    function inferCategory(name) {
        const dot = name.indexOf(".")
        return dot > 0 ? name.slice(0, dot) : "general"
    }

    function slowThresholdForCategoryUs(categoryId) {
        const category = ProfilerStore.categoryName(categoryId)

        switch (category) {
        case "launcher": return 8000
        case "backend": return 8000
        case "policy": return 1000
        case "service": return 5000
        case "animation": return 4000
        case "ipc": return 10000
        case "render": return 16600
        default: return 8000
        }
    }
}
