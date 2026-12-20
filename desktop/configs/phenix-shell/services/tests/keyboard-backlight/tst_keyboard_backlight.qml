import QtQuick
import QtTest
import qs.services

Item {
    width: 320
    height: 120

    TestCase {
        name: "KeyboardBacklightService"
        when: windowShown

        function resetService() {
            KeyboardBacklight.available = false;
            KeyboardBacklight.source = "";
            KeyboardBacklight.target = "";
            KeyboardBacklight.brightnessPath = "";
            KeyboardBacklight.currentValue = 0;
            KeyboardBacklight.maxValue = 0;
            KeyboardBacklight.requestedValue = -1;
            KeyboardBacklight.pendingValue = -1;
            KeyboardBacklight.activeValue = -1;
            KeyboardBacklight.requestRevision = 0;
            KeyboardBacklight.probeRevision = -1;
            KeyboardBacklight.currentOperationKind = "";
            KeyboardBacklight.currentOperationTarget = "";
            KeyboardBacklight.currentOperationRunning = false;
            KeyboardBacklight.currentOperationLastError = "";
        }

        function init() {
            Fixture.reset();
            resetService();
            KeyboardBacklight.refresh();
            tryVerify(() => KeyboardBacklight.available && KeyboardBacklight.value === 2);
        }

        function cleanup() {
            Fixture.autoProbe = true;
            Fixture.autoRead = true;
            Fixture.autoSet = false;
            KeyboardBacklight.pendingValue = -1;
            while (Fixture.activeSets.length > 0)
                Fixture.finishSet(Fixture.activeSets[0], 0);
            while (Fixture.activeProbes.length > 0)
                Fixture.finishProbe(Fixture.activeProbes[0]);
            while (Fixture.activeReads.length > 0)
                Fixture.finishRead(Fixture.activeReads[0]);
            wait(260);
            wait(10);
        }

        function test_discoversUpowerAndLedSources() {
            compare(KeyboardBacklight.source, "upower");
            compare(KeyboardBacklight.target, "/org/freedesktop/UPower/KbdBacklight/test");
            compare(KeyboardBacklight.brightnessPath, Fixture.levelPath);
            compare(KeyboardBacklight.maxValue, 3);
            compare(KeyboardBacklight.isToggle, false);
            compare(KeyboardBacklight.percent, 67);

            Fixture.probeLine = "leds|tpacpi::kbd_backlight|/sys/class/leds/tpacpi::kbd_backlight|1|1";
            Fixture.levelPath = "/sys/class/leds/tpacpi::kbd_backlight/brightness";
            Fixture.levelValue = 1;
            resetService();
            KeyboardBacklight.refresh();
            tryVerify(() => KeyboardBacklight.available && KeyboardBacklight.source === "leds");
            compare(KeyboardBacklight.target, "tpacpi::kbd_backlight");
            compare(KeyboardBacklight.maxValue, 1);
            compare(KeyboardBacklight.currentValue, 1);
            compare(KeyboardBacklight.isToggle, true);
        }

        function test_optimisticValueUntilConfirmed() {
            verify(KeyboardBacklight.setValue(1));
            compare(KeyboardBacklight.value, 1);
            compare(KeyboardBacklight.requestedValue, 1);
            compare(KeyboardBacklight.activeValue, 1);
            compare(Fixture.setCommands.length, 1);
            compare(Fixture.setCommands[0].source, "upower");
            compare(Fixture.setCommands[0].target, "/org/freedesktop/UPower/KbdBacklight/test");
            compare(Fixture.setCommands[0].value, 1);
            verify(Fixture.setCommands[0].command.includes("SetBrightness"));
            compare(Fixture.appliedSets.length, 0);
            verify(KeyboardBacklight.busy);

            Fixture.finishSet(Fixture.activeSets[0], 0);
            compare(KeyboardBacklight.requestedValue, 1);
            compare(KeyboardBacklight.pendingValue, -1);
            verify(!KeyboardBacklight.busy);
            compare(Fixture.appliedSets.length, 1);
            compare(Fixture.appliedSets[0].value, 1);

            tryVerify(() => KeyboardBacklight.requestedValue === -1
                && KeyboardBacklight.currentValue === 1 && KeyboardBacklight.value === 1);
            compare(KeyboardBacklight.observedPercent, 33);
        }

        function test_rapidDragCoalescesAndSerializesWrites() {
            verify(KeyboardBacklight.setValue(1));
            verify(KeyboardBacklight.setValue(2));
            verify(KeyboardBacklight.setValue(3));

            compare(KeyboardBacklight.value, 3);
            compare(KeyboardBacklight.activeValue, 1);
            compare(KeyboardBacklight.pendingValue, 3);
            compare(Fixture.setCommands.length, 1);
            compare(Fixture.maxConcurrentSets, 1);

            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => Fixture.activeSets.length === 1 && Fixture.activeSets[0].value === 3);
            compare(Fixture.setCommands.length, 2);
            compare(Fixture.setCommands[1].value, 3);
            compare(Fixture.maxConcurrentSets, 1);
            compare(KeyboardBacklight.value, 3);
            verify(KeyboardBacklight.busy);

            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => KeyboardBacklight.requestedValue === -1 && KeyboardBacklight.value === 3);
            compare(Fixture.appliedSets.map(entry => entry.value), [1, 3]);
            compare(Fixture.maxConcurrentSets, 1);
            verify(!KeyboardBacklight.busy);
        }

        function test_toggleBacklightUsesLedFallback() {
            Fixture.probeLine = "leds|tpacpi::kbd_backlight|/sys/class/leds/tpacpi::kbd_backlight|1|1";
            Fixture.levelPath = "/sys/class/leds/tpacpi::kbd_backlight/brightness";
            Fixture.levelValue = 1;
            resetService();
            KeyboardBacklight.refresh();
            tryVerify(() => KeyboardBacklight.available && KeyboardBacklight.isToggle);
            compare(KeyboardBacklight.maxValue, 1);
            compare(KeyboardBacklight.value, 1);

            verify(KeyboardBacklight.setEnabled(false));
            compare(KeyboardBacklight.value, 0);
            compare(Fixture.setCommands.length, 1);
            compare(Fixture.setCommands[0].source, "leds");
            compare(Fixture.setCommands[0].target, "tpacpi::kbd_backlight");
            compare(Fixture.setCommands[0].value, 0);
            compare(Fixture.setCommands[0].command,
                ["brightnessctl", "-q", "-c", "leds", "-d", "tpacpi::kbd_backlight", "set", "0"]);
            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => KeyboardBacklight.requestedValue === -1
                && KeyboardBacklight.currentValue === 0 && KeyboardBacklight.value === 0);

            verify(KeyboardBacklight.setEnabled(true));
            compare(KeyboardBacklight.value, 1);
            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => KeyboardBacklight.requestedValue === -1
                && KeyboardBacklight.currentValue === 1 && KeyboardBacklight.value === 1);
            compare(Fixture.appliedSets.map(entry => entry.value), [0, 1]);
        }

        function test_failedWriteRevertsAndNextWriteRecovers() {
            verify(KeyboardBacklight.setValue(3));
            compare(KeyboardBacklight.value, 3);
            Fixture.finishSet(Fixture.activeSets[0], 1);
            compare(KeyboardBacklight.requestedValue, -1);
            compare(KeyboardBacklight.value, 2);
            verify(!KeyboardBacklight.busy);
            verify(KeyboardBacklight.currentOperationLastError.indexOf("failed") >= 0);

            verify(KeyboardBacklight.setValue(1));
            compare(KeyboardBacklight.value, 1);
            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => KeyboardBacklight.requestedValue === -1
                && KeyboardBacklight.observedPercent === 33);
            compare(KeyboardBacklight.value, 1);
            compare(KeyboardBacklight.currentOperationLastError, "");
        }

        function test_invalidInputAndClamping() {
            compare(KeyboardBacklight.setValue(NaN), false);
            compare(KeyboardBacklight.setValue(undefined), false);
            compare(KeyboardBacklight.value, 2);
            compare(Fixture.setCommands.length, 0);
            compare(KeyboardBacklight.requestedValue, -1);

            verify(KeyboardBacklight.setValue(99));
            compare(KeyboardBacklight.value, 3);
            compare(Fixture.setCommands[0].value, 3);
            verify(KeyboardBacklight.setValue(-4));
            compare(KeyboardBacklight.value, 0);
            compare(Fixture.setCommands.length, 1);
        }

        function test_externalChangesUpdateObservedValue() {
            Fixture.levelValue = 1;
            Fixture.reloadFiles();
            tryVerify(() => KeyboardBacklight.currentValue === 1 && KeyboardBacklight.value === 1);

            verify(KeyboardBacklight.setValue(3));
            Fixture.levelValue = 0;
            Fixture.reloadFiles();
            compare(KeyboardBacklight.currentValue, 1);
            compare(KeyboardBacklight.value, 3);
            compare(KeyboardBacklight.requestedValue, 3);

            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => KeyboardBacklight.requestedValue === -1
                && KeyboardBacklight.currentValue === 3 && KeyboardBacklight.value === 3);
        }

        function test_missingNativePathPollsUpowerReads() {
            Fixture.probeLine = "upower|/org/freedesktop/UPower/KbdBacklight/test||1|3";
            Fixture.readValue = 1;
            resetService();
            KeyboardBacklight.refresh();
            tryVerify(() => KeyboardBacklight.available && KeyboardBacklight.source === "upower");
            compare(KeyboardBacklight.brightnessPath, "");
            compare(KeyboardBacklight.currentValue, 1);

            Fixture.readValue = 3;
            KeyboardBacklight.refresh();
            tryVerify(() => KeyboardBacklight.currentValue === 3 && KeyboardBacklight.value === 3);
            verify(Fixture.readCount >= 1);

            verify(KeyboardBacklight.setValue(2));
            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => KeyboardBacklight.requestedValue === -1
                && KeyboardBacklight.currentValue === 2 && KeyboardBacklight.value === 2);
        }

        function test_unavailableDeviceHidesAndRemovalClearsState() {
            Fixture.probeLine = "";
            Fixture.probeCode = 1;
            resetService();
            KeyboardBacklight.refresh();
            tryVerify(() => !KeyboardBacklight.available && KeyboardBacklight.value === 0
                && Fixture.activeProbes.length === 0);
            compare(KeyboardBacklight.isToggle, false);
            compare(KeyboardBacklight.setValue(1), false);
            compare(Fixture.setCommands.length, 0);

            Fixture.probeLine = "upower|/org/freedesktop/UPower/KbdBacklight/test|/sys/class/leds/test::kbd_backlight|2|3";
            Fixture.probeCode = 0;
            KeyboardBacklight.refresh();
            tryVerify(() => KeyboardBacklight.available && KeyboardBacklight.value === 2);

            Fixture.levelReadable = false;
            Fixture.reloadFiles();
            tryVerify(() => !KeyboardBacklight.available);
            compare(KeyboardBacklight.value, 0);
            compare(KeyboardBacklight.source, "");
            compare(KeyboardBacklight.isToggle, false);
            compare(KeyboardBacklight.setValue(1), false);
        }

        function test_rejectsInvalidProbeOutput() {
            Fixture.probeLine = "garbage";
            resetService();
            KeyboardBacklight.refresh();
            tryVerify(() => !KeyboardBacklight.available && Fixture.probeCount >= 1
                && Fixture.activeProbes.length === 0);
            Fixture.probeLine = "leds|../bad|/sys/class/leds/bad|1|1";
            const firstCount = Fixture.probeCount;
            KeyboardBacklight.refresh();
            tryVerify(() => Fixture.probeCount === firstCount + 1 && Fixture.activeProbes.length === 0);
            compare(KeyboardBacklight.available, false);
            Fixture.probeLine = "upower|/org/freedesktop/UPower/KbdBacklight/test|/sys/class/leds/test::kbd_backlight|5|3";
            const secondCount = Fixture.probeCount;
            KeyboardBacklight.refresh();
            tryVerify(() => Fixture.probeCount === secondCount + 1 && Fixture.activeProbes.length === 0);
            compare(KeyboardBacklight.available, false);
        }
    }
}
