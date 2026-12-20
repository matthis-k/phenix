import QtQuick
import QtQuick.Layouts
import qs.services

// Presentation only: a QsMenuHandle can come from any DBusMenu provider.
FocusScope {
    id: root

    property bool menuOpen: false
    property int maximumWidth: 304
    // Coordinates in the parent window; they are independent of popup size.
    property real anchorRight: maximumWidth
    property int edgeInset: Config.spacing.xs
    property int maximumHeight: 420
    property int preferredColumnWidth: 286
    signal closeRequested

    readonly property int gutter: Config.spacing.xxs
    readonly property real usableWidth: Math.max(1, maximumWidth - edgeInset * 2)
    readonly property real columnWidth: Math.min(preferredColumnWidth, usableWidth)
    readonly property real stride: columnWidth + gutter
    readonly property int rootX: Math.round(Math.max(edgeInset, Math.min(anchorRight - columnWidth,
        maximumWidth - edgeInset - columnWidth)))
    readonly property int rightSlots: Math.max(0, Math.floor((maximumWidth - edgeInset - rootX - columnWidth) / stride))
    readonly property int leftSlots: Math.max(0, Math.floor((rootX - edgeInset) / stride))
    // Latch the side on open; the native popup envelope stays put for the session.
    property var cascadeDirection: null
    readonly property int preferredDirection: rightSlots > 0 ? 1 : leftSlots > 0 ? -1 : 0
    readonly property int direction: cascadeDirection ?? preferredDirection
    readonly property int capacity: 1 + (direction > 0 ? rightSlots : direction < 0 ? leftSlots : 0)
    // Reserve room once for every column that fits on the chosen side.
    // The visible stack grows inside this envelope without resizing an xdg_popup.
    readonly property int popupWidth: Math.max(1, Math.ceil(capacity * stride - gutter))
    readonly property int popupAnchorX: Math.round(rootX + (direction < 0 ? columnWidth - popupWidth : 0))
    property var pages: []
    readonly property int foremost: pages.length - 1
    readonly property int firstVisible: Math.max(0, foremost - capacity + 1)
    readonly property int visibleCount: Math.max(0, foremost - firstVisible + 1)

    implicitWidth: Math.max(0, visibleCount * (columnWidth + gutter) - gutter)
    implicitHeight: {
        let height = 0;
        for (let i = firstVisible; i < pages.length; ++i)
            height = Math.max(height, pages[i].y + pages[i].height);
        return height;
    }

    function replaceBranch(last, replacement = null) {
        const discarded = pages.slice(last + 1);
        const retained = pages.slice(0, last + 1);
        // Publish the replacement in one update: no transient smaller popup.
        pages = replacement ? retained.concat(replacement) : retained;
        for (let i = discarded.length - 1; i >= 0; --i)
            discarded[i].destroy();
    }

    function resetMenu() {
        replaceBranch(-1);
        cascadeDirection = null;
    }

    function openMenu(handle, title, relativeY = 0) {
        resetMenu();
        cascadeDirection = preferredDirection;
        openSubmenu(-1, handle, title, relativeY);
    }

    function openSubmenu(level, handle, title, relativeY, byKey = false) {
        if (!handle || !menuOpen) return;
        if (pages[level + 1]?.menuHandle === handle) {
            if (byKey) pages[level + 1].focusFirst();
            return;
        }
        const page = menuPage.createObject(root, {
            playingIndex: level + 1,
            menuHandle: handle,
            title: title,
            relativeY: relativeY
        });
        if (page) {
            replaceBranch(level, page);
            if (byKey) page.focusFirst();
            else page.focusBack();
        }
    }

    function back(level = foremost) {
        if (level <= 0) {
            closeRequested();
            return;
        }
        const previousChild = pages[level]?.menuHandle;
        replaceBranch(level - 1);
        if (!pages[foremost]?.focusEntry(previousChild))
            focusTop();
    }

    function focusTop() {
        pages[foremost]?.focusBack();
    }

    onMenuOpenChanged: {
        if (menuOpen) Qt.callLater(() => { if (menuOpen) focusTop(); });
        else resetMenu();
    }

    Keys.onEscapePressed: event => { event.accepted = true; root.back(); }
    Keys.onLeftPressed: event => { if (root.foremost > 0) { event.accepted = true; root.back(); } }
    Keys.onBackPressed: event => { event.accepted = true; root.back(); }

    component MenuFrame: PanelSurface {
        id: frame

        property int playingIndex: -1
        property int relativeY: 0
        property string title
        property string caption
        property alias content: frameLoader.sourceComponent
        readonly property bool canClose: frame.playingIndex <= 0

        function focusBack() { backButton.forceActiveFocus(); }
        function focusFirst() { if (!frameLoader.item?.focusBoundary(false)) focusBack(); }
        function focusEntry(handle) { return frameLoader.item?.focusEntry(handle) ?? false; }

        x: (root.direction < 0 ? root.foremost - playingIndex : playingIndex - root.firstVisible) * root.stride
        y: root.visibleCount > 1 ? Math.max(0, Math.min(relativeY, root.maximumHeight - height)) : 0
        width: root.columnWidth
        height: Math.min(root.maximumHeight, layout.implicitHeight + Config.spacing.xs * 2)
        visible: root.menuOpen && playingIndex >= root.firstVisible && playingIndex <= root.foremost

        border.color: Config.styling.bg4
        border.width: 1

        ColumnLayout {
            id: layout
            anchors.fill: parent
            anchors.margins: Config.spacing.xs
            spacing: Config.spacing.xs

            RowLayout {
                Layout.fillWidth: true
                spacing: Config.spacing.xs

                DashboardIconButton {
                    id: backButton
                    objectName: "trayBack:" + frame.playingIndex
                    surfaceRadius: Config.styling.nestedRadius(frame.radius, layout.anchors.margins)
                    iconName: frame.canClose ? "window-close-symbolic" : "go-previous-symbolic"
                    implicitWidth: 30
                    implicitHeight: 30
                    accessibleName: frame.canClose ? qsTr("Close menu") : qsTr("Back")
                    toolTipText: accessibleName
                    Keys.onDownPressed: event => { event.accepted = true; frame.focusFirst(); }
                    onClicked: root.back(frame.playingIndex)
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    SemanticLabel {
                        role: SemanticLabel.Heading
                        objectName: "trayTitle:" + frame.playingIndex
                        Layout.fillWidth: true
                        text: frame.title
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                    }

                    SemanticLabel {
                        role: SemanticLabel.Caption
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: frame.caption
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                    }
                }
            }

            Rectangle {
                implicitHeight: 1
                Layout.fillWidth: true
                color: Config.styling.bg4
            }

            Loader {
                id: frameLoader
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredHeight: item?.naturalHeight ?? 0
            }
        }
    }

    Component {
        id: menuPage

        MenuFrame {
            id: page
            required property var menuHandle
            caption: playingIndex > 0 ? root.pages[0]?.title || "" : ""

            content: DbusMenuLevel {
                menuHandle: page.menuHandle
                currentChild: root.pages[page.playingIndex + 1]?.menuHandle || null
                cascades: root.capacity > 1
                onOpenSubmenu: (handle, title, entryY, byKey) => root.openSubmenu(page.playingIndex, handle, title,
                    mapToItem(root, 0, entryY).y, byKey)
                onTrigger: entry => {
                    entry.triggered();
                    root.closeRequested();
                }
            }

            onMenuHandleChanged: {
                if (!menuHandle && root.pages.includes(page)) {
                    const last = playingIndex - 1;
                    Qt.callLater(() => {
                        if (root.pages.includes(page)) {
                            root.replaceBranch(last);
                            root.focusTop();
                        }
                    });
                }
            }
        }
    }
}
