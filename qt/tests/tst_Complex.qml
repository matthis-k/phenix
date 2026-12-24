import QtQuick
import QtQuick.Controls
import QtTest
import Phenix.Hints
import Phenix.Style as Style
import "../examples"

Item {
    width: 1100
    height: 680
    ComplexGallery { id: gallery }
    Component {
        id: cornerFixture
        Style.Surface {
            id: parentSurface
            width: 140
            height: 100
            topLeftRadius: 20
            topRightRadius: 12
            bottomRightRadius: 8
            bottomLeftRadius: 0
            tones: Style.CatppuccinTones { flavor: "latte" }
            readonly property alias insetControl: childSurface
            readonly property alias wrapper: offsetWrapper
            Item {
                id: offsetWrapper
                anchors.fill: parent
                anchors.margins: 4
                Style.Surface {
                    id: childSurface
                    anchors.fill: parent
                    inset: 4
                }
            }
        }
    }

    Component { id: scrollingFixture; ScrollLayers {} }
    TestCase {
        name: "ComplexLayouts"
        when: windowShown
        function init() {
            gallery.width = 1100;
            gallery.terminal = true;
            gallery.grid.button(7).visible = true;
            gallery.tabBar.currentIndex = 0;
            Style.PhenixConfig.baseRadius = 20;
            Style.PhenixConfig.flavor = "mocha";
            Style.PhenixConfig.spacingUnit = 4;
            wait(25);
        }

        function test_contoursThroughTransparentWrappers() {
            tryCompare(gallery.rings, "radius", 20);
            tryVerify(() => gallery.rings.layers.length === 5);
            let outer = gallery.rings;
            for (let i = 0; i < 5; i++) {
                const child = gallery.rings.layers[i];
                const expected = Math.max(0, 20 - 4 * (i + 1));
                compare(child.paintRadii, [expected, expected, expected, expected]);
                const offset = child.mapToItem(outer, 0, 0);
                compare(offset.x, 4);
                compare(offset.y, 4);
                if (expected > 0) {
                    compare(child.topLeftRadius + offset.x, outer.topLeftRadius);
                    compare(child.topLeftRadius + offset.y, outer.topLeftRadius);
                }
                outer = child;
            }
        }

        function test_scopedPaletteAndMixedSidebar() {
            const status = findChild(gallery.art, "statusBackground");
            const marker = findChild(gallery.art, "statusMarker");
            const first = gallery.tabBar.itemAt(0).background;
            const last = gallery.tabBar.itemAt(2).background;
            const scan = findChild(gallery.dockButtons, "scan");
            compare(status.radius, 0);
            compare(marker.radius, 0);
            compare(gallery.sidebar.radius, 0);
            compare(first.paintRadii, [20, 0, 0, 0]);
            compare(last.paintRadii, [0, 20, 0, 0]);
            compare(gallery.dockPane.paintRadii, [0, 0, 20, 20]);
            compare(scan.background.topLeftRadius, Math.min(20, scan.height / 2));
            compare(scan.background.topRightRadius, 0);
            compare(gallery.scopedSlider.background.children[0].children[0].color, "#8839ef");
            mouseClick(gallery.tabBar.itemAt(1));
            compare(gallery.tabBar.currentIndex, 1);
            gallery.terminal = false;
            compare(status.radius, 20);
            compare(marker.radius, 1.5);
            compare(gallery.sidebar.radius, 0);
            compare(gallery.dockPane.topLeftRadius, 0);
            Style.PhenixConfig.flavor = "latte";
            compare(gallery.scopedSlider.background.children[0].children[0].color, "#cba6f7");
        }

        function test_responsiveGridAndHiddenHole() {
            const grid = gallery.grid;
            tryCompare(grid, "columns", 6);
            tryCompare(grid.button(0).background, "topRightRadius", 0);
            const corner = grid.button(0).background.topLeftRadius;
            verify(corner > 0);
            compare(grid.button(5).background.topRightRadius, corner);
            compare(grid.button(17).background.bottomRightRadius, corner);
            gallery.width = 865;
            tryCompare(grid, "columns", 3);
            tryCompare(grid.button(2).background, "topRightRadius", corner);
            compare(grid.button(5).background.topRightRadius, 0);
            grid.button(7).visible = false;
            tryCompare(grid.button(0).background, "topRightRadius", corner);
            grid.button(7).visible = true;
            tryCompare(grid.button(0).background, "topRightRadius", 0);
            grid.button(4).forceActiveFocus(Qt.TabFocusReason);
            tryCompare(grid.button(4), "visualFocus", true);
            keyClick(Qt.Key_Space);
            verify(grid.button(4).checked);
            compare(grid.button(4).background.paintRadii, [0,0,0,0]);
        }

        function test_cornerModesAndAsymmetry() {
            const parentSurface = createTemporaryObject(cornerFixture, gallery.art);
            verify(parentSurface);
            const child = parentSurface.insetControl;
            tryCompare(child, "topLeftRadius", 12);
            compare(child.paintRadii, [12,4,0,0]);
            child.uniform = true;
            compare(child.paintRadii, [12,12,12,12]);
            child.exteriorSeams = [false, true, true, false];
            compare(child.paintRadii, [12,0,0,12]);
            child.exteriorSeams = null;
            child.uniform = false;
            parentSurface.wrapper.anchors.leftMargin = 6;
            tryCompare(child, "cornerOf", null);
            compare(child.paintRadii, [20,20,20,20]);
            compare(child.tones, parentSurface.tones);
            parentSurface.wrapper.anchors.leftMargin = 4;
            tryCompare(child, "topLeftRadius", 12);
            parentSurface.wrapper.rotation = 3;
            tryCompare(child, "cornerOf", null);
            compare(child.tones, parentSurface.tones);
        }

        function test_resizeReplay() {
            const grid = gallery.grid;
            const widths = [1100, 900, 872, 1112, 1024, 850, 1170, 866, 1076, 875, 1150, 891];
            for (const width of widths) {
                gallery.width = width;
                const columns = width < 945 ? 3 : 6;
                tryCompare(grid, "columns", columns);
                tryCompare(grid.button(columns - 1).background, "topRightRadius", 16);
                compare(grid.button(0).background.topRightRadius, 0);
                compare(grid.button(17).background.bottomRightRadius, 16);
            }
        }

        function test_scrollingCardsAndLocalInput() {
            const feed = createTemporaryObject(scrollingFixture, gallery.art, {x: 40, y: 120, z: 10});
            verify(feed);
            const first = feed.delegates.itemAt(0);
            const third = feed.delegates.itemAt(2);
            const fourth = feed.delegates.itemAt(3);
            verify(feed.clip);
            compare(third.inner.paintRadii, [12,12,12,12]);
            compare(third.inner.tones.text, "#4c4f69");
            compare(fourth.inner.tones.text, "#cdd6f4");
            feed.contentY = 232;
            wait(25);
            mouseClick(third.action);
            compare(third.clicks, 1);
            compare(first.clicks, 0);
            compare(fourth.clicks, 0);
            feed.width = 300;
            tryCompare(third.inner, "width", 284);
            compare(third.inner.paintRadii, [12,12,12,12]);
            feed.contentY = 0;
            wait(25);
            mouseClick(first.action);
            compare(first.clicks, 1);
            compare(third.clicks, 1);
        }

        function test_nestedSpacingIsolation() {
            compare(gallery.quietSpacing.spacing, 16);
            compare(gallery.innerSpacing.spacing, 8);
            compare(gallery.explicitSpacing.spacing, 12);
            Style.PhenixConfig.spacingUnit = 6;
            compare(gallery.quietSpacing.spacing, 24);
            compare(gallery.innerSpacing.spacing, 12);
            compare(gallery.explicitSpacing.spacing, 12);
        }
    }
}
