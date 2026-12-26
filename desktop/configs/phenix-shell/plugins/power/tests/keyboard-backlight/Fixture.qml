pragma Singleton
import QtQml

QtObject {
    property string probeLine: "upower|/org/freedesktop/UPower/KbdBacklight/test|/sys/class/leds/test::kbd_backlight|2|3"
    property int probeCode: 0
    property bool autoProbe: true
    property int readValue: 2
    property int readCode: 0
    property bool autoRead: true
    property int setCode: 0
    property bool autoSet: false
    property bool levelReadable: true
    property int levelValue: 2
    property string levelPath: "/sys/class/leds/test::kbd_backlight/brightness"

    property int probeCount: 0
    property int readCount: 0
    property var activeProbes: []
    property var activeReads: []
    property var fileViews: []
    property var setCommands: []
    property var appliedSets: []
    property var activeSets: []
    property int concurrentSets: 0
    property int maxConcurrentSets: 0

    function reset() {
        for (const probe of activeProbes)
            probe.done = true;
        for (const read of activeReads)
            read.done = true;
        for (const set of activeSets)
            set.done = true;
        probeLine = "upower|/org/freedesktop/UPower/KbdBacklight/test|/sys/class/leds/test::kbd_backlight|2|3";
        probeCode = 0;
        autoProbe = true;
        readValue = 2;
        readCode = 0;
        autoRead = true;
        setCode = 0;
        autoSet = false;
        levelReadable = true;
        levelValue = 2;
        levelPath = "/sys/class/leds/test::kbd_backlight/brightness";
        probeCount = 0;
        readCount = 0;
        activeProbes = [];
        activeReads = [];
        setCommands = [];
        appliedSets = [];
        activeSets = [];
        concurrentSets = 0;
        maxConcurrentSets = 0;
    }

    function registerFileView(view) {
        if (!fileViews.includes(view))
            fileViews = fileViews.concat([view]);
    }

    function fileText(path) {
        if (!levelReadable || path !== levelPath)
            return null;
        return String(levelValue);
    }

    function reloadFiles() {
        for (const view of fileViews)
            view.reload();
    }

    function startProbe(process) {
        const entry = {
            process: process,
            text: probeLine,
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
        entry.process.finish({ text: entry.code === 0 ? entry.text : "", code: entry.code });
    }

    function startRead(process) {
        const entry = {
            process: process,
            value: readValue,
            code: readCode,
            done: false
        };
        readCount += 1;
        activeReads = activeReads.concat([entry]);
        if (autoRead)
            Qt.callLater(() => finishRead(entry));
        return entry;
    }

    function finishRead(entry) {
        if (!entry || entry.done)
            return;
        entry.done = true;
        activeReads = activeReads.filter(item => item !== entry);
        entry.process.finish({ text: entry.code === 0 ? `i ${entry.value}` : "", code: entry.code });
    }

    function startSet(process, command) {
        const callIndex = command.indexOf("call");
        const target = command[0] === "brightnessctl"
            ? command[command.indexOf("-d") + 1]
            : command[callIndex + 2];
        const value = parseInt(command[command.length - 1], 10);
        const source = command[0] === "busctl" ? "upower" : "leds";
        const entry = {
            process: process,
            source: source,
            target: target,
            value: value,
            command: command.slice(),
            done: false
        };
        setCommands = setCommands.concat([entry]);
        concurrentSets += 1;
        maxConcurrentSets = Math.max(maxConcurrentSets, concurrentSets);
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
            readValue = entry.value;
            levelValue = entry.value;
            appliedSets = appliedSets.concat([{ source: entry.source, target: entry.target, value: entry.value }]);
        }
        entry.process.finish({ code: code });
    }
}
