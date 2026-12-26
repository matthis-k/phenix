pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import "../../services/domains" as Model

import qs.services
import qs.components

DashboardPage {
    id: root
    required property Model.StatsDomain domain

    title: domain.pageTitle
    accentColor: domain.accent
    scrollable: true

    readonly property var cpuCoreColors: [
        Config.colors.green,
        Config.colors.yellow,
        Config.colors.red,
        Config.colors.maroon,
        Config.colors.peach,
        Config.colors.mauve,
        Config.colors.pink,
        Config.colors.flamingo,
        Config.colors.rosewater
    ]
    readonly property color ramColor: Config.colors.blue
    readonly property color swapColor: Config.colors.mauve
    readonly property color gpuUsageColor: Config.colors.blue
    readonly property color gpuVramColor: Config.colors.mauve

    CpuDashboardObservation {
        id: cpuObservation
        presentationMode: root.presentationMode
        average: root.domain.cpu.percent
        cores: root.domain.cpu.corePercents
        revision: root.domain.cpu.revision
    }

    UsageDashboardObservation {
        id: memoryObservation
        key: "memory"
        presentationMode: root.presentationMode
        primaryLabel: qsTr("RAM")
        secondaryLabel: qsTr("Swap")
        primaryPercent: root.domain.memory.percent
        secondaryPercent: root.domain.memory.swapPercent
        secondaryEnabled: root.domain.memory.swapTotalMiB > 0
        warningThreshold: 85
        criticalThreshold: 90
    }

    UsageDashboardObservation {
        id: gpuObservation
        key: "gpu"
        presentationMode: root.presentationMode
        available: root.domain.gpu.available
        primaryLabel: qsTr("GPU compute")
        secondaryLabel: qsTr("VRAM")
        primaryPercent: root.domain.gpu.utilPercent
        secondaryPercent: root.domain.gpu.vramPercent
        warningThreshold: 85
        criticalThreshold: 90
    }

    StorageDashboardObservation {
        id: storageObservation
        presentationMode: root.presentationMode
        partitions: root.domain.storage.partitions
    }

    function percentColor(percent, normalColor, warningThreshold, criticalThreshold) {
        const value = Number(percent || 0);
        const warning = Number(warningThreshold !== undefined ? warningThreshold : 75);
        const critical = Number(criticalThreshold !== undefined ? criticalThreshold : 90);
        if (value >= critical)
            return Config.styling.critical;
        if (value >= warning)
            return Config.styling.warning;
        return normalColor;
    }

    function observationColor(observation, normalColor) {
        switch (observation.severity) {
        case DashboardObservation.Critical:
            return Config.styling.critical;
        case DashboardObservation.Warning:
            return Config.styling.warning;
        case DashboardObservation.Notice:
            return Config.styling.primaryAccent;
        case DashboardObservation.Normal:
        default:
            return normalColor;
        }
    }

    function cpuGraphSeries() {
        return root.domain.cpu.history().map(series => Object.assign({}, series, {
            color: series.name === "avg"
                ? Config.colors.blue
                : root.cpuCoreColors[parseInt(String(series.name).replace("core", "")) % root.cpuCoreColors.length],
            lineWidth: series.name === "avg" ? 2.5 : 1.2,
            visible: series.name === "avg"
                || cpuObservation.promotedKeys[series.name] === true
        }));
    }

    function memoryGraphSeries() {
        return root.domain.memory.history().map(series => Object.assign({}, series, {
            color: series.name === "RAM" ? root.ramColor : root.swapColor
        }));
    }

    function gpuGraphSeries() {
        return root.domain.gpu.history().map(series => Object.assign({}, series, {
            color: series.name === "VRAM" ? root.gpuVramColor : root.gpuUsageColor,
            z: series.name === "VRAM" ? 0 : 1
        }));
    }

    SemanticGrid {
        Layout.fillWidth: true
        columns: 1
        rowGroup: "sections"
        columnGroup: "flush"

        AdaptiveDashboardSection {

            inheritedDetailed: root.detailed
            observation: cpuObservation
            localDetailed: false
            title: qsTr("CPU usage")
            subtitle: cpuObservation.detailed
                ? qsTr("CPU history and optional per-core detail")
                : (cpuObservation.promoted
                    ? qsTr("%1 hot core(s) promoted").arg(cpuObservation.promotedRows.length)
                    : qsTr("Current aggregate load"))
            iconName: "utilities-system-monitor-symbolic"
            iconColor: root.observationColor(cpuObservation, Config.colors.blue)
            titleColor: cpuObservation.promoted ? iconColor : Config.styling.text0
            subtitleColor: cpuObservation.promoted ? iconColor : Config.styling.text2
            subtitleBold: cpuObservation.promoted
            summary: Component {
                HeaderMetric {
                    label: qsTr("AVG")
                    value: root.domain.cpu.percent
                    metricColor: root.observationColor(cpuObservation, Config.colors.blue)
                }
            }
            overviewDelegate: null
            promotedDelegate: Component { CpuPromoted {} }
            detailedDelegate: Component { CpuTelemetry {} }
            Layout.fillWidth: true
            Layout.row: 0
        }

        AdaptiveDashboardSection {

            inheritedDetailed: root.detailed
            observation: memoryObservation
            localDetailed: false
            title: qsTr("Memory")
            subtitle: memoryObservation.detailed
                ? qsTr("Allocation and usage history")
                : (memoryObservation.promoted
                    ? memoryObservation.promotionReason
                    : qsTr("Current RAM pressure"))
            iconName: "computer-symbolic"
            iconColor: root.observationColor(memoryObservation, root.ramColor)
            titleColor: memoryObservation.promoted ? iconColor : Config.styling.text0
            subtitleColor: memoryObservation.promoted ? iconColor : Config.styling.text2
            subtitleBold: memoryObservation.promoted
            summary: Component {
                SemanticRow {

                    HeaderMetric {
                        label: qsTr("RAM")
                        value: root.domain.memory.percent
                        metricColor: root.percentColor(root.domain.memory.percent, root.ramColor, 85, 90)
                    }

                    HeaderMetric {
                        visible: root.domain.memory.swapTotalMiB > 0 && root.domain.memory.swapPercent > 0
                        label: qsTr("SWAP")
                        value: root.domain.memory.swapPercent
                        metricColor: root.percentColor(root.domain.memory.swapPercent, root.swapColor, 85, 90)
                    }
                }
            }
            overviewDelegate: null
            promotedDelegate: Component { MemoryPromoted {} }
            detailedDelegate: Component { MemoryTelemetry {} }
            Layout.fillWidth: true
            Layout.row: 1
        }

        AdaptiveDashboardSection {

            inheritedDetailed: root.detailed
            observation: gpuObservation
            localDetailed: false
            domainVisible: root.domain.gpu.available
            title: qsTr("GPU")
            subtitle: gpuObservation.detailed
                ? qsTr("Compute, VRAM, and usage history")
                : (gpuObservation.promoted
                    ? gpuObservation.promotionReason
                    : qsTr("Current GPU pressure"))
            iconName: "video-display-symbolic"
            iconColor: root.observationColor(gpuObservation, root.gpuUsageColor)
            titleColor: gpuObservation.promoted ? iconColor : Config.styling.text0
            subtitleColor: gpuObservation.promoted ? iconColor : Config.styling.text2
            subtitleBold: gpuObservation.promoted
            summary: Component {
                SemanticRow {

                    HeaderMetric {
                        label: qsTr("GPU")
                        value: root.domain.gpu.utilPercent
                        metricColor: root.percentColor(root.domain.gpu.utilPercent, root.gpuUsageColor, 85, 90)
                    }

                    HeaderMetric {
                        label: qsTr("VRAM")
                        value: root.domain.gpu.vramPercent
                        metricColor: root.percentColor(root.domain.gpu.vramPercent, root.gpuVramColor, 85, 90)
                    }
                }
            }
            overviewDelegate: null
            promotedDelegate: Component { GpuPromoted {} }
            detailedDelegate: Component { GpuTelemetry {} }
            Layout.fillWidth: true
            Layout.row: 2
        }

        AdaptiveDashboardSection {

            inheritedDetailed: root.detailed
            observation: storageObservation
            localDetailed: false
            title: qsTr("Storage")
            subtitle: storageObservation.detailed
                ? qsTr("Every mounted filesystem")
                : (storageObservation.promoted
                    ? storageObservation.promotionReason
                    : qsTr("Current root filesystem usage"))
            iconName: "drive-harddisk-symbolic"
            iconColor: root.observationColor(storageObservation, Config.colors.peach)
            titleColor: storageObservation.promoted ? iconColor : Config.styling.text0
            subtitleColor: storageObservation.promoted ? iconColor : Config.styling.text2
            subtitleBold: storageObservation.promoted
            summary: Component {
                HeaderMetric {
                    label: "/"
                    value: root.domain.storage.rootPercent
                    metricColor: root.percentColor(root.domain.storage.rootPercent, Config.colors.peach, 75, 90)
                }
            }
            overviewDelegate: null
            promotedDelegate: Component {
                StorageOverview { rows: storageObservation.exceptionalRows }
            }
            detailedDelegate: Component {
                StorageOverview { rows: storageObservation.visibleRows }
            }
            Layout.fillWidth: true
            Layout.row: 3
        }
    }

    DashboardSection {

        inheritedDetailed: root.detailed
        Layout.fillWidth: true
        title: qsTr("Physical link traffic")
        iconName: "network-transmit-receive-symbolic"
        iconColor: Config.colors.green
        visible: root.detailed && root.domain.traffic.primaryInterface !== ""
        summary: Component {
            SemanticRow {
                SemanticLabel {
                    visible: !root.domain.traffic.physicalRatesAvailable
                    role: SemanticLabel.Supporting
                    text: qsTr("Traffic data unavailable")
                }

                Text {
                    visible: root.domain.traffic.physicalRatesAvailable
                    text: `↓ ${root.domain.traffic.formatRate(root.domain.traffic.rxBytesPerSecond)}`
                    color: Config.colors.green
                    font.pixelSize: 12
                    font.bold: true
                    font.family: "monospace"
                }

                Text {
                    visible: root.domain.traffic.physicalRatesAvailable
                    text: `↑ ${root.domain.traffic.formatRate(root.domain.traffic.txBytesPerSecond)}`
                    color: Config.colors.peach
                    font.pixelSize: 12
                    font.bold: true
                    font.family: "monospace"
                }
            }
        }
    }

    component MetricGrid: SemanticGrid {
        Layout.fillWidth: true
        Layout.leftMargin: Config.spacing.xs
        Layout.rightMargin: Config.spacing.xs
        Layout.topMargin: Config.spacing.xs
        Layout.bottomMargin: Config.spacing.xs
        columns: Math.max(1, Math.floor((width + columnSpacing) / (108 + columnSpacing)))
        uniformCellWidths: true
    }

    component CpuPromoted: MetricGrid {
        Repeater {
            model: cpuObservation.promotedRows

            delegate: RadialMetric {
                required property var modelData
                Layout.fillWidth: true
                label: qsTr("Core %1").arg(Number(modelData.index || 0) + 1)
                iconName: "utilities-system-monitor-symbolic"
                percent: Number(modelData.percent || 0)
                accentColor: modelData.severity === DashboardObservation.Critical
                    ? Config.styling.critical
                    : Config.styling.warning
                detail: qsTr("outlier")
                emphasized: true
            }
        }
    }

    component MemoryPromoted: MetricGrid {
        RadialMetric {
            Layout.fillWidth: true
            label: qsTr("RAM")
            iconName: "computer-symbolic"
            percent: root.domain.memory.percent
            accentColor: root.percentColor(percent, root.ramColor, 85, 90)
            detail: `${root.domain.memory.usedMiB}/${root.domain.memory.totalMiB} MiB`
            emphasized: true
        }

        RadialMetric {
            visible: root.domain.memory.swapTotalMiB > 0 && root.domain.memory.swapPercent >= memoryObservation.warningThreshold
            Layout.fillWidth: true
            label: qsTr("Swap")
            iconName: "drive-harddisk-symbolic"
            percent: root.domain.memory.swapPercent
            accentColor: root.percentColor(percent, root.swapColor, 85, 90)
            detail: `${root.domain.memory.swapUsedMiB}/${root.domain.memory.swapTotalMiB} MiB`
            emphasized: true
        }
    }

    component GpuPromoted: MetricGrid {
        RadialMetric {
            Layout.fillWidth: true
            label: qsTr("Compute")
            iconName: "video-display-symbolic"
            percent: root.domain.gpu.utilPercent
            accentColor: root.percentColor(percent, root.gpuUsageColor, 85, 90)
            detail: root.domain.gpu.name
            emphasized: true
        }

        RadialMetric {
            Layout.fillWidth: true
            label: qsTr("VRAM")
            iconName: "video-display-symbolic"
            percent: root.domain.gpu.vramPercent
            accentColor: root.percentColor(percent, root.gpuVramColor, 85, 90)
            detail: `${root.domain.gpu.vramUsedMiB}/${root.domain.gpu.vramTotalMiB} MiB`
            emphasized: true
        }
    }

    component StorageOverview: SemanticColumn {
        id: storageList
        required property var rows
        Layout.fillWidth: true
        Layout.margins: Config.spacing.sectionInset
        group: SemanticColumn.Compact

        Repeater {
            model: storageList.rows

            delegate: InsetCard {
                id: disk
                required property var modelData
                readonly property string mount: modelData.mount || modelData.device || ""
                readonly property color usageColor: root.percentColor(modelData.percent, Config.colors.peach, 75, 90)
                Layout.fillWidth: true
                implicitHeight: diskLayout.implicitHeight + 2 * contentInset

                SemanticRow {
                    id: diskLayout
                    anchors.fill: parent
                    group: SemanticRow.LabelAndAction
                    Icon {
                        iconName: "drive-harddisk-symbolic"
                        color: disk.usageColor
                        implicitSize: 16
                    }
                    SemanticColumn {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        group: SemanticColumn.TextPair
                        SemanticLabel {
                            Layout.fillWidth: true
                            text: disk.mount === "/" ? qsTr("System drive") : disk.mount || qsTr("Filesystem")
                            textFormat: Text.PlainText
                            wrapMode: Text.WrapAnywhere
                        }
                        SemanticLabel {
                            Layout.fillWidth: true
                            role: SemanticLabel.Supporting
                            text: qsTr("%1 of %2 GiB used").arg(disk.modelData.usedGiB || 0).arg(disk.modelData.totalGiB || 0)
                        }
                    }
                    SemanticLabel {
                        text: `${Math.round(Number(disk.modelData.percent || 0))}%`
                        color: disk.usageColor
                        font.bold: true
                    }
                }
            }
        }
    }

    component CpuTelemetry: SemanticColumn {
        id: cpuDetail
        property bool showIndividualCores: false
        Layout.fillWidth: true

        GraphView {
            id: cpuGraph
            active: root.visible
            yMin: 0
            yMax: 100
            xWindow: 120000
            xMarkerInterval: 60000
            xMarkerLabel: (x, view) => x < view.maxX
                ? qsTr("%1m").arg(Math.round((view.maxX - x) / 60000))
                : ""
            showHistoryState: true
            historyAvailable: root.domain.cpu.historyAvailable
            graphs: root.cpuGraphSeries()
            Layout.fillWidth: true
            Layout.preferredHeight: 220
            Layout.minimumHeight: 180
        }

        SemanticColumn {
            Layout.fillWidth: true
            Layout.margins: Config.spacing.sectionInset

            SemanticRow {
                Layout.fillWidth: true

                LegendButton {
                    id: averageLegend

                    Layout.fillWidth: true
                    graphView: cpuGraph
                    seriesName: "avg"
                    accessibleLabel: qsTr("Toggle CPU average graph")
                    color: Config.colors.blue

                    Text {
                        text: qsTr("Average")
                        font.pixelSize: 13
                        font.bold: true
                        color: averageLegend.contentColor
                    }
                }

                LegendButton {
                    id: coresLegend

                    Layout.fillWidth: true
                    graphView: cpuGraph
                    seriesPrefix: "core"
                    accessibleLabel: qsTr("Toggle all CPU core graphs")
                    color: Config.colors.overlay2

                    Text {
                        text: qsTr("Cores")
                        font.pixelSize: 13
                        font.bold: true
                        color: coresLegend.contentColor
                    }
                }
            }

            SmallButton {
                visible: root.domain.cpu.corePercents.length > 0
                text: cpuDetail.showIndividualCores ? qsTr("Hide individual cores") : qsTr("Show individual cores")
                onClicked: cpuDetail.showIndividualCores = !cpuDetail.showIndividualCores
            }

            SemanticGrid {
                visible: cpuDetail.showIndividualCores
                Layout.fillWidth: true
                columns: 4
                uniformCellWidths: true

                Repeater {
                    model: cpuDetail.showIndividualCores ? root.domain.cpu.corePercents.length : 0

                    delegate: LegendButton {
                        id: coreLegend

                        required property int index
                        readonly property int coreIndex: index
                        readonly property real corePercent: {
                            const _ = root.domain.cpu.revision;
                            const values = root.domain.cpu.corePercents;
                            return Array.isArray(values) && coreLegend.coreIndex < values.length
                                ? Number(values[coreLegend.coreIndex] || 0)
                                : 0;
                        }

                        Layout.fillWidth: true
                        Layout.preferredHeight: 36
                        implicitHeight: 36
                        contentHorizontalPadding: Config.spacing.xxs
                        graphView: cpuGraph
                        seriesName: `core${coreIndex}`
                        accessibleLabel: qsTr("Toggle CPU core %1 graph").arg(coreIndex + 1)
                        color: root.cpuCoreColors[coreIndex % root.cpuCoreColors.length]

                        Text {
                            text: qsTr("Core %1").arg(coreLegend.coreIndex + 1)
                            font.pixelSize: 10
                            font.bold: true
                            color: coreLegend.contentColor
                        }

                        Item { Layout.fillWidth: true }

                        Item {
                            Layout.preferredWidth: 26
                            Layout.preferredHeight: 26
                            Layout.alignment: Qt.AlignVCenter

                            UsageArc {
                                anchors.fill: parent
                                percent: coreLegend.corePercent
                                accentColor: coreLegend.contentColor
                                trackColor: Config.colorWithOpacity(coreLegend.contentColor, 0.28)
                                strokeWidth: 5
                            }

                            Text {
                                anchors.fill: parent
                                text: `${Math.round(coreLegend.corePercent)}`
                                color: coreLegend.contentColor
                                font.pixelSize: 7
                                font.bold: true
                                font.family: "monospace"
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
                            }
                        }
                    }
                }
            }
        }
    }

    component MemoryTelemetry: SemanticColumn {
        Layout.fillWidth: true

        GraphView {
            active: root.visible
            yMin: 0
            yMax: 100
            xWindow: 300000
            xMarkerInterval: 60000
            xMarkerLabel: (x, view) => x < view.maxX
                ? qsTr("%1m").arg(Math.round((view.maxX - x) / 60000))
                : ""
            showHistoryState: true
            historyAvailable: root.domain.memory.historyAvailable
            graphs: root.memoryGraphSeries()
            Layout.fillWidth: true
            Layout.preferredHeight: 200
            Layout.minimumHeight: 160
        }

        StatTableRow {
            label: qsTr("RAM")
            valueText: `${root.domain.memory.usedMiB} / ${root.domain.memory.totalMiB} MiB`
            percent: root.domain.memory.percent
            rowColor: root.ramColor
            percentColor: root.percentColor(percent, root.ramColor, 85, 90)
        }

        StatTableRow {
            label: qsTr("Swap")
            valueText: root.domain.memory.swapTotalMiB > 0
                ? `${root.domain.memory.swapUsedMiB} / ${root.domain.memory.swapTotalMiB} MiB`
                : qsTr("Disabled")
            percent: root.domain.memory.swapTotalMiB > 0 ? root.domain.memory.swapPercent : -1
            rowColor: root.swapColor
            percentColor: root.percentColor(percent, root.swapColor, 85, 90)
        }
    }

    component GpuTelemetry: SemanticColumn {
        Layout.fillWidth: true

        SemanticLabel {
            role: SemanticLabel.Heading
            Layout.fillWidth: true
            text: root.domain.gpu.name
        }

        GraphView {
            active: root.visible
            yMin: 0
            yMax: 100
            xWindow: 120000
            xMarkerInterval: 60000
            xMarkerLabel: (x, view) => x < view.maxX
                ? qsTr("%1m").arg(Math.round((view.maxX - x) / 60000))
                : ""
            showHistoryState: true
            historyAvailable: root.domain.gpu.historyAvailable
            graphs: root.gpuGraphSeries()
            Layout.fillWidth: true
            Layout.preferredHeight: 220
            Layout.minimumHeight: 180
        }

        StatTableRow {
            label: qsTr("Compute")
            valueText: `${Math.round(root.domain.gpu.utilPercent)}%`
            percent: root.domain.gpu.utilPercent
            rowColor: root.gpuUsageColor
            percentColor: root.percentColor(percent, root.gpuUsageColor, 85, 90)
        }

        StatTableRow {
            label: qsTr("VRAM")
            valueText: `${root.domain.gpu.vramUsedMiB} / ${root.domain.gpu.vramTotalMiB} MiB`
            percent: root.domain.gpu.vramPercent
            rowColor: root.gpuVramColor
            percentColor: root.percentColor(percent, root.gpuVramColor, 85, 90)
        }
    }

    component StatTableRow: SemanticRow {
        Layout.fillWidth: true

        property string label: ""
        property string valueText: ""
        property real percent: 0
        property color rowColor: Config.styling.text0
        property color percentColor: Config.styling.text0
        readonly property bool important: percent >= 75

        Text {
            Layout.fillWidth: true
            text: parent.label
            color: parent.important ? parent.percentColor : parent.rowColor
            font.pixelSize: 13
            font.bold: parent.important
            elide: Text.ElideRight
        }

        Text {
            Layout.preferredWidth: 150
            horizontalAlignment: Text.AlignRight
            text: parent.valueText
            color: parent.rowColor
            font.pixelSize: 13
            font.bold: parent.important
            font.family: "monospace"
        }

        Text {
            Layout.preferredWidth: 48
            horizontalAlignment: Text.AlignRight
            text: parent.percent >= 0 ? `${Math.round(parent.percent)}%` : "-"
            color: parent.percentColor
            font.pixelSize: 13
            font.bold: true
        }
    }

    component HeaderMetric: SemanticRow {
        id: headerMetric

        property string label: ""
        property real value: 0
        property color metricColor: Config.styling.text0

        group: SemanticRow.Compact
        Layout.minimumHeight: 38

        Text {
            text: headerMetric.label
            color: headerMetric.metricColor
            font.pixelSize: 11
            font.bold: true
        }

        Item {
            Layout.preferredWidth: 38
            Layout.preferredHeight: 38

            UsageArc {
                anchors.fill: parent
                percent: headerMetric.value
                accentColor: headerMetric.metricColor
                trackColor: Config.colorWithOpacity(headerMetric.metricColor, 0.2)
                strokeWidth: 5
            }

            Text {
                anchors.fill: parent
                text: `${Math.round(headerMetric.value)}%`
                color: headerMetric.metricColor
                font.pixelSize: 9
                font.bold: true
                font.family: "monospace"
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
            }
        }
    }
}
