import QtQuick
import QtQuick.Layouts
import QtTest
import Phenix.Style 1.0 as Phenix

Rectangle {
    id: scene
    width: 720; height: 420
    color: Phenix.PhenixConfig.tones.backdrop
    Phenix.SectionCard {
        x: 16; y: 30; width: 290
        heading: "Actions"
        Phenix.ActionList {
            id: list
            width: parent.width
            Layout.preferredHeight: 176
            Layout.maximumHeight: 176
            sections: [
                { title: "Canvas", rows: [
                    { id: "copy", label: "Copy", shortcut: "Ctrl+C" },
                    { id: "disabled", label: "Unavailable", enabled: false },
                    { separator: true },
                    { id: "paste", label: "Paste as diagram" }
                ] },
                { title: "Resource", rows: [
                    { id: "picture", label: "Insert image" },
                    { id: "pdf", label: "Insert PDF" }
                ] }
            ]
        }
    }
    Phenix.RadialMenu {
        id: radial
        x: 350; y: 30
        actions: [
            { id: "network", label: "Network" },
            { id: "devices", label: "Devices", children: [
                { id: "audio", label: "Audio" }, { id: "bluetooth", label: "Bluetooth" }
            ] },
            { id: "disabled", label: "Unavailable", enabled: false },
            { id: "overview", label: "Quick settings" }
        ]
    }
    Phenix.ValueSlider {
        id: slider
        x: 16; y: 334
        width: 174
        Accessible.name: "Volume"
        from: 0; to: 100; value: 25
    }
    Phenix.TooltipBubble {
        x: 16; y: 383
        title: "Label"; detail: "Tooltip stays click-through"
        width: implicitWidth; height: implicitHeight
    }
    SignalSpy { id: listSpy; target: list; signalName: "actionRequested" }
    SignalSpy { id: radialSpy; target: radial; signalName: "chosen" }
    SignalSpy { id: dismissSpy; target: radial; signalName: "dismissed" }
    TestCase {
        name: "SharedMenus"
        when: windowShown
        function test_listFocusAndDispatch() {
            listSpy.clear()
            compare(list.actionRows().length, 4)
            verify(list.focusAction("copy"))
            compare(list.actionRows()[0].activeFocus, true)
            keyClick(Qt.Key_Down)
            verify(list.actionRows()[1].activeFocus)
            keyClick(Qt.Key_Return)
            compare(listSpy.count, 1)
            compare(listSpy.signalArguments[0][0], "paste")
            keyClick(Qt.Key_End)
            verify(list.actionRows()[3].activeFocus)
            tryVerify(() => list.contentItem.contentY > 0)
        }

        function test_listEnterOnlyCommitsOnMatchingRelease() {
            listSpy.clear()
            verify(list.focusAction("copy"))
            keyPress(Qt.Key_Return)
            compare(listSpy.count, 0)
            verify(list.focusAction("paste"))
            keyRelease(Qt.Key_Return)
            compare(listSpy.count, 0)

            keyClick(Qt.Key_Enter)
            compare(listSpy.count, 1)
            compare(listSpy.signalArguments[0][0], "paste")

            keyPress(Qt.Key_Return)
            const item = list.actionRows()[1]
            item.enabled = false
            keyRelease(Qt.Key_Return)
            item.enabled = true
            compare(listSpy.count, 1)
            verify(list.focusAction("copy"))
            keyClick(Qt.Key_Space)
            compare(listSpy.count, 2)
            compare(listSpy.signalArguments[1][0], "copy")
            listSpy.clear()
        }

        function test_radialLayoutAndBounds() {
            const G = Phenix.RadialGeometry
            const fit = G.fitSquare(Qt.point(0,0), Qt.rect(12,24,120,160), 320)
            compare(fit.side, 120)
            compare(fit.x, 12)
            compare(fit.y, 24)
            const item = radial.actions[0]
            const ring = G.layoutRing([item], 20, 50, 20, null)
            compare(G.hit(ring, 50, 15, 50).item.id, "network")
            compare(G.hit(ring, 50, 50, 50), null)
            compare(G.hit(ring, 110, 50, 50), null)
            const pop = Phenix.PopupPlacement.place(Qt.rect(50,90,10,10),
                Qt.size(34,24), Qt.rect(5,5,120,100), 4)
            compare(pop.side, "above")
        }

        function test_radialKeyboardPointerAndBack() {
            radial.reset()
            radial.forceActiveFocus()
            keyClick(Qt.Key_Right)
            compare(radial.activeIndex, 0)
            keyClick(Qt.Key_Right)
            keyClick(Qt.Key_Return)
            compare(radial.level.length, 2)
            keyClick(Qt.Key_Escape)
            compare(radial.activeIndex, 1)
            keyClick(Qt.Key_Right)
            compare(radial.activeIndex, 3) // disabled entry skipped
            const radius = (radial.rim + radial.innerRadius) / 2
            const p = radial.diameter / 2
            const angle = (radial.sectors[0].mid - 90) * Math.PI / 180
            mouseClick(radial, p + Math.cos(angle) * radius, p + Math.sin(angle) * radius)
            compare(radialSpy.count, 1)
            compare(radialSpy.signalArguments[0][0], "network")
            keyClick(Qt.Key_Escape)
            compare(dismissSpy.count, 1)
        }

        function test_radialPressDoesNotActivateReplacement() {
            radial.reset()
            const original = radial.actions
            const active = radial.sectors[0]
            const radius = (radial.rim + radial.innerRadius) / 2
            const center = radial.diameter / 2
            const angle = (active.mid - 90) * Math.PI / 180
            const x = center + Math.cos(angle) * radius
            const y = center + Math.sin(angle) * radius
            radialSpy.clear()
            mousePress(radial, x, y)
            radial.actions = [{ id: "replacement", label: "Replacement" }, ...original.slice(1)]
            mouseRelease(radial, x, y)
            const emitted = radialSpy.count
            radial.actions = original
            radialSpy.clear()
            compare(emitted, 0)
            mouseClick(radial, x, y)
            compare(radialSpy.count, 1)
            compare(radialSpy.signalArguments[0][0], "network")
            radialSpy.clear()
        }

        function test_radialTouchCancelsWhenActionsChange() {
            radial.reset()
            const original = radial.actions
            const radius = (radial.rim + radial.innerRadius) / 2
            const center = radial.diameter / 2
            const angle = (radial.sectors[0].mid - 90) * Math.PI / 180
            const x = center + Math.cos(angle) * radius
            const y = center + Math.sin(angle) * radius
            radialSpy.clear()
            const touch = touchEvent(radial)
            touch.press(0, radial, x, y).commit()
            radial.actions = [{ id: "replacement", label: "Replacement" }, ...original.slice(1)]
            touch.release(0, radial, x, y).commit()
            const emitted = radialSpy.count
            radial.actions = original
            radialSpy.clear()
            compare(emitted, 0)
            touch.press(0, radial, x, y).commit()
            touch.release(0, radial, x, y).commit()
            compare(radialSpy.count, 1)
            compare(radialSpy.signalArguments[0][0], "network")
            radialSpy.clear()
        }

        function test_radialDisablingScaleSettlesFade() {
            radial.enter()
            const face = radial.children[0]
            tryVerify(() => face.opacity > 0 && face.opacity < 1)
            const palette = Phenix.PhenixConfig.motion
            palette.durationScale = 0
            const opacityAfter = face.opacity
            palette.durationScale = 1
            compare(opacityAfter, 1)
        }

        function test_valueSliderNativePointer() {
            compare(slider.value, 25);
            mouseClick(slider, 141, slider.height / 2);
            verify(slider.value > 75 && slider.value < 90);
            compare(slider.implicitHeight, Phenix.PhenixConfig.controlHeight);
            compare(slider.indicatorThickness, Phenix.PhenixConfig.spacingUnit);
        }

        function test_themeDefaultsAndLiveOverride() {
            compare(Phenix.PhenixConfig.baseRadius, 12)
            compare(Phenix.PhenixConfig.layout.sectionInset, 8)
            Phenix.PhenixConfig.density = "roomy"
            compare(Phenix.PhenixConfig.layout.sectionInset, 12)
            Phenix.PhenixConfig.baseRadius = 0
            Phenix.PhenixConfig.motion.durations = ({enter: 84});
            Phenix.PhenixConfig.motion.curves = ({enter: Easing.Linear});
            compare(Phenix.PhenixConfig.motion.duration(Phenix.MotionPalette.Enter), 84);
            compare(Phenix.PhenixConfig.motion.easingType(Phenix.MotionPalette.Enter), Easing.Linear);
            Phenix.PhenixConfig.motion.reducedMotion = true
            radial.enter()
            compare(radial.path.length, 0)
            compare(radial.children[0].opacity, 1)
            Phenix.PhenixConfig.baseRadius = 12
            Phenix.PhenixConfig.density = "standard"
            Phenix.PhenixConfig.motion.durations = ({});
            Phenix.PhenixConfig.motion.curves = ({});
            Phenix.PhenixConfig.motion.reducedMotion = false
        }
    }
}
