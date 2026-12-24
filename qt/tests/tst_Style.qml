import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtTest
import Phenix.Hints
import Phenix.Style as Style

Item {
    id: scene
    width: 640
    height: 480
    GridLayout {
        id: grid
        columns: 3
        uniformCellWidths: true
        uniformCellHeights: true
        rowSpacing: 0
        columnSpacing: 0
        PhenixHints.grouping: PhenixHints.Joined
        Repeater {
            model: 9
            Button {
                required property int index
                text: String(index + 1)
                Layout.fillWidth: true
                Layout.fillHeight: true
                checkable: true
            }
        }
        function button(index) { return children.filter(child => child.phenixGroupMember)[index]; }
    }
    Button { id: plain; x: 230; text: "Plain"; checkable: true }
    Button { id: hinted; x: 310; text: "Mauve"; PhenixHints.accent: "mauve" }
    Button { id: manual; x: 420; text: "Native override"; background: Rectangle { color: "red" } }
    Slider { id: slider; x: 230; y: 80; from: 0; to: 10; stepSize: 1; value: 5; PhenixHints.accent: "teal" }
    Switch { id: toggle; x: 230; y: 125; text: "Switch" }
    Style.Surface {
        id: enclosing
        x: 230; y: 200; width: 130; height: 70
        contentInset: 4
        Item {
            anchors.fill: parent
            anchors.margins: enclosing.contentInset
            Button { id: nested; text: "Nested"; anchors.fill: parent }
        }
    }
    Style.Surface {
        width: 150; height: 80; x: 230; y: 290; contentInset: 16
        Button { id: interior; x: 16; y: 8; text: "Interior" }
    }
    Style.SpaceColumn {
        id: outer
        x: 400; y: 220
        Style.SpaceColumn {
            id: inner
            Style.SpaceColumn { id: deeper }
        }
    }
    CheckBox { id: fallbackCheckBox; x: 400; y: 145; text: "Basic fallback" }
    Style.CatppuccinTones { id: mapped }
    Style.Tones { id: custom; paletteColors: ({ iris: "#9966cc", broken: "not a colour" }) }
    Style.Surface { id: semantic; x: 400; y: 300; width: 90; height: 40; accentName: "mauve"; fillRole: "accent" }

    TestCase {
        name: "PhenixStyle"
        when: windowShown
        function init() {
            Style.PhenixConfig.flavor = "mocha";
            Style.PhenixConfig.baseRadius = 12;
            Style.PhenixConfig.spacingUnit = 4;
            hinted.PhenixHints.radius = -1;
            grid.PhenixHints.grouping = PhenixHints.Joined;
            grid.columns = 3;
            grid.columnSpacing = 0;
            grid.rowSpacing = 0;
            grid.layoutDirection = Qt.LeftToRight;
            grid.button(4).visible = true;
        }

        function test_defaultStyleAndOverrides() {
            compare(plain.background.color, "#313244");
            compare(plain.background.radius, 12);
            compare(plain.leftPadding, 12);
            compare(hinted.background.color, "#cba6f7");
            compare(semantic.stateAccent, "#cba6f7");
            compare(manual.background.color, "#ff0000");
            hinted.PhenixHints.radius = 0;
            compare(hinted.background.topLeftRadius, 0);
            Style.PhenixConfig.spacingUnit = 8;
            compare(plain.leftPadding, 24);
        }
        function test_joinedGrid() {
            const expected = [[12,0,0,0], [0,0,0,0], [0,12,0,0],
                              [0,0,0,0], [0,0,0,0], [0,0,0,0],
                              [0,0,0,12], [0,0,0,0], [0,0,12,0]];
            tryCompare(grid.button(0).background, "topRightRadius", 0);
            for (let i = 0; i < 9; i++)
                compare(grid.button(i).background.paintRadii, expected[i]);
            const center = grid.button(4);
            mouseMove(center, center.width / 2, center.height / 2);
            tryCompare(center, "hovered", true);
            compare(center.background.paintRadii, expected[4]);
            const checked = center.checked;
            mouseClick(center);
            compare(center.checked, !checked);
            compare(grid.button(0).checked, false);
            grid.layoutDirection = Qt.RightToLeft;
            tryCompare(grid.button(0).background, "topRightRadius", 12);
            compare(grid.button(0).background.topLeftRadius, 0);
        }
        function test_groupRulesAndSquareTheme() {
            grid.PhenixHints.grouping = PhenixHints.Auto;
            grid.columnSpacing = 2;
            grid.rowSpacing = 2;
            tryCompare(grid.button(0).background, "topRightRadius", 0);
            grid.columnSpacing = 4;
            tryCompare(grid.button(0).background, "topRightRadius", 12);
            grid.columnSpacing = 0;
            grid.rowSpacing = 0;
            grid.button(4).visible = false;
            tryCompare(grid.button(0).background, "topRightRadius", 12);
            grid.button(4).visible = true;
            grid.PhenixHints.grouping = PhenixHints.Separate;
            compare(grid.button(0).background.topRightRadius, 12);
            Style.PhenixConfig.baseRadius = 0;
            compare(grid.button(0).background.paintRadii, [0,0,0,0]);
        }
        function test_joinedRowAndColumn() {
            grid.columns = 9;
            tryCompare(grid.button(0).background, "bottomLeftRadius", 12);
            compare(grid.button(0).background.paintRadii, [12,0,0,12]);
            compare(grid.button(8).background.paintRadii, [0,12,12,0]);
            compare(grid.button(4).background.paintRadii, [0,0,0,0]);
            grid.columns = 1;
            tryCompare(grid.button(0).background, "topRightRadius", 12);
            compare(grid.button(0).background.paintRadii, [12,12,0,0]);
            compare(grid.button(8).background.paintRadii, [0,0,12,12]);
            compare(grid.button(4).background.paintRadii, [0,0,0,0]);
        }
        function test_paletteSwapAndFallback() {
            Style.PhenixConfig.flavor = "latte";
            compare(hinted.background.color, "#8839ef");
            compare(semantic.stateAccent, "#8839ef");
            compare(Qt.colorEqual(custom.resolveAccent("iris"), "#9966cc"), true);
            ignoreWarning(/Phenix: missing or invalid palette accent \(broken/);
            compare(custom.resolveAccent("broken"), custom.accent);
            compare(custom.resolveAccent("broken"), custom.accent);
            ignoreWarning(/Phenix: missing or invalid palette accent \(secondary/);
            compare(custom.resolveAccent("secondary", "#123456"), "#123456");
            custom.accentRoles = ({ primary: "iris" });
            compare(custom.resolveAccent("primary"), "#9966cc");
        }
        function test_openEndedPaletteAndBodyFallback() {
            mapped.customPalette = { ink: "#dde0f1", iris: "#9966cc", paper: "#111827" };
            mapped.toneRoles = { text: "ink", card: "paper", accent: "iris" };
            mapped.roleOverrides = { primary: "iris" };
            compare(mapped.text, "#dde0f1");
            compare(mapped.card, "#111827");
            compare(mapped.resolveAccent("primary"), "#9966cc");
            ignoreWarning(/Phenix: missing or invalid palette accent \(mauve/);
            compare(mapped.resolveAccent("mauve"), mapped.accent);
            ignoreWarning(/Phenix: missing or invalid palette tone \(card/);
            mapped.toneRoles = { card: "absent", text: "ink", accent: "iris" };
            compare(mapped.card, "#1e1e2e");
        }
        function test_switchProportionsAndNativeState() {
            const track = toggle.indicator;
            const thumb = findChild(track, "switchThumb");
            toggle.checked = false;
            compare(track.width, 44);
            compare(track.height, 24);
            compare(thumb.width, 12);
            const leftCenter = thumb.x + thumb.width / 2;
            mouseClick(toggle);
            verify(toggle.checked);
            compare(thumb.width, 20);
            compare(thumb.x + thumb.width / 2 - leftCenter, 20);
            toggle.PhenixHints.radius = 0;
            compare(track.radius, 0);
            compare(thumb.radius, 0);
            toggle.PhenixHints.radius = -1;
        }
        function test_nativeInput() {
            verify(toggle.indicator !== null);
            mouseClick(fallbackCheckBox);
            compare(fallbackCheckBox.checked, true);
            const checked = toggle.checked;
            mouseClick(toggle);
            compare(toggle.checked, !checked);
            slider.forceActiveFocus(Qt.TabFocusReason);
            slider.value = 5;
            keyClick(Qt.Key_Right);
            compare(slider.value, 6);
            mouseClick(slider, slider.width * 0.8, slider.height / 2);
            verify(slider.value >= 7);
            plain.forceActiveFocus(Qt.TabFocusReason);
            const previous = plain.checked;
            keyClick(Qt.Key_Space);
            compare(plain.checked, !previous);
            verify(plain.visualFocus);
        }
        function test_spacingAndConcentricity() {
            compare(outer.spacing, 16);
            compare(inner.spacing, 8);
            compare(deeper.spacing, 4);
            compare(nested.background.topLeftRadius, 8);
            compare(interior.background.topLeftRadius, 12);
            nested.PhenixHints.radius = 4;
            compare(nested.background.topLeftRadius, 4);
            nested.PhenixHints.radius = -1;
            inner.spacing = 12;
            Style.PhenixConfig.spacingUnit = 8;
            compare(outer.spacing, 32);
            compare(inner.spacing, 12);
            compare(deeper.spacing, 8);
        }
    }
}
