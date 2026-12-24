import QtQuick
import QtTest
import Phenix.Style as Style
import "../Phenix/Style/Paint.js" as Paint

TestCase {
    name: "ActionAffordance"

    Style.CatppuccinTones { id: tones }

    function test_treatment_data() {
        return ["latte", "frappe", "macchiato", "mocha"].reduce((rows, flavor) => rows.concat([
            {tag: flavor + "-card-neutral", flavor, surface: "card", tint: "text", tonal: false},
            {tag: flavor + "-control-accent", flavor, surface: "control", tint: "accent", tonal: true},
            {tag: flavor + "-window-danger", flavor, surface: "window", tint: "danger", tonal: false},
            {tag: flavor + "-low-contrast-accent", flavor, surface: "control", tint: "control", tonal: true}
        ]), []);
    }

    function test_treatment(data) {
        tones.flavor = data.flavor;
        const surface = tones[data.surface];
        const tint = data.tint === "danger" ? tones.resolveAccent("danger") : tones[data.tint];
        const outline = tones.actionOutline(surface, tint);
        verify(Paint.contrast(outline, surface) >= 3, "outline must be visible against its surface");

        const fill = tones.actionFill(surface, tint, data.tonal);
        if (!data.tonal)
            compare(fill, surface);
        else if (tint !== surface)
            verify(fill !== surface);
        for (const flags of [[false, false], [true, false], [false, true]]) {
            const painted = tones.controlPaint(fill, false, flags[0], flags[1], true, true);
            verify(Paint.contrast(tones.actionInk(tones.text, painted), painted) >= 4.5,
                "text stays readable at rest, hover and press");
        }
    }
}
