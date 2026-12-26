import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import qs.animations as Animations
import qs.components
import qs.services
import ".." as Launcher
import "../logic" as State
import "../../../services/domains" as Model
import Phenix.Style as UI

Rectangle {
    id: root

    required property Model.AudioDomain audioDomain
    required property Model.EnergyDomain energyDomain

    required property TreeView treeView
    required property bool isTreeNode
    required property bool expanded
    required property bool hasChildren
    required property int depth
    required property int row
    required property int column
    required property bool current

    required property Item resultSurface
    required property real sectionInset
    required property real indentStep
    required property int parentResultIndex
    property var controller: null
    property int rowHeight: 40
    readonly property string title: cell(0) || ""
    readonly property string subtitle: cell(1) || ""
    readonly property string iconName: cell(2) || ""
    readonly property var iconColor: cell(3) || undefined
    readonly property var switchState: cell(4)
    readonly property bool hasActions: !!cell(5)
    readonly property bool hasSwitchActions: !!cell(6)
    readonly property string defaultActionLabel: cell(7) || ""
    readonly property string key: cell(9) || ""
    readonly property bool lazy: !!cell(11)
    readonly property var control: cell(12) || null
    readonly property bool alwaysExpanded: !!cell(13)
    readonly property var labelMatches: cell(15) || []
    readonly property var subtitleMatches: cell(16) || []
    State.LauncherControlPresentation {
        id: inlineControl
        audio: root.audioDomain
        energy: root.energyDomain
        control: root.control
        fallbackChecked: root.switchState === true
        acceptsLegacyMute: true
        fallbackIcon: root.iconName
        fallbackTint: root.iconColor
    }

    readonly property bool hasSlider: inlineControl.isSlider
    readonly property real sliderValue: inlineControl.value
    readonly property var controlNodeId: inlineControl.audioNode?.id
    readonly property bool liveSwitchState: inlineControl.checked
    readonly property string effectiveIconName: inlineControl.icon
    readonly property var effectiveIconColor: inlineControl.tint

    readonly property bool active: root.controller && root.controller.activeNodeKey === root.key
    readonly property bool rowHovered: hoverHandler.hovered
    readonly property bool shortcutHintsActive: root.active || root.rowHovered
    readonly property var shortcutHints: {
        if (!root.controller || !root.controller.actions || typeof root.controller.actions.shortcutHintsForKey !== "function")
            return [];
        var revision = root.controller.actions.interactionRevision;
        return root.controller.actions.shortcutHintsForKey(root.key);
    }
    readonly property var inlineShortcutHints: (root.shortcutHints || []).filter(function(hint) {
        return hint && hint.position !== "slider-leading" && hint.position !== "slider-trailing";
    })
    readonly property string sliderDecreaseHint: inlineControl.enabled ? root.shortcutHintForId("decrease") : ""
    readonly property string sliderIncreaseHint: inlineControl.enabled ? root.shortcutHintForId("increase") : ""

    function shortcutHintForId(id) {
        var hints = root.shortcutHints || [];
        for (var i = 0; i < hints.length; i += 1) {
            if (hints[i] && hints[i].id === id)
                return hints[i].shortcut || "";
        }
        return "";
    }

    function pointHitsInlineControl(position) {
        if (root.hasSlider && sliderColumn.visible &&
                sliderColumn.contains(root.mapToItem(sliderColumn, position.x, position.y)))
            return true;
        if (switchControl.visible &&
                switchControl.contains(root.mapToItem(switchControl, position.x, position.y)))
            return true;
        return false;
    }

    HoverHandler {
        id: hoverHandler
    }
    readonly property real revealProgress: root.treeView && typeof root.treeView.rowRevealProgress === "function" ? root.treeView.rowRevealProgress(root.row) : 1
    readonly property real revealSlideOffset: -Config.spacing.sm * (1 - revealProgress)
    readonly property int depthInset: root.depth * root.indentStep
    // Spend the sibling gap before each row, not after the last row:
    // the bottom row then meets the same inset as the two sides.
    readonly property real rowPanelY: row > 0 ? Math.min(root.height, Config.spacing.itemStack * revealProgress) : 0
    readonly property real rowPanelHeight: Math.max(0, root.height - rowPanelY)
    readonly property real contentInsetY: Config.spacing.xxs
    property bool animateEntry: false
    property bool entryAnimationActive: false
    property bool entryReady: false

    function cell(column) {
        if (!root.treeView || !root.treeView.model)
            return null;
        if (root.row < 0 || root.row >= root.treeView.rows)
            return null;
        var idx = root.treeView.index(root.row, column);
        if (!idx.valid)
            return null;
        return root.treeView.model.data(idx, "display");
    }

    implicitHeight: root.rowHeight
    opacity: !entryAnimationActive || entryReady ? 1 : 0
    clip: true
    z: root.depth

    Component.onCompleted: {
        if (root.animateEntry && Config.behaviour.animation.enabled) {
            root.entryAnimationActive = true;
            Qt.callLater(function() { root.entryReady = true; });
        }
    }

    Animations.RevealBehavior on opacity {
    }

    onCurrentChanged: {
        if (root.current)
            root.controller?.navigation.noteTreeCurrent(root.parentResultIndex, root.treeView, root.row, root.key);
    }
    color: "transparent"
    border.width: 0

    UI.Surface {
        id: depthPanel
        objectName: "launcherTreeRowSurface"
        cornerOf: root.resultSurface
        inset: root.sectionInset + root.depthInset
        x: root.depthInset
        y: root.rowPanelY + root.revealSlideOffset
        width: Math.max(0, root.width - root.depthInset * 2)
        height: root.rowPanelHeight
        color: root.active ? Config.styling.selectionBackground : (root.depth % 2 === 0 ? Config.controlTones.control : Config.styling.bg4)
        border.color: root.active ? Config.styling.primaryAccent : Config.styling.bg5
        border.width: 1

        Animations.StateColorBehavior on color {
        }

        Animations.StateColorBehavior on border.color {
        }
    }

    Item {
        id: contentFrame
        x: depthPanel.x + Config.spacing.rowContentGap
        y: depthPanel.y
        width: Math.max(0, depthPanel.width - Config.spacing.rowContentGap - Config.spacing.rowInset)
        height: root.rowPanelHeight

        SemanticRow {
            anchors.fill: parent
            anchors.topMargin: root.contentInsetY
            anchors.bottomMargin: root.contentInsetY
            gapOverride: Config.spacing.inlineGap

            Item {
                implicitWidth: 12
                implicitHeight: 12
                Layout.alignment: Qt.AlignVCenter

                Icon {
                    anchors.fill: parent
                    visible: root.hasChildren
                    iconName: root.expanded ? "pan-down-symbolic" : "pan-end-symbolic"
                    color: Config.styling.text1

                    Animations.StateColorBehavior on color {
                    }
                }

                TapHandler {
                    onSingleTapped: {
                        if (!root.hasChildren)
                            return;
                        root.selectThisRow();
                        if (root.lazy && !root.expanded) {
                            if (root.controller)
                                root.controller.loadLazyChildren(root.key);
                        } else {
                            if (root.treeView && typeof root.treeView.toggleExpandedAnimated === "function")
                                root.treeView.toggleExpandedAnimated(root.row);
                            else
                                root.treeView.toggleExpanded(root.row);
                        }
                    }
                }
            }

            Icon {
                objectName: "launcherTreeRowIcon"
                visible: !!root.effectiveIconName && root.effectiveIconName !== "system-search"
                useBuiltInGlyph: root.cell(17) !== false
                iconName: root.effectiveIconName
                fallbackIconName: "system-search"
                color: root.effectiveIconColor
                implicitSize: 20
                Layout.preferredWidth: 20
                Layout.preferredHeight: 20
                Layout.alignment: Qt.AlignVCenter

                Animations.StateColorBehavior on color {
                }
            }

            SemanticColumn {
                group: SemanticColumn.TextPair
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignVCenter

                MarqueeLabel {
                    id: treeTitle
                    text: root.buildHighlightedText(root.title, root.labelMatches)
                    color: Config.styling.text0
                    font.pixelSize: 13
                    font.bold: false
                    textFormat: root.labelMatches.length > 0 ? Text.StyledText : Text.PlainText
                    hoverTarget: root
                    motionEnabled: Config.behaviour.animation.enabled
                    Layout.minimumWidth: 0
                    Layout.fillWidth: true

                    Launcher.ClippedTextTooltip {
                        label: treeTitle.labelItem
                        viewport: treeTitle
                        clipped: treeTitle.travel > 0
                        plainText: root.title
                    }
                }

                SemanticLabel {
                    role: SemanticLabel.Caption
                    id: treeSubtitle
                    text: root.buildHighlightedText(root.subtitle, root.subtitleMatches)
                    visible: !!root.subtitle
                    textFormat: root.subtitleMatches.length > 0 ? Text.StyledText : Text.PlainText
                    elide: Text.ElideRight
                    maximumLineCount: 1
                    Layout.fillWidth: true

                    Launcher.ClippedTextTooltip {
                        label: treeSubtitle
                        plainText: root.subtitle
                    }
                }
            }

            Row {
                objectName: "launcherTreeShortcutHints"
                visible: root.inlineShortcutHints.length > 0
                spacing: Config.spacing.xxs
                Layout.alignment: Qt.AlignVCenter
                Layout.preferredWidth: visible ? implicitWidth : 0

                Repeater {
                    model: root.inlineShortcutHints

                    ShortcutHint {
                        required property var modelData
                        text: modelData.shortcut || ""
                        active: root.shortcutHintsActive
                    }
                }
            }

            SemanticLabel {
                role: SemanticLabel.Supporting
                text: root.defaultActionLabel
                readonly property bool hintVisible: root.hasActions && text.length > 0 && !switchControl.visible && !sliderColumn.visible
                visible: hintVisible || opacity > 0
                opacity: hintVisible ? 1 : 0
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignRight
                Layout.preferredWidth: Math.min(92, implicitWidth)
                Layout.alignment: Qt.AlignVCenter

                Animations.RevealBehavior on opacity {
                }
            }

            DashboardToggleSwitch {
                id: switchControl
                visible: root.hasSwitchActions && !root.hasSlider
                checked: root.liveSwitchState
                focusPolicy: Qt.NoFocus
                Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
                onToggled: {
                    if (!root.controller)
                        return;
                    root.selectThisRow();
                    root.controller.actions.toggleByKey(root.key);
                }
            }

            SemanticRow {
                id: sliderColumn
                visible: root.hasSlider
                Layout.alignment: Qt.AlignCenter
                Layout.preferredWidth: Math.min(190, Math.round(contentFrame.width * 0.52))

                ShortcutHint {
                    objectName: "launcherTreeSliderDecreaseHint"
                    text: root.sliderDecreaseHint
                    active: root.shortcutHintsActive
                    Layout.alignment: Qt.AlignVCenter
                }

                AudioLevelSlider {
                    id: sliderControl
                    visible: !root.control || root.control.target !== "power-profile"
                    sliderObjectName: "launcherTreeSliderTrack"
                    from: root.control ? root.control.from || 0 : 0
                    to: root.control ? root.control.to || 100 : 100
                    stepSize: root.control ? root.control.step || 1 : 1
                    value: root.sliderValue
                    valueText: Math.round(root.sliderValue) + "%"
                    showIcon: false
                    muted: !!inlineControl.audioNode?.audio?.muted
                    accentColor: inlineControl.sliderTint
                    valueTextWidth: 34
                    iconSize: 18
                    enabled: inlineControl.enabled
                    sliderFocusPolicy: Qt.NoFocus
                    Layout.fillWidth: true
                    onValueModified: function(value) {
                        if (!root.controller)
                            return;
                        root.selectThisRow();
                        root.controller.actions.setControlByKey(root.key, value);
                    }
                }

                PowerProfileSlider {
                    visible: inlineControl.isPower
                    value: root.sliderValue
                    sliderFocusPolicy: Qt.NoFocus
                    sliderObjectName: "launcherTreePowerTrack"
                    onValueModified: function(value) {
                        if (!root.controller)
                            return;
                        root.selectThisRow();
                        root.controller.actions.setControlByKey(root.key, value);
                    }
                    Layout.fillWidth: true
                }

                ShortcutHint {
                    objectName: "launcherTreeSliderIncreaseHint"
                    text: root.sliderIncreaseHint
                    active: root.shortcutHintsActive
                    Layout.alignment: Qt.AlignVCenter
                }
            }

        }
    }

    function buildHighlightedText(text, matches) {
        if (!matches || matches.length === 0 || !text)
            return text || "";
        function escapeHtml(s) {
            return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
        }
        var sorted = matches.slice().sort(function(a, b) { return a.start - b.start; });
        var merged = [];
        for (var i = 0; i < sorted.length; i++) {
            var r = sorted[i];
            if (r.start >= text.length) break;
            if (r.end <= 0) continue;
            if (!merged.length) {
                merged.push({ start: Math.max(0, r.start), end: Math.min(text.length, r.end) });
            } else {
                var last = merged[merged.length - 1];
                var s = Math.max(0, r.start);
                var e = Math.min(text.length, r.end);
                if (s <= last.end) {
                    last.end = Math.max(last.end, e);
                } else {
                    merged.push({ start: s, end: e });
                }
            }
        }
        var result = "";
        var pos = 0;
        for (var i = 0; i < merged.length; i++) {
            var r = merged[i];
            if (r.start > pos)
                result += escapeHtml(text.substring(pos, r.start));
            result += "<font color=\"" + String(Config.colors.blue) + "\">" + escapeHtml(text.substring(r.start, r.end)) + "</font>";
            pos = r.end;
        }
        if (pos < text.length)
            result += escapeHtml(text.substring(pos));
        return result;
    }

    function selectThisRow() {
        if (!root.treeView || !root.treeView.selectionModel || root.row < 0 || root.row >= root.treeView.rows)
            return;
        var idx = root.treeView.index(root.row, 0);
        if (!idx.valid || !root.controller?.navigation.noteTreeCurrent(root.parentResultIndex, root.treeView, root.row, root.key))
            return;
        root.treeView.selectionModel.setCurrentIndex(idx, ItemSelectionModel.SelectCurrent);
    }

    TapHandler {
        enabled: root.controller?.navigation.canSelectTreeRow(root.parentResultIndex, root.key) === true
        onSingleTapped: function(eventPoint) {
            if (root.pointHitsInlineControl(eventPoint.position))
                return;
            root.selectThisRow();
        }
        onDoubleTapped: function(eventPoint) {
            if (root.pointHitsInlineControl(eventPoint.position))
                return;
            if (root.controller) {
                root.selectThisRow();
                root.controller.actions.activateByKey(root.key, false);
            }
        }
    }
}
