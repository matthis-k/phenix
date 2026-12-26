import QtQuick
import QtTest
import qs.services

Item {
    width: 320
    height: 120

    TestCase {
        name: "BrightnessService"
        when: windowShown

        function resetService() {
            Brightness.available = false;
            Brightness.currentValue = 0;
            Brightness.maxValue = 100;
            Brightness.requestedPercent = -1;
            Brightness.pendingPercent = -1;
            Brightness.activePercent = -1;
            Brightness.requestRevision = 0;
            Brightness.probeRevision = -1;
            Brightness.currentOperationKind = "";
            Brightness.currentOperationTarget = "";
            Brightness.currentOperationRunning = false;
            Brightness.currentOperationLastError = "";
        }

        function init() {
            Fixture.reset();
            resetService();
            Brightness.refresh();
            tryVerify(() => Brightness.available && Brightness.percent === 60);
        }

        function cleanup() {
            Fixture.autoProbe = true;
            Brightness.pendingPercent = -1;
            while (Fixture.activeSets.length > 0)
                Fixture.finishSet(Fixture.activeSets[0], 0);
            while (Fixture.activeProbes.length > 0)
                Fixture.finishProbe(Fixture.activeProbes[0]);
            wait(260);
            wait(10);
        }

        function test_optimisticValueUntilConfirmed() {
            verify(Brightness.setPercent(42));
            compare(Brightness.percent, 42);
            compare(Brightness.requestedPercent, 42);
            compare(Brightness.activePercent, 42);
            compare(Fixture.setCommands, [42]);
            compare(Fixture.appliedSets, []);
            verify(Brightness.busy);

            Fixture.finishSet(Fixture.activeSets[0], 0);
            compare(Brightness.percent, 42);
            compare(Brightness.requestedPercent, 42);
            compare(Brightness.pendingPercent, -1);
            verify(!Brightness.busy);
            compare(Fixture.appliedSets, [42]);

            tryVerify(() => Brightness.requestedPercent === -1 && Brightness.percent === 42);
            compare(Brightness.observedPercent, 42);
        }

        function test_rapidDragCoalescesAndSerializesWrites() {
            verify(Brightness.setPercent(10));
            verify(Brightness.setPercent(20));
            verify(Brightness.setPercent(30));
            verify(Brightness.setPercent(40));

            compare(Brightness.percent, 40);
            compare(Brightness.activePercent, 10);
            compare(Brightness.pendingPercent, 40);
            compare(Fixture.setCommands, [10]);
            compare(Fixture.maxConcurrentSets, 1);

            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => Fixture.activeSets.length === 1 && Fixture.activeSets[0].target === 40);
            compare(Fixture.setCommands, [10, 40]);
            compare(Fixture.maxConcurrentSets, 1);
            compare(Brightness.percent, 40);
            verify(Brightness.busy);

            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => Brightness.requestedPercent === -1 && Brightness.percent === 40);
            compare(Fixture.setCommands, [10, 40]);
            compare(Fixture.appliedSets, [10, 40]);
            compare(Fixture.maxConcurrentSets, 1);
            verify(!Brightness.busy);
        }

        function test_staleProbeDoesNotSnapBack() {
            Fixture.autoProbe = false;
            Brightness.refresh();
            const stale = Fixture.activeProbes[Fixture.activeProbes.length - 1];
            verify(stale);

            verify(Brightness.setPercent(75));
            compare(Brightness.percent, 75);
            Fixture.finishProbe(stale);
            compare(Brightness.percent, 75);
            compare(Brightness.requestedPercent, 75);

            verify(Brightness.setPercent(80));
            compare(Brightness.percent, 80);
            compare(Brightness.pendingPercent, 80);
            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => Fixture.activeSets.length === 1 && Fixture.activeSets[0].target === 80);
            compare(Brightness.percent, 80);
            Fixture.finishSet(Fixture.activeSets[0], 0);

            tryVerify(() => Fixture.activeProbes.length > 0 && Fixture.activeProbes[0].text === "80 100");
            const confirmation = Fixture.activeProbes[Fixture.activeProbes.length - 1];
            Fixture.finishProbe(confirmation);
            tryVerify(() => Brightness.requestedPercent === -1 && Brightness.percent === 80);
        }

        function test_failedWriteRevertsAndNextWriteRecovers() {
            verify(Brightness.setPercent(80));
            compare(Brightness.percent, 80);
            Fixture.finishSet(Fixture.activeSets[0], 1);
            compare(Brightness.requestedPercent, -1);
            compare(Brightness.percent, 60);
            verify(!Brightness.busy);
            verify(Brightness.currentOperationLastError.indexOf("failed") >= 0);

            verify(Brightness.setPercent(90));
            compare(Brightness.percent, 90);
            Fixture.finishSet(Fixture.activeSets[0], 0);
            tryVerify(() => Brightness.requestedPercent === -1 && Brightness.percent === 90);
            compare(Brightness.currentOperationLastError, "");
        }

        function test_invalidInputIsIgnored() {
            compare(Brightness.setPercent(NaN), false);
            compare(Brightness.setPercent(undefined), false);
            compare(Brightness.percent, 60);
            compare(Fixture.setCommands, []);
            compare(Brightness.requestedPercent, -1);
        }
    }
}
