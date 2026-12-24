pragma Singleton
import QtQml

QtObject {
    property int probeCurrent: 60
    property int probeMax: 100
    property int probeCode: 0
    property bool autoProbe: true
    property int setCode: 0
    property bool autoSet: false

    property int probeCount: 0
    property var activeProbes: []
    property var setCommands: []
    property var appliedSets: []
    property var activeSets: []
    property int concurrentSets: 0
    property int maxConcurrentSets: 0

    function reset() {
        for (const probe of activeProbes)
            probe.done = true;
        for (const set of activeSets)
            set.done = true;
        probeCurrent = 60;
        probeMax = 100;
        probeCode = 0;
        autoProbe = true;
        setCode = 0;
        autoSet = false;
        probeCount = 0;
        activeProbes = [];
        setCommands = [];
        appliedSets = [];
        activeSets = [];
        concurrentSets = 0;
        maxConcurrentSets = 0;
    }

    function startProbe(process) {
        const entry = {
            process: process,
            text: `${probeCurrent} ${probeMax}`,
            code: probeCode,
            done: false
        };
        probeCount += 1;
        activeProbes = activeProbes.concat([entry]);
        if (autoProbe)
            Qt.callLater(() => finishProbe(entry));
        return entry;
    }

    function finishProbe(entry) {
        if (!entry || entry.done)
            return;
        entry.done = true;
        activeProbes = activeProbes.filter(item => item !== entry);
        const [current, max] = entry.text.split(" ");
        entry.process.finish({ text: `test_bl,backlight,${current},50%,${max}`, code: entry.code });
    }

    function startSet(process, command) {
        const target = parseInt(command[command.length - 1], 10);
        setCommands = setCommands.concat([target]);
        concurrentSets += 1;
        maxConcurrentSets = Math.max(maxConcurrentSets, concurrentSets);
        const entry = {
            process: process,
            target: target,
            done: false
        };
        activeSets = activeSets.concat([entry]);
        if (autoSet)
            Qt.callLater(() => finishSet(entry, setCode));
        return entry;
    }

    function finishSet(entry, code) {
        if (!entry || entry.done)
            return;
        entry.done = true;
        concurrentSets -= 1;
        activeSets = activeSets.filter(item => item !== entry);
        if (code === 0) {
            probeCurrent = entry.target;
            appliedSets = appliedSets.concat([entry.target]);
        }
        entry.process.finish({ code: code });
    }
}
