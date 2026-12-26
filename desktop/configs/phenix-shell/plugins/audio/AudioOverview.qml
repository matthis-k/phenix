import QtQuick
import QtQuick.Layouts
import qs.components

// The volume and the current player.
SemanticColumn {
    id: root
    required property AudioDomain domain
    property var page

    function layoutReport() { return domain.playback.layoutReport(); }

    OverviewLevel {
        domain: root.domain
        compactLayout: root.page?.compactLayout ?? false
        navigationAvailable: !!root.page?.screenState
        onOpenRequested: tab => root.page.openDetails(tab)
        onMuteRequested: root.domain.muteRequested()
        onValueRequested: value => root.domain.valueModified(value)
    }

    MediaPlayerCard {
        objectName: "quickSettingsNowPlaying"
        Layout.fillWidth: true
        implicitHeight: root.page?.tileHeight ?? 0
        compact: true
        playback: root.domain.playback.primary
        extraPlayers: root.domain.playback.extraPlayers
        monitoring: root.page?.visible ?? false
        onDetailsRequested: root.page.openDetails(root.domain.page)
    }
}
