import QtQuick
import QtTest
import QtQuick.Controls.Basic as C
import "../Phenix/Style" as UI

Item {
    id: scene
    width: 520; height: 510
    property int bodyHeight: 90
    property int bodyClicks: 0
    property bool observed: false
    property bool immediate: false
    property var commands: []
    property string radialChoice: ""
    property int dismissals: 0
    UI.MotionPalette { id: motion; durations: ({ disclosure: 145 }) }
    C.Button { id: header; width: 100; height: 32; text: "Details" }
    UI.DisclosureFrame {
        id: disclosure
        y: 34; width: 180; height: implicitHeight
        palette: motion
        restoreFocusTo: header
        Item {
            width: parent.width
            implicitHeight: scene.bodyHeight
            C.Button { id: body; width: 150; height: 55; onClicked: scene.bodyClicks++ }
        }
    }
    UI.DisclosureFrame {
        id: group
        x: 200; width: 130; height: implicitHeight; animationEnabled: false
        Rectangle { y: 8; width: 100; height: 16 }
        Rectangle { y: 40; width: 100; height: 20 }
    }
    C.Switch {
        id: sw
        y: 150
        UI.ToggleIntent {
            button: sw; observed: scene.observed
            onChangeRequested: value => {
                scene.commands = scene.commands.concat(value)
                if (scene.immediate) scene.observed = value
            }
        }
    }
    UI.ValueSlider { id: slider; y: 200; width: 170; height: 26; from: -10; to: 10; stepSize: 1 }
    UI.RadialMenu {
        id: radial
        x: 190; y: 135; width: 290; height: 290
        actions: [{id:"disabled",label:"Disabled",enabled:false},
                  {id:"sub",label:"Sub",children:[{id:"leaf",label:"Leaf"}]},
                  {id:"other",label:"Other"}]
        onChosen: id => scene.radialChoice = id
        onDismissed: scene.dismissals++
    }
    UI.ActionList {
        id: list
        y: 290; width: 180; height: 65
        sections: [{title:"Group",rows:[{id:"a",label:"A",checkable:true,checked:false},{id:"ignored",label:"Ignored",enabled:false},
          {separator:true},{id:"b",label:"B",objectName:"hostActionB"},{id:"c",label:"C"},{id:"d",label:"D"}]}]
    }
    UI.PlainTextField {id:compactField;x:340;y:10;compact:true;unit:"mm";widthSample:"10000.00";text:"210"}
    UI.PlainTextField {id:regularField;x:340;y:68;text:"Regular"}
    SignalSpy { id: actionSpy; target: list; signalName: "actionRequested" }
    TestCase {
        name: "SharedControlsStress"
        when: windowShown
        function init() {
            motion.reducedMotion = true
            disclosure.expanded = false
            group.expanded = false
            scene.bodyHeight = 90
            scene.bodyClicks = 0
            scene.observed = false
            scene.immediate = false
            scene.commands = []
            scene.radialChoice = ""
            scene.dismissals = 0
            radial.reset()
            slider.value = 0
            actionSpy.clear()
            header.forceActiveFocus()
            motion.reducedMotion = false
        }
        function test_disclosure_reversal_repeated() {
            for (let i=0; i<10; i++) {
                disclosure.expanded = true
                tryVerify(() => disclosure.progress > 0 && disclosure.progress < 1)
                let before = disclosure.progress
                disclosure.expanded = false
                verify(Math.abs(disclosure.progress - before) * disclosure.contentHeight < 1,
                       "collapse must start within one pixel of the painted position")
                before = disclosure.progress
                disclosure.expanded = true
                verify(Math.abs(disclosure.progress - before) * disclosure.contentHeight < 1,
                       "reopen must start within one pixel of the painted position")
                tryVerify(() => disclosure.progress === 1)
                disclosure.expanded = false
                tryVerify(() => disclosure.progress === 0)
                compare(disclosure.implicitHeight, 0)
                verify(!disclosure.visible)
            }
        }
        function test_disclosure_focus_and_outgoing_input() {
            disclosure.expanded = true
            tryVerify(() => disclosure.progress === 1)
            body.forceActiveFocus()
            verify(body.activeFocus)
            mouseClick(body, 3, 3)
            compare(scene.bodyClicks, 1)
            disclosure.expanded = false
            verify(header.activeFocus)
            verify(!body.enabled)
            verify(disclosure.visible)
            mouseClick(scene, 3, 38)
            compare(scene.bodyClicks, 1)
            tryVerify(() => disclosure.progress === 0)
        }
        function test_disclosure_resize_and_reduced_motion_midflight() {
            disclosure.expanded = true
            tryVerify(() => disclosure.progress > 0 && disclosure.progress < 1)
            scene.bodyHeight = 170
            compare(disclosure.contentHeight, 170)
            compare(disclosure.implicitHeight, 170 * disclosure.progress)
            motion.reducedMotion = true
            compare(disclosure.progress, 1)
            compare(disclosure.implicitHeight, 170)
            disclosure.expanded = false
            compare(disclosure.progress, 0)
        }
        function test_disclosure_direct_fixed_size_children() {
            group.expanded = true
            compare(group.contentHeight, 60, "natural height must contain both direct visual children")
        }
        function test_toggle_delayed_rejected_and_immediate() {
            for (let i=0;i<8;i++) {
                mouseClick(sw)
                compare(sw.checked, false)
            }
            compare(scene.commands, Array(8).fill(true))
            scene.observed = true
            compare(sw.checked, true)
            sw.forceActiveFocus()
            keyClick(Qt.Key_Space)
            compare(sw.checked, true)
            compare(scene.commands[8], false)
            scene.immediate = true
            keyClick(Qt.Key_Space)
            compare(sw.checked, false)
            compare(scene.commands.length, 10)
            keyClick(Qt.Key_Space)
            compare(sw.checked, true)
            compare(scene.commands.length, 11)
        }
        function test_slider_range_keyboard_and_mirror() {
            compare(slider.trackColorAt,null) // existing solid slider default
            slider.forceActiveFocus()
            keyClick(Qt.Key_Right)
            compare(slider.value, 1)
            mouseClick(slider, 2, 13)
            compare(slider.value, -10)
            mouseClick(slider, 168, 13)
            compare(slider.value, 10)
            slider.LayoutMirroring.enabled = true
            try {
                verify(slider.mirrored)
                mouseClick(slider, 2, 13)
                compare(slider.value, 10)
                mouseClick(slider, 168, 13)
                compare(slider.value, -10)
                verify(slider.leadingLength >= 0 && slider.trailingLength >= 0)
            } finally { slider.LayoutMirroring.enabled = false }
        }
        function test_radial_hub_accessible_close_and_back() {
            const hub = findChild(radial, "radialHubAction")
            verify(hub !== null)
            compare(hub.Accessible.role, Accessible.Button)
            compare(hub.Accessible.name, radial.closeLabel)
            radial.activate(1)
            compare(hub.Accessible.name, radial.backLabel)
            hub.Accessible.pressAction()
            compare(radial.path.length, 0)
            compare(scene.dismissals, 0)
            hub.Accessible.pressAction()
            compare(scene.dismissals, 1)
        }
        function test_radial_skip_branch_back_and_stale_index() {
            radial.forceActiveFocus()
            keyClick(Qt.Key_Right)
            compare(radial.activeIndex, 1)
            keyClick(Qt.Key_Return)
            compare(radial.path.length, 1)
            compare(scene.radialChoice, "")
            keyClick(Qt.Key_Right)
            keyClick(Qt.Key_Return)
            compare(scene.radialChoice, "leaf")
            keyClick(Qt.Key_Escape)
            compare(radial.activeIndex, 1)
            keyClick(Qt.Key_Escape)
            compare(scene.dismissals, 1)
            const saved = radial.actions
            try {
                radial.actions = [{id:"replacement",label:"Replacement"}]
                compare(radial.activeIndex, -1)
                keyClick(Qt.Key_Return)
                compare(scene.radialChoice, "leaf")
            } finally { radial.actions = saved }
        }
        function test_shared_compact_field() {
            verify(compactField.implicitHeight >= compactField.targetHeight)
            verify(compactField.implicitWidth >= compactField.targetHeight)
            verify(compactField.rightPadding > compactField.leftPadding)
            verify(!regularField.compact)
            compare(regularField.leftPadding,regularField.theme.unit*3)
        }
        function test_action_list_checkmark_waits_for_model() {
            verify(list.focusAction("a"))
            const row = list.actionRows()[0]
            compare(row.checked, false)
            mouseClick(row)
            compare(actionSpy.count, 1)
            compare(row.checked, false, "model state must not change until the host publishes it")
        }
        function test_action_list_keyboard_skip_reveal_and_dispatch() {
            tryCompare(list, "naturalHeight", list.naturalHeight)
            verify(list.focusAction("a"))
            keyClick(Qt.Key_Down)
            const next=list.actionRows().find(x => x.actionId === "b")
            verify(next.activeFocus)
            compare(next.objectName,"hostActionB")
            keyClick(Qt.Key_End)
            verify(list.actionRows().find(x => x.actionId === "d").activeFocus)
            verify(list.contentItem.contentY > 0)
            keyClick(Qt.Key_Return)
            compare(actionSpy.count, 1)
            compare(actionSpy.signalArguments[0][0], "d")
        }
    }
}
