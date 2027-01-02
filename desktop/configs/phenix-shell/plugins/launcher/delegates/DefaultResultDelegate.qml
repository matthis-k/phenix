import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import Quickshell
import Qt.labs.qmlmodels
import qs.animations as Animations
import qs.components
import qs.services
import ".." as Launcher
import "../logic" as State
import "../../../services/domains" as Model
import Phenix.Style as UI

UI.Surface {
    id: root

    // DesktopActionsBackend.extensions, the owners of inline controls.
    required property var extensions

    property var result: ({ actions: [], children: [] })
    property bool selected: false
    property int iconSize: 32
    property bool showSubtitle: true
    property bool showActionHint: true
    property bool showEvidence: false
    property var controller: null
    property int resultIndex: -1
    property alias treeView: childTreeView
    readonly property int switchActionButtonWidth: 40
    property int treeRowHeight: 44
    State.LauncherControlPresentation {
        id: inlineControl
        extensions: root.extensions
        control: root.result?.control
        fallbackChecked: root.result?.switchState === true
        fallbackIcon: root.liveIcon
        fallbackTint: root.liveIconColor
    }

    readonly property bool hasSlider: inlineControl.isSlider
    readonly property real sliderValue: inlineControl.value
    readonly property var controlNodeId: inlineControl.state?.nodeId
    readonly property bool liveSwitchState: inlineControl.checked
    readonly property string effectiveIconName: inlineControl.icon
    readonly property var effectiveIconColor: inlineControl.tint
    readonly property string key: root.controller?.rowKey(root.result) || ""
    readonly property var stripActions: root.key && root.controller.activeNodeKey === root.key ? root.controller.actions.strip : []
    readonly property bool asked: !!root.key && root.controller.actions.question?.key === root.key
    readonly property bool rowHovered: hoverHandler.hovered
    readonly property bool shortcutHintsActive: root.selected || root.rowHovered
    readonly property var shortcutHints: {
        if (!root.controller || !root.controller.actions || typeof root.controller.actions.shortcutHintsForKey !== "function")
            return [];
        var revision = root.controller.actions.interactionRevision;
        var key = root.controller.rowKey(root.result) || root.result?.id || root.result?.nodeId || "";
        return root.controller.actions.shortcutHintsForKey(key);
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

    function selectResultByKey() {
        if (!root.controller)
            return;
        var key = root.controller.rowKey(root.result);
        if (key && typeof root.controller.selectResultByKey === "function")
            root.controller.selectResultByKey(key);
    }

    function setSliderValue(value) {
        if (!root.controller || !root.controller.actions) {
            inlineControl.requestValue(value);
            return;
        }
        var key = root.controller.rowKey(root.result);
        root.selectResultByKey();
        root.controller.actions.setControlByKey(key, value);
    }

    function toggleSwitch() {
        if (!root.controller || !root.controller.actions)
            return;
        var key = root.controller.rowKey(root.result);
        root.selectResultByKey();
        root.controller.actions.toggleByKey(key);
    }

    function pointHitsInlineControl(position) {
        if (root.hasSlider && sliderColumn.visible) {
            var sliderPoint = headerRow.mapToItem(sliderColumn, position.x, position.y);
            if (sliderColumn.contains(sliderPoint))
                return true;
        }
        if (switchControl.visible) {
            var switchPoint = headerRow.mapToItem(switchControl, position.x, position.y);
            if (switchControl.contains(switchPoint))
                return true;
        }
        if (strip.visible && strip.contains(headerRow.mapToItem(strip, position.x, position.y)))
            return true;
        return root.asked;
    }

    HoverHandler {
        id: hoverHandler
    }

    property string liveIcon: root.result.icon || "application-x-executable"
    property var liveIconColor: root.result.iconColor || undefined

    function syncLiveValues() {
        root.liveIcon = root.result?.icon || "application-x-executable";
        root.liveIconColor = root.result?.iconColor || undefined;
        Launcher.BindingRegistry.applyBindings(root, root.result?.nodeId || "");
    }

    readonly property bool calculatorPreview: !!root.result.metadata?.calculatorPreview

    readonly property var defaultAction: defaultActionFor(result)
    readonly property int childCount: (result.children || []).length
    readonly property bool hasTreeChildren: childCount > 0
    readonly property real treeInset: Config.spacing.rowInset
    readonly property real treeIndent: Config.spacing.xxs
    objectName: "launcherResultSurface"
    readonly property bool confirming: controller && result.id ? controller.pendingConfirmId === result.id : false
    property int _expandedOverride: 0 // 0=use policy, 1=force collapse, 2=force expand
    property bool expanded: _expandedOverride === 1 ? false : (_expandedOverride === 2 ? true : (result.alwaysExpanded !== false && hasTreeChildren))
    readonly property real treeRevealProgress: treeReveal.progress
    property bool treeAnimationSettled: false
    property int treeAnimationGeneration: 0
    property string resultTreeKey: ""
    signal activated(var result)

    Component.onCompleted: syncControllerTreeView()

    onControllerChanged: syncControllerTreeView()
    onResultChanged: refreshForResult()
    onSelectedChanged: syncControllerTreeView()
    onTreeRevealProgressChanged: Qt.callLater(function() { if (root && childTreeView) childTreeView.forceLayout(); })

    function collapseTree() { _expandedOverride = 1; }
    function expandTree() { _expandedOverride = 2; }

    Connections {
        target: root.controller
        function onCollapseResultExpanded(index) { if (index === root.resultIndex) root.collapseTree(); }
        function onExpandResultExpanded(index) { if (index === root.resultIndex) root.expandTree(); }
        function onTreeSwitchRefreshRequested(index) { if (index === root.resultIndex) root.reloadTreeModel(); }
    }

    function syncControllerTreeView() {
        if (controller && root.resultIndex >= 0 && root.treeView)
            controller.registerResultTreeView(root.resultIndex, root.treeView, root.result?.id || root.result?.nodeId);
    }

    function stableResultTreeKey(row) {
        if (!row)
            return "";
        return row.id || row.nodeId || [row.kind || "row", row.title || "", row.subtitle || ""].join(":");
    }

    function refreshForResult() {
        root.syncLiveValues();
        var nextKey = root.stableResultTreeKey(root.result);
        var sameTree = nextKey !== "" && nextKey === root.resultTreeKey;
        root.resultTreeKey = nextKey;
        if (!sameTree)
            _expandedOverride = 0;
        syncControllerTreeView();
        reloadTreeModel(!sameTree);
        if (sameTree && controller && controller.isInTree() && controller.currentTreeKey) {
            Qt.callLater(function() {
                if (root.controller && root.controller.isInTree() && root.controller.currentTreeKey)
                    root.controller.navigation.syncTreeSelection(root.resultIndex, root.controller.currentTreeKey);
            });
        }
    }

    implicitHeight: Math.max(56, mainLayout.implicitHeight + Config.spacing.rowInset * 2)
    color: selected ? Config.controlTones.control : Config.controlTones.card
    border.color: selected ? Config.styling.primaryAccent : Config.styling.bg4
    border.width: 1
    radius: Config.styling.shapeRadius
    cornerOf: null

    Animations.StateColorBehavior on color {
    }

    Animations.StateColorBehavior on border.color {
    }

    SemanticColumn {
        id: mainLayout
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: root.treeInset
        anchors.leftMargin: root.hasTreeChildren ? root.treeInset : Config.spacing.rowContentGap
        group: SemanticColumn.TextPair

        SemanticRow {
            id: headerRow
            gapOverride: Config.spacing.inlineGap
            Layout.alignment: Qt.AlignVCenter
            Layout.fillWidth: true

            Icon {
                iconName: root.hasTreeChildren ? (root.expanded ? "pan-down-symbolic" : "pan-end-symbolic") : ""
                fallbackIconName: "pan-end-symbolic"
                visible: root.hasTreeChildren
                color: root.hasTreeChildren ? Config.styling.text1 : Config.styling.bg4
                implicitSize: 12
                Layout.preferredWidth: 12
                Layout.preferredHeight: 12
            }

            Icon {
                objectName: "launcherResultIcon"
                useBuiltInGlyph: root.result?.backendId !== "desktop" && root.result?.backendId !== "files"
                iconName: root.effectiveIconName
                fallbackIconName: "application-x-executable"
                color: root.result.kind === "calculator-result" || root.calculatorPreview
                    ? Config.styling.text1 : root.effectiveIconColor
                implicitSize: root.iconSize
                Layout.preferredWidth: root.iconSize
                Layout.preferredHeight: root.iconSize
            }

            SemanticColumn {
                group: SemanticColumn.TextPair
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignVCenter

                SemanticRow {
                    group: SemanticRow.Compact
                    Layout.fillWidth: true
                    readonly property bool hasBreadcrumbs: (root.result.breadcrumbText || (root.result.breadcrumbs || root.result.path || []).length > 0)
                    visible: hasBreadcrumbs || opacity > 0
                    opacity: hasBreadcrumbs ? 1 : 0

                    Animations.RevealBehavior on opacity {
                    }

                    SemanticLabel {
                        role: SemanticLabel.Caption
                        text: root.result.breadcrumbText || ""
                        visible: text.length > 0
                        elide: Text.ElideRight
                        maximumLineCount: 1
                        Layout.fillWidth: true
                    }

                    Repeater {
                        model: root.result.breadcrumbText ? [] : root.result.breadcrumbs || root.result.path || []

                        SemanticRow {
                            group: SemanticRow.Compact

                            SemanticLabel {
                                role: SemanticLabel.Caption
                                text: modelData
                                elide: Text.ElideRight
                                maximumLineCount: 1
                            }

                            Icon {
                                iconName: "pan-end-symbolic"
                                fallbackIconName: "pan-end-symbolic"
                                color: Config.styling.text2
                                implicitSize: 12
                                Layout.preferredWidth: 12
                                Layout.preferredHeight: 12
                                visible: index !== (root.result.breadcrumbs || root.result.path || []).length - 1
                            }
                        }
                    }
                }

                SemanticRow {
                    group: SemanticRow.Compact
                    Layout.fillWidth: true

                    Loader {
                        active: root.asked
                        visible: active
                        Layout.fillWidth: true
                        sourceComponent: RowQuestion { actions: root.controller.actions }
                    }

                    Text {
                        id: resultTitle
                        visible: !root.asked
                        text: root.calculatorPreview
                            ? root.buildCalculatorPreview(root.result.title, root.result.metadata.closingCount || 0)
                            : root.result.kind === "calculator-result"
                                ? root.buildCalculatorText(root.result.title)
                                : root.buildHighlightedText(root.result.title || "", root.result.labelMatches)
                        color: Config.styling.text0
                        font.pixelSize: root.calculatorPreview || root.result.kind === "calculator-result" ? 17 : 15
                        font.bold: false
                        textFormat: root.calculatorPreview || root.result.kind === "calculator-result" ? Text.StyledText : (root.result.labelMatches && root.result.labelMatches.length > 0 ? Text.StyledText : Text.PlainText)
                        elide: Text.ElideRight
                        maximumLineCount: 1
                        Layout.fillWidth: true

                        Launcher.ClippedTextTooltip {
                            label: resultTitle
                            plainText: root.result.title || ""
                        }
                    }

                    Text {
                        text: root.result.score ? Math.round(root.result.score * 100) + "%" : ""
                        visible: root.showEvidence && root.result.score > 0
                        color: scoreColor(root.result.score)
                        font.pixelSize: 10
                        font.bold: true
                        horizontalAlignment: Text.AlignRight
                        Layout.preferredWidth: 28
                    }
                }


                SemanticLabel {
                    role: SemanticLabel.Caption
                    text: (root.calculatorPreview || root.result.metadata?.showSubtitle) ? (root.result.subtitle || "") : ""
                    visible: text.length > 0
                    elide: Text.ElideRight
                    maximumLineCount: 1
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                }

            }

            Row {
                id: inlineShortcutHintsRow
                objectName: "launcherShortcutHints"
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

            ActionStrip {
                id: strip
                actions: root.asked ? [] : root.stripActions
                chosen: root.controller?.actions.stripIndex ?? 0
                Layout.alignment: Qt.AlignVCenter
                onTriggered: index => root.controller.actions.runStripAction(index)
            }

            Item {
                // A missing hint must not reserve a second trailing column.
                visible: root.confirming || (!root.stripActions.length && hintLabel.text.length > 0 && !switchControl.visible && !sliderColumn.visible)
                Layout.preferredWidth: root.confirming
                    ? Math.max(72, confirmLabel.implicitWidth + Config.spacing.inlineGap * 2)
                    : Math.min(92, hintLabel.implicitWidth)
                Layout.alignment: Qt.AlignVCenter
                Layout.fillHeight: true

                Rectangle {
                    anchors.fill: parent
                    visible: root.confirming
                        || opacity > 0
                    opacity: root.confirming ? 1 : 0
                    color: root.result.risk?.level === "none" ? Config.styling.primaryAccent : Config.colors.red
                    radius: Config.styling.shapeRadius

                    Animations.RevealBehavior on opacity {
                    }

                    Text {
                        id: confirmLabel
                        anchors.centerIn: parent
                        text: qsTr("Confirm?")
                        color: Config.styling.bg0
                        font.pixelSize: 11
                        font.bold: true
                    }
                }

                SemanticLabel {
                    role: SemanticLabel.Supporting
                    id: hintLabel
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    text: !root.showActionHint || root.confirming ? ""
                        : root.result.metadata?.statusHint || root.result.metadata?.actionHint || root.defaultAction?.label || ""
                    visible: (text.length > 0 && !switchControl.visible && !sliderColumn.visible) || opacity > 0
                    opacity: text.length > 0 && !switchControl.visible && !sliderColumn.visible ? 1 : 0
                    elide: Text.ElideRight
                    horizontalAlignment: Text.AlignRight

                    Accessible.description: root.defaultAction?.label || ""

                    Launcher.ClippedTextTooltip {
                        label: hintLabel
                        plainText: root.defaultAction?.label || hintLabel.text
                        clipped: hintLabel.text.length > 0 && (hintLabel.truncated || plainText !== hintLabel.text)
                    }

                    Animations.RevealBehavior on opacity {
                    }
                }
            }

            DashboardToggleSwitch {
                id: switchControl
                objectName: "launcherInlineSwitch"
                visible: root.hasSwitchActions(root.result) && !root.hasSlider && !root.confirming
                checked: root.liveSwitchState
                focusPolicy: Qt.NoFocus
                Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
                onToggled: root.toggleSwitch()
            }

            SemanticRow {
                id: sliderColumn
                visible: root.hasSlider && !root.confirming
                Layout.alignment: Qt.AlignCenter
                Layout.preferredWidth: Math.min(210, Math.round(headerRow.width * 0.52))

                ShortcutHint {
                    objectName: "launcherSliderDecreaseHint"
                    text: root.sliderDecreaseHint
                    active: root.shortcutHintsActive
                    Layout.alignment: Qt.AlignVCenter
                }

                AudioLevelSlider {
                    id: resultSliderControl
                    visible: !root.result.control || root.result.control.target !== "power-profile"
                    sliderObjectName: "launcherInlineSliderTrack"
                    from: root.result.control ? root.result.control.from || 0 : 0
                    to: root.result.control ? root.result.control.to || 100 : 100
                    stepSize: root.result.control ? root.result.control.step || 1 : 1
                    value: root.sliderValue
                    valueText: Math.round(root.sliderValue) + "%"
                    showIcon: false
                    muted: inlineControl.muted
                    accentColor: inlineControl.sliderTint
                    valueTextWidth: 34
                    iconSize: 18
                    enabled: inlineControl.enabled
                    sliderFocusPolicy: Qt.NoFocus
                    Layout.fillWidth: true
                    onValueModified: value => root.setSliderValue(value)
                }

                PowerProfileSlider {
                    visible: inlineControl.isPower
                    value: root.sliderValue
                    sliderFocusPolicy: Qt.NoFocus
                    sliderObjectName: "launcherInlinePowerTrack"
                    onValueModified: value => root.setSliderValue(value)
                    Layout.fillWidth: true
                }

                ShortcutHint {
                    objectName: "launcherSliderIncreaseHint"
                    text: root.sliderIncreaseHint
                    active: root.shortcutHintsActive
                    Layout.alignment: Qt.AlignVCenter
                }
            }
        }

        Expander {
            id: treeReveal

            Layout.fillWidth: true
            expanded: root.expanded && root.hasTreeChildren
            animationEnabled: root.treeAnimationSettled

            SemanticColumn {
                id: treeContent

                anchors.left: parent.left
                anchors.right: parent.right
                group: SemanticColumn.TextPair

                TreeView {
                    id: childTreeView
                    visible: treeModel.rows && treeModel.rows.length > 0
                    interactive: false
                    animate: Config.behaviour.animation.enabled
                    keyNavigationEnabled: false
                    clip: false
                    reuseItems: false
                    selectionModel: ItemSelectionModel {}
                    Layout.fillWidth: true
                    implicitHeight: effectiveContentHeight
                    columnWidthProvider: function(column) { return column === 0 ? width : 0; }
                    rowHeightProvider: function(row) { return childTreeView.rowRevealHeight(row); }

                    property int animatedParentRow: -1
                    property int animatedParentDepth: -1
                    property bool collapseAfterAnimation: false
                    property real childRevealProgress: 1
                    readonly property real effectiveContentHeight: childTreeView.totalRevealHeight()

                    onRowsChanged: Qt.callLater(function() { if (childTreeView) childTreeView.forceLayout(); })
                    onChildRevealProgressChanged: if (childTreeView) forceLayout()
                    onWidthChanged: if (childTreeView) forceLayout()

                    Animations.LayoutBehavior on childRevealProgress {
                        enabled: root.treeAnimationSettled
                    }

                    Timer {
                        id: childCollapseFinish

                        interval: Config.motion.medium
                        repeat: false
                        onTriggered: childTreeView.finishAnimatedCollapse()
                    }

                    model: TreeModel {
                        id: treeModel

                        TableModelColumn { display: "title" }
                        TableModelColumn { display: "subtitle" }
                        TableModelColumn { display: "icon" }
                        TableModelColumn { display: "iconColor" }
                        TableModelColumn { display: "switchState" }
                        TableModelColumn { display: "hasActions" }
                        TableModelColumn { display: "hasSwitchActions" }
                        TableModelColumn { display: "defaultActionLabel" }
                        TableModelColumn { display: "executable" }
                        TableModelColumn { display: "key" }
                        TableModelColumn { display: "filterable" }
                        TableModelColumn { display: "control" }
                        TableModelColumn { display: "alwaysExpanded" }
                        TableModelColumn { display: "presentation" }
                        TableModelColumn { display: "labelMatches" }
                        TableModelColumn { display: "subtitleMatches" }
                        TableModelColumn { display: "useBuiltInGlyph" }

                        rows: []

                        Component.onCompleted: root.reloadTreeModel()
                    }

                    delegate: TreeRowDelegate {
                        extensions: root.extensions
                        controller: root.controller
                        animateEntry: root.treeAnimationSettled
                        rowHeight: root.treeRowHeight
                        resultSurface: root
                        sectionInset: root.treeInset
                        indentStep: root.treeIndent
                        parentResultIndex: root.resultIndex
                    }

                    onExpanded: function(row, depth) {
                    }

                    function rowRevealHeight(row) {
                        const leadingGap = row === 0 ? Config.spacing.itemStack : 0;
                        return Math.max(0, root.treeRowHeight - leadingGap) * childTreeView.rowRevealProgress(row);
                    }

                    function rowRevealProgress(row) {
                        if (childTreeView.isAnimatedDescendant(row))
                            return Math.max(0, Math.min(1, childTreeView.childRevealProgress));
                        return 1;
                    }

                    function totalRevealHeight() {
                        var total = 0;
                        for (var row = 0; row < childTreeView.rows; row += 1)
                            total += childTreeView.rowRevealHeight(row);
                        // A deeper final row has the same extra setback at
                        // the bottom as at either side of the result card.
                        const last = childTreeView.rows - 1;
                        const tailInset = last < 0 ? 0 : childTreeView.depth(last) * root.treeIndent
                            * childTreeView.rowRevealProgress(last);
                        return total + Math.max(0, tailInset);
                    }

                    function isAnimatedDescendant(row) {
                        return childTreeView.animatedParentRow >= 0
                            && row > childTreeView.animatedParentRow
                            && childTreeView.depth(row) > childTreeView.animatedParentDepth;
                    }

                    function expandAnimated(row) {
                        if (!root.treeAnimationSettled || !Config.behaviour.animation.enabled) {
                            childTreeView.expand(row);
                            return;
                        }
                        if (childTreeView.isExpanded(row))
                            return;
                        childCollapseFinish.stop();
                        childTreeView.animatedParentRow = row;
                        childTreeView.animatedParentDepth = childTreeView.depth(row);
                        childTreeView.collapseAfterAnimation = false;
                        childTreeView.childRevealProgress = 0;
                        childTreeView.expand(row);
                        childTreeView.forceLayout();
                        Qt.callLater(function() {
                            if (!childTreeView)
                                return;
                            childTreeView.childRevealProgress = 1;
                            childTreeView.forceLayout();
                        });
                    }

                    function collapseAnimated(row) {
                        if (!root.treeAnimationSettled || !Config.behaviour.animation.enabled) {
                            childTreeView.collapse(row);
                            return;
                        }
                        if (!childTreeView.isExpanded(row))
                            return;
                        childCollapseFinish.stop();
                        childTreeView.animatedParentRow = row;
                        childTreeView.animatedParentDepth = childTreeView.depth(row);
                        childTreeView.collapseAfterAnimation = true;
                        childTreeView.childRevealProgress = 1;
                        childTreeView.forceLayout();
                        Qt.callLater(function() {
                            if (!childTreeView)
                                return;
                            childTreeView.childRevealProgress = 0;
                            childTreeView.forceLayout();
                            childCollapseFinish.restart();
                        });
                    }

                    function toggleExpandedAnimated(row) {
                        if (childTreeView.isExpanded(row))
                            childTreeView.collapseAnimated(row);
                        else
                            childTreeView.expandAnimated(row);
                    }

                    function finishAnimatedCollapse() {
                        if (childTreeView.collapseAfterAnimation && childTreeView.animatedParentRow >= 0)
                            childTreeView.collapse(childTreeView.animatedParentRow);
                        childTreeView.animatedParentRow = -1;
                        childTreeView.animatedParentDepth = -1;
                        childTreeView.collapseAfterAnimation = false;
                        childTreeView.childRevealProgress = 1;
                        childTreeView.forceLayout();
                    }
                }

                Item {
                    visible: !(treeModel.rows && treeModel.rows.length > 0) && root.hasTreeChildren
                    Layout.preferredHeight: root.treeRowHeight
                    Layout.fillWidth: true

                    SemanticLabel {
                        role: SemanticLabel.Caption
                        anchors.centerIn: parent
                        text: qsTr("No matching children")
                    }
                }
            }
        }
    }

    function reloadTreeModel(resetAnimation) {
        if (!treeModel)
            return;
        var shouldResetAnimation = resetAnimation === undefined ? true : resetAnimation;
        var generation = shouldResetAnimation ? root.resetTreeAnimation() : root.treeAnimationGeneration;
        treeModel.rows = root.buildTreeRows(root.result.children || []);
        Qt.callLater(function() {
            root.expandDefaultTreeRows();
            if (shouldResetAnimation)
                root.settleTreeAnimationLater(generation);
        });
    }

    function resetTreeAnimation() {
        root.treeAnimationSettled = false;
        root.treeAnimationGeneration += 1;
        return root.treeAnimationGeneration;
    }

    function settleTreeAnimationLater(generation) {
        Qt.callLater(function() {
            if (root && root.treeAnimationGeneration === generation)
                root.treeAnimationSettled = true;
        });
    }

    function expandDefaultTreeRows() {
        if (!childTreeView || !treeModel)
            return;
        var changed = true;
        while (changed) {
            changed = false;
            for (var row = 0; row < childTreeView.rows; row += 1) {
                var idx = childTreeView.index(row, 0);
                if (!idx.valid || childTreeView.isExpanded(row))
                    continue;
                var policyIdx = childTreeView.index(row, 12);
                if (!policyIdx.valid)
                    continue;
                if (treeModel.data(policyIdx, "display") && treeModel.hasChildren(idx)) {
                    childTreeView.expand(row);
                    changed = true;
                }
            }
        }
    }

    function defaultActionLabelFor(row) {
        if (!row || !row.actions) return "";
        const hint = row.metadata?.statusHint || row.metadata?.actionHint;
        if (hint) return hint;
        return defaultActionFor(row)?.label || "";
    }

    function buildTreeRows(children) {
        if (!children || !children.length) return [];
        var out = [];
        for (var i = 0; i < children.length; i += 1) {
            var child = children[i];
            const actionLabel = root.defaultActionLabelFor(child);
            var treeRow = {
                title: child.title || "",
                subtitle: child.subtitle || "",
                icon: child.icon || "",
                // TreeModel fixes the column type from its first row. Keep
                // colored results and uncolored status rows in one type.
                iconColor: child.iconColor ? String(child.iconColor) : "",
                labelMatches: child.labelMatches || [],
                subtitleMatches: child.subtitleMatches || [],
                switchState: child.switchState === true,
                hasActions: !!(child.actions && child.actions.length > 0),
                hasSwitchActions: !!root.hasSwitchActions(child),
                defaultActionLabel: actionLabel === child.title ? "" : actionLabel,
                executable: !!child.executable,
                key: child.id || child.nodeId || String(i),
                filterable: !!child.filterable,
                control: null,
                alwaysExpanded: child.alwaysExpanded === true,
                presentation: child.presentation || null,
                useBuiltInGlyph: child.backendId !== "desktop" && child.backendId !== "files"
            };
            if (child.control)
                treeRow.control = child.control;
            if (child.children && child.children.length > 0)
                treeRow.rows = root.buildTreeRows(child.children);
            out.push(treeRow);
        }
        return out;
    }

    function hasSwitchActions(row) {
        if (!row)
            return false;
        // An explicitly selected operation is a command, not the live toggle.
        // Clicking the row should run the same exact action as pressing Enter.
        const action = row.defaultAction?.id;
        if ((action === "on" || action === "off") && (row.defaultAction?.explicit || row.projection?.explicitAction))
            return false;
        if (row.switchActions && (row.switchActions.on || row.switchActions.off || row.switchActions.toggle))
            return true;
        if (row.switchState === null || row.switchState === undefined)
            return false;
        var actions = row.actions || [];
        return actions.some(function(action) { return action && (action.id === "on" || action.id === "off" || action.id === "toggle"); });
    }

    function hasSwitchAction(row, actionId) {
        if (!row)
            return false;
        if (row.switchActions && row.switchActions[actionId])
            return true;
        var actions = row.actions || [];
        return actions.some(function(action) { return action && action.id === actionId; });
    }

    function defaultActionFor(row) {
        var actions = row && row.actions || [];
        for (var i = 0; i < actions.length; i += 1) {
            if (actions[i].default) return actions[i];
        }
        // Compatibility rows may use the first action; v1 rows never do.
        return row?.metadata?.providerNonce !== undefined ? null : actions[0] || null;
    }

    function buildCalculatorPreview(expression, closingCount) {
        const value = String(expression || "");
        const split = Math.max(0, value.length - closingCount);
        const escape = s => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
        const hole = '<font color="' + Config.colors.lavender + '">…</font>';
        return escape(value.slice(0, split)).replace(/…/g, hole)
            + '<font color="' + Config.styling.text2 + '">' + escape(value.slice(split)) + '</font>';
    }

    function buildCalculatorText(title) {
        function escapeHtml(s) {
            return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
        }
        return "<font color=\"" + String(Config.colors.blue) + "\"><b>" + escapeHtml(title) + "</b></font>";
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

    function scoreColor(score) {
        if (score >= 0.75) return Config.palette.green || Config.styling.success || Config.styling.primaryAccent;
        if (score >= 0.55) return Config.palette.yellow || Config.styling.warning || Config.styling.text1;
        if (score >= 0.35) return Config.palette.peach || Config.styling.warning || Config.styling.text1;
        return Config.styling.text2;
    }

    TapHandler {
        parent: headerRow
        enabled: !root.calculatorPreview && root.controller?.navigation.isRowSelectable(root.result) === true
        onSingleTapped: function(eventPoint) {
            if (root.pointHitsInlineControl(eventPoint.position))
                return;
            root.activated(root.result);
        }
    }
}
