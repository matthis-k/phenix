import QtQuick
import QtTest
import ".." as Canvas
import "../SettingsSpacing.js" as Gaps

Item {
    width:320
    height:180

    Canvas.CanvasSettingField {
        id:value
        x:16; y:16
        width:implicitWidth
        height:implicitHeight
        surface:"#eef0f6";outline:"#81838c";focusOutline:"#315ec9"
        foreground:"#262632";muted:"#555567"
        widthSample:"100.00"
        unit:"%"
        text:"97.125"
    }

    Canvas.CanvasSettingField {
        id:hex
        x:16; y:82
        width:implicitWidth
        height:implicitHeight
        surface:"#eef0f6";outline:"#81838c";focusOutline:"#315ec9"
        foreground:"#262632";muted:"#555567"
        widthSample:"#WWWWWW"
        maximumLength:7
        text:"#cdd6f4"
    }

    TestCase {
        name:"CanvasSettingField"
        when:windowShown

        function test_visualDensity() {
            verify(Gaps.related < Gaps.inline)
            verify(Gaps.inline < Gaps.setting)
            verify(Gaps.setting < Gaps.section)
            compare(value.height, 48)
            verify(value.background.height < value.height)
            verify(value.background.height >= 28)
            verify(value.contentWidth <= value.width - value.leftPadding - value.rightPadding)
        }

        function test_hexFitsEveryDigit() {
            const widthBefore=hex.width
            for(const candidate of ["#cdd6f4","#ABCDEF","#888888","#bbbbbb"]){
                hex.text=candidate
                verify(hex.contentWidth <= hex.width-hex.leftPadding-hex.rightPadding, candidate)
                compare(hex.text.length,7)
                compare(hex.width,widthBefore)
            }
        }

        function test_touchAreaAndStableWidth() {
            const widthBefore = value.width
            // The input can be focused below the visible rectangle.
            mouseClick(value, value.width/2, value.height-2)
            verify(value.activeFocus)
            value.text = "0"
            compare(value.width, widthBefore)
            value.text = "97.125"
        }
    }
}
