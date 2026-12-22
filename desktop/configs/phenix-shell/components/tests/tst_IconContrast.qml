import QtQuick
import QtTest
import "components"

Rectangle {
    id: scene
    width: 120
    height: 150
    color: "#313244"
    Icon { id: symbolic; x: 6; y: 6; width: 32; height: 32; implicitSize: 32; iconName: "sample-symbolic" }
    Icon { id: state; x: 44; y: 6; width: 32; height: 32; implicitSize: 32; iconName: "sample-symbolic"; color: "#a6e3a1" }
    Icon { id: app; x: 82; y: 6; width: 32; height: 32; implicitSize: 32; source: Qt.resolvedUrl("art.svg") }

    Icon {
        id: wide
        x: 6; y: 54; width: 100; height: 44
        implicitSize: 20
        iconName: "sample-symbolic"
    }

    Icon {
        id: meter
        x: 6; y: 112; width: 24; height: 24
        color: "#a6e3a1"
        iconName: "network-wireless-signal-none-symbolic"
    }
    Icon {
        id: registryIcon
        x: 44; y: 112; width: 24; height: 24
        iconName: "bluetooth-disabled"
    }
    Icon {
        id: normalIcon
        visible: false
        iconName: "sample"
    }

    TestCase {
        name: "IconContrast"
        when: windowShown
        function test_sharedSystemGlyphsAndExternalOverride() {
            const pairs = [
                ["bluetooth-disabled", "bluetooth-disabled-symbolic", "bluetooth-off"],
                ["bluetooth-paired", "bluetooth-symbolic", "bluetooth"],
                ["audio-volume-muted-symbolic", "audio-volume-off-symbolic", "volume-off"],
                ["notifications-symbolic", "preferences-system-notifications-symbolic", "bell"],
                ["phenix-battery-charge", "phenix-battery-charge", "battery-charge"],
                ["network-wired-symbolic", "network-wired-symbolic", "ethernet"],
                ["utilities-system-monitor-symbolic", "utilities-system-monitor-symbolic", "stats"],
                ["view-grid-symbolic", "view-grid-symbolic", "grid"],
                ["dialog-warning-symbolic", "dialog-warning-symbolic", "warning"]
            ];
            for (const [first, second, asset] of pairs) {
                registryIcon.iconName = first;
                const src = String(registryIcon.resolvedSource);
                verify(src.endsWith("/assets/status/" + asset + ".svg"));
                registryIcon.iconName = second;
                compare(String(registryIcon.resolvedSource), src);
            }
            registryIcon.iconName = "bluetooth";
            registryIcon.useBuiltInGlyph = false;
            compare(registryIcon.builtInAsset, "");
            verify(String(registryIcon.resolvedSource).endsWith("/art.svg"));
            registryIcon.useBuiltInGlyph = true;
            registryIcon.iconName = "network-wireless";
            compare(registryIcon.wifiSignalLevel, -1);
            registryIcon.iconName = "network-wireless-disabled-symbolic";
            compare(registryIcon.builtInAsset, "wifi-off");
            registryIcon.iconName = "network-wireless-offline-symbolic";
            compare(registryIcon.builtInAsset, "wifi-offline");
        }

        function test_normalIconsPreferTintedSymbolicVariant() {
            normalIcon.iconName = "sample";
            normalIcon.fallbackIconName = "dialog-warning";
            normalIcon.useBuiltInGlyph = true;
            normalIcon.color = undefined;
            compare(normalIcon.themeIconName, "sample-symbolic");
            verify(normalIcon.monochrome);
            verify(normalIcon.tinted);

            normalIcon.useBuiltInGlyph = false;
            compare(normalIcon.themeIconName, "sample");
            verify(!normalIcon.monochrome);
            verify(!normalIcon.tinted);

            normalIcon.useBuiltInGlyph = true;
            normalIcon.iconName = "phenix-canvas";
            compare(normalIcon.themeIconName, "phenix-canvas");
            verify(!normalIcon.monochrome);
            verify(!normalIcon.tinted);

            normalIcon.iconName = "";
            normalIcon.fallbackIconName = "sample";
            compare(normalIcon.themeIconName, "");
            compare(normalIcon.themeFallbackIconName, "sample-symbolic");
            verify(normalIcon.monochrome);
            verify(normalIcon.tinted);
        }

        function test_strength_keeps_the_same_silhouette_and_brightens_only_one_part() {
            const names = ["none", "weak", "ok", "good", "excellent"];
            // Full-strength center sample, ordered dot, inside arc, middle and outer.
            const rows = [18, 12, 8, 4];
            for (const size of [24, 16]) {
                meter.width = size;
                meter.height = size;
                const sample = row => [Math.floor(size / 2), Math.floor(size * (row + 0.5) / 24)];
                const all = [];
                for (let i = 0; i < names.length; ++i) {
                    meter.iconName = "network-wireless-signal-" + names[i] + "-symbolic";
                    compare(meter.wifiSignalLevel, i);
                    wait(35);
                    const rendered = grabImage(meter);
                    all.push(rows.map(row => {
                        const [x, y] = sample(row);
                        return rendered.pixel(x, y).g;
                    }));
                }
                for (let j = 0; j < rows.length; ++j) {
                    verify(all[0][j] > Qt.color(scene.color).g + 0.08, "Unfilled segment disappeared at " + size + " px");
                    verify(all[4][j] > all[0][j] + 0.08, "Dim and bright segments look the same at " + size + " px");
                    for (let i = 0; i < names.length; ++i)
                        compare(all[i][j], i > j ? all[4][j] : all[0][j]);
                }
            }
        }

        function test_wideButtonKeepsSquareGlyph() {
            wait(100);
            const rendered = grabImage(wide);
            let minX = rendered.width, maxX = -1, minY = rendered.height, maxY = -1;
            for (let y = 0; y < rendered.height; ++y) {
                for (let x = 0; x < rendered.width; ++x) {
                    if (rendered.pixel(x, y) !== Qt.color("#a6adc8")) continue;
                    minX = Math.min(minX, x); maxX = Math.max(maxX, x);
                    minY = Math.min(minY, y); maxY = Math.max(maxY, y);
                }
            }
            verify(maxX > minX && maxY > minY);
            verify(Math.abs((maxX - minX) - (maxY - minY)) <= 1);
            verify(Math.abs(minX + maxX - rendered.width + 1) <= 1);
        }

        function test_symbolicStateAndArtwork() {
            wait(100);
            compare(grabImage(symbolic).pixel(10, 10), Qt.color("#a6adc8"));
            compare(grabImage(state).pixel(10, 10), Qt.color("#a6e3a1"));
            state.color = "#f9e2af";
            wait(40);
            compare(grabImage(state).pixel(10, 10), Qt.color("#f9e2af"));
            compare(grabImage(app).pixel(10, 10), Qt.color("#121212"));
            compare(grabImage(app).pixel(22, 10), Qt.color("#663399"));
        }
    }
}
