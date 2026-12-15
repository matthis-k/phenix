import QtQml

QtObject {
    property int unit: 4
    property string density: "standard"
    readonly property bool compact: density === "compact"
    readonly property bool roomy: density === "roomy"
    readonly property int xxs: unit        // 4px - tight inline
    readonly property int xs: unit * 2     // 8px - default padding
    readonly property int sm: unit * 3     // 12px - medium component gap
    readonly property int md: unit * 4     // 16px - standard section
    readonly property int lg: unit * 6     // 24px - large section break
    readonly property int xl: unit * 8     // 32px - panel margin
    readonly property int xxl: unit * 12   // 48px - page-level gap
    readonly property int xxxl: unit * 16  // 64px - layout boundary

    // Choose by relationship: paired text < inline controls < sections.
    readonly property int textPair: xxs
    readonly property int inlineGap: compact ? xxs : roomy ? sm : xs
    readonly property int rowInset: inlineGap
    readonly property int rowContentGap: inlineGap + unit
    readonly property int itemStack: xxs
    readonly property int sectionInset: inlineGap
    readonly property int sectionContent: inlineGap
    readonly property int sectionGap: compact ? sm : roomy ? lg : md
    readonly property int panelInset: sectionGap
    readonly property int launcherInset: rowContentGap
    readonly property int statusGroup: xxs

    // Sibling relationships, not an arbitrary depth in the QML tree.
    function gap(role) {
        switch (role) {
        case "flush": return 0;
        case "pair": return textPair;
        case "items": return itemStack;
        case "actions": return rowContentGap;
        case "sections": return sectionGap;
        case "spacious": return sm;
        case "controls": return inlineGap;
        default: return sectionContent;
        }
    }

    function pageInset(tightViewport) { return tightViewport ? launcherInset : panelInset; }
    // A dock has a fixed width. Roomy density should add breathing room
    // vertically, not spend the text budget of the two-column tiles.
    function pageHorizontalInset(verticalInset) { return Math.min(verticalInset, md); }
    function pageGap(tightViewport) { return tightViewport ? inlineGap : sectionGap; }
    function tileInset(tightViewport) { return tightViewport ? textPair : Math.min(rowInset, xs); }
    readonly property int sliderNaturalLength: unit * 40
    readonly property int sliderMaximumLength: unit * 56

    function sliderBodyHeight(hitHeight) { return Math.max(unit, hitHeight - unit); }

    // Compact adaptation of the Material 3 switch: a 32 px track is
    // 52 px wide. Keep that 20 px of travel at smaller shell sizes.
    function switchTrackHeight(hitHeight) { return Math.max(unit, hitHeight - unit); }
    function switchTrackWidth(trackHeight) { return trackHeight + unit * 5; }
    function switchThumbSize(trackHeight, checked) {
        // Quantize the inset, not the thumb: odd leftover pixels would put
        // the square thumb one pixel closer to one edge at native scale.
        const inset = Math.min(checked ? unit / 2 : Math.round(trackHeight * 0.25),
                               Math.max(0, (trackHeight - 1) / 2));
        return trackHeight - 2 * inset;
    }
    function switchThumbCenter(trackWidth, trackHeight, position) {
        const half = Math.min(trackWidth, trackHeight) / 2;
        return half + position * (trackWidth - 2 * half);
    }

    function tileHeight(hitHeight, tightViewport) { return hitHeight + (tightViewport ? md : lg); }
}
