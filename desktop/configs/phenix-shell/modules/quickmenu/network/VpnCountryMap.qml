import QtQuick
import QtQuick.Layouts
import qs.components
import qs.services
import "VpnMapData.js" as Geo
import "VpnCityPoints.js" as CityGeo

ColumnLayout {
    id: root

    required property var destinations
    property string selectedId: ""
    property string connectedCountry: ""
    property var focusedCountry: null
    property var cityDestinations: []
    property string currentCity: ""
    property bool cityConnected: false
    property string hoveredCity: ""
    signal citySelected(var destination)
    signal countrySelected(var destination)
    signal browseCountry(var destination)

    readonly property var regions: [
        {label: qsTr("World"), bounds: [-180, -59, 180, 83]},
        {label: qsTr("Europe"), bounds: [-28, 32, 46, 73]},
        {label: qsTr("Americas"), bounds: [-172, -56, -34, 77]},
        {label: qsTr("Africa"), bounds: [-25, -35, 57, 38]},
        {label: qsTr("Asia-Pacific"), bounds: [25, -49, 180, 74]}
    ]
    property int region: 0
    property string hoveredCode: ""
    readonly property string focusedCode: focusedCountry ? (lookup[normalize(focusedCountry.name)]
        || lookup[normalize(focusedCountry.value)] || "") : ""
    readonly property var cityPoints: {
        const cities = CityGeo.places[focusedCode];
        if (!cities) return [];
        const result = [];
        for (const destination of cityDestinations) {
            const point = cities[cityKey(destination.city)];
            if (Array.isArray(point)) result.push({ destination, point });
        }
        return result;
    }
    readonly property var focusedGeometry: Geo.countries.find(entry => entry[0] === focusedCode)
    readonly property var bounds: {
        const country = focusedGeometry;
        if (!country) return regions[region].bounds;
        // Frame the main land mass around the country's marker, ignoring distant territories.
        const lon = country[2], lat = country[3];
        let west = lon - 2, east = lon + 2, south = lat - 2, north = lat + 2;
        for (const ring of country[4]) {
            for (let i = 0; i < ring.length; i += 2) {
                const x = mapLongitude(ring[i]);
                if (Math.abs(x - lon) > 40 || Math.abs(ring[i + 1] - lat) > 23) continue;
                west = Math.min(west, x);
                east = Math.max(east, x);
                south = Math.min(south, ring[i + 1]);
                north = Math.max(north, ring[i + 1]);
            }
        }
        for (const city of cityPoints) {
            const x = mapLongitude(city.point[0]);
            west = Math.min(west, x);
            east = Math.max(east, x);
            south = Math.min(south, city.point[1]);
            north = Math.max(north, city.point[1]);
        }
        // Preserve the country's proportions in the wide panel.
        const centerX = (west + east) / 2, centerY = (south + north) / 2;
        const aspect = Math.max(1, width / 172) / Math.max(0.35, Math.cos(centerY * Math.PI / 180));
        const halfY = Math.max((north - south) * .69, (east - west) * .69 / aspect);
        return [centerX - halfY * aspect, centerY - halfY, centerX + halfY * aspect, centerY + halfY];
    }
    property string lastPointedCode: ""
    readonly property var lookup: {
        const names = Object.create(null);
        for (const country of Geo.countries) {
            for (const name of country[1])
                names[normalize(name)] = country[0];
        }
        return Object.assign(names, {"usa": "US", "us": "US", "uk": "GB", "greatbritain": "GB",
            "republicofkorea": "KR", "korea": "KR", "turkiye": "TR", "hongkong": "HK",
            "taiwan": "TW", "czechrepublic": "CZ", "northmacedonia": "MK", "moldova": "MD",
            "uae": "AE", "vietnam": "VN"});
    }
    readonly property var byCode: {
        const result = Object.create(null);
        for (const d of destinations) {
            if (d.kind !== "country") continue;
            const code = lookup[normalize(d.name)] || lookup[normalize(d.value)];
            if (code && code !== "-99")
                result[code] = d;
        }
        return result;
    }
    readonly property string connectedCode: lookup[normalize(connectedCountry)] || ""
    readonly property string chosenCode: Object.keys(byCode).find(code => byCode[code].id === selectedId) || ""
    readonly property color enabledLand: Config.styling.bg5
    readonly property color disabledLand: Config.styling.bg3
    readonly property color borderPaint: Config.styling.bg1
    readonly property color selectedPaint: Config.colors.blue
    readonly property color connectedPaint: Config.styling.good
    readonly property color hoveredPaint: Config.styling.text1

    function normalize(value) {
        return String(value || "").toLowerCase().replace(/[^a-z0-9]/g, "");
    }

    function cityKey(value) {
        return String(value || "").toLowerCase().normalize("NFD").replace(/[\u0300-\u036f\s_.'’\-]+/g, "");
    }

    function mapLongitude(lon) {
        if (!focusedGeometry) return lon;
        const center = focusedGeometry[2];
        return center + (lon - center + 540) % 360 - 180;
    }

    onCityPointsChanged: { hoveredCity = ""; map?.requestPaint(); }
    onCurrentCityChanged: map?.requestPaint()
    onCityConnectedChanged: map?.requestPaint()
    onHoveredCityChanged: map?.requestPaint()
    onByCodeChanged: map?.requestPaint()
    onBoundsChanged: { hoveredCode = ""; lastPointedCode = ""; map?.requestPaint(); }
    onChosenCodeChanged: map?.requestPaint()
    onConnectedCodeChanged: map?.requestPaint()
    onHoveredCodeChanged: map?.requestPaint()
    onEnabledLandChanged: map?.requestPaint()
    onDisabledLandChanged: map?.requestPaint()
    onBorderPaintChanged: map?.requestPaint()
    onSelectedPaintChanged: map?.requestPaint()
    onConnectedPaintChanged: map?.requestPaint()
    onHoveredPaintChanged: map?.requestPaint()

    RowLayout {
        visible: !root.focusedCountry
        Layout.fillWidth: true
        spacing: 3
        Repeater {
            model: root.regions
            delegate: SmallButton {
                required property var modelData
                required property int index
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: modelData.label
                implicitHeight: 25
                active: root.region === index
                onClicked: root.region = index
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: root.focusedCountry ? 172 : 144
        color: Config.styling.bg2
        border.color: Config.styling.bg4
        clip: true

        Canvas {
            id: map
            objectName: "vpnCountryMap"
            anchors.fill: parent
            anchors.margins: 1

            function project(lon, lat) {
                const b = root.bounds;
                return Qt.point((root.mapLongitude(lon) - b[0]) * width / (b[2] - b[0]),
                    (b[3] - lat) * height / (b[3] - b[1]));
            }

            property var cityLabels: []

            function cityPosition(name) {
                const key = root.cityKey(name);
                const city = root.cityPoints.find(entry => root.cityKey(entry.destination.city) === key);
                return city ? project(city.point[0], city.point[1]) : null;
            }

            function cityAt(x, y) {
                let nearest = null, distance2 = 14 ** 2;
                for (const entry of root.cityPoints) {
                    const point = project(entry.point[0], entry.point[1]);
                    const d2 = (x - point.x) ** 2 + (y - point.y) ** 2;
                    if (d2 < distance2) {
                        distance2 = d2;
                        nearest = entry.destination;
                    }
                }
                if (nearest) return nearest;
                return cityLabels.find(label => x >= label.x && x <= label.x + label.width
                    && y >= label.y && y <= label.y + label.height)?.destination || null;
            }

            function paintCities(context) {
                context.font = "11px sans-serif";
                context.textBaseline = "middle";
                const entries = root.cityPoints.map(({ destination, point }) => ({
                    destination,
                    point: project(point[0], point[1]),
                    current: root.cityKey(destination.city) === root.cityKey(root.currentCity),
                    hovered: destination.city === root.hoveredCity
                })).sort((a, b) => Number(b.hovered) - Number(a.hovered) || Number(b.current) - Number(a.current));
                const labels = [];
                for (const { destination, point, current, hovered } of entries) {
                    const ink = current && root.cityConnected ? root.connectedPaint
                        : hovered ? Config.styling.text0 : root.selectedPaint;
                    context.beginPath();
                    context.arc(point.x, point.y, current || hovered ? 5 : 4, 0, 2 * Math.PI);
                    context.fillStyle = ink;
                    context.fill();
                    context.strokeStyle = Config.styling.bg0;
                    context.lineWidth = 1.5;
                    context.stroke();

                    const w = Math.ceil(context.measureText(destination.label).width) + 10, h = 16;
                    const sites = [[point.x + 8, point.y - h / 2], [point.x - w - 8, point.y - h / 2],
                        [point.x - w / 2, point.y - h - 7], [point.x - w / 2, point.y + 7]];
                    for (const [x, y] of sites) {
                        if (x < 2 || y < 2 || x + w > width - 2 || y + h > height - 2) continue;
                        if (labels.some(r => x < r.x + r.width + 2 && x + w + 2 > r.x
                                && y < r.y + r.height + 2 && y + h + 2 > r.y)) continue;
                        if (entries.some(other => other.point.x >= x - 5 && other.point.x <= x + w + 5
                                && other.point.y >= y - 5 && other.point.y <= y + h + 5)) continue;
                        labels.push({ x, y, width: w, height: h, destination });
                        context.fillStyle = Config.styling.bg1;
                        context.fillRect(x, y, w, h);
                        context.fillStyle = current ? ink : Config.styling.text0;
                        context.fillText(destination.label, x + 5, y + h / 2);
                        break;
                    }
                }
                cityLabels = labels;
            }

            function contains(ring, lon, lat) {
                let inside = false;
                for (let i = 0, j = ring.length - 2; i < ring.length; j = i, i += 2) {
                    const x = ring[i], y = ring[i + 1], sx = ring[j], sy = ring[j + 1];
                    if ((y > lat) !== (sy > lat) && lon < (sx - x) * (lat - y) / (sy - y) + x)
                        inside = !inside;
                }
                return inside;
            }

            function countryAt(x, y) {
                const b = root.bounds;
                const lon = b[0] + x / width * (b[2] - b[0]);
                const lat = b[3] - y / height * (b[3] - b[1]);
                // A tiny marker remains pickable for small or highly simplified islands.
                let nearest = "", radius2 = root.region === 0 ? 16 : 36;
                for (const country of Geo.countries) {
                    const code = country[0];
                    if (!root.byCode[code]) continue;
                    const marker = project(country[2], country[3]);
                    if (marker.x < 0 || marker.y < 0 || marker.x > width || marker.y > height)
                        continue;
                    const d2 = (marker.x - x) ** 2 + (marker.y - y) ** 2;
                    if (d2 < radius2) { nearest = code; radius2 = d2; }
                }
                if (nearest) return nearest;
                for (const country of Geo.countries) {
                    if (root.byCode[country[0]] && country[4].some(ring => contains(ring, lon, lat)))
                        return country[0];
                }
                return "";
            }

            onPaint: {
                const context = getContext("2d");
                context.clearRect(0, 0, width, height);
                context.lineWidth = 0.6;
                context.strokeStyle = root.borderPaint;
                for (const country of Geo.countries) {
                    const code = country[0], selectable = !!root.byCode[code];
                    const state = root.focusedCountry ? (code === root.focusedCode ? root.enabledLand : root.disabledLand)
                        : code === root.connectedCode ? root.connectedPaint : code === root.chosenCode
                            ? root.selectedPaint : code === root.hoveredCode ? root.hoveredPaint : root.enabledLand;
                    context.fillStyle = selectable ? state : root.disabledLand;
                    for (const ring of country[4]) {
                        context.beginPath();
                        const start = project(ring[0], ring[1]);
                        if (root.focusedCountry && ring.some((lon, i) => i > 1 && i % 2 === 0
                                && Math.abs(root.mapLongitude(lon) - root.mapLongitude(ring[i - 2])) > 180)) continue;
                        context.moveTo(start.x, start.y);
                        for (let i = 2; i < ring.length; i += 2) {
                            const position = project(ring[i], ring[i + 1]);
                            context.lineTo(position.x, position.y);
                        }
                        context.closePath();
                        context.fill();
                        context.stroke();
                    }
                }
                if (root.focusedCountry) {
                    paintCities(context);
                    return;
                }
                cityLabels = [];
                for (const country of Geo.countries) {
                    const code = country[0];
                    if (!root.byCode[code]) continue;
                    const center = project(country[2], country[3]);
                    context.fillStyle = code === root.connectedCode ? root.connectedPaint
                        : code === root.chosenCode ? root.selectedPaint : root.hoveredPaint;
                    context.beginPath();
                    context.arc(center.x, center.y, code === root.chosenCode ? 3 : 1.65, 0, 2 * Math.PI);
                    context.fill();
                }
            }

            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                hoverEnabled: true
                cursorShape: root.hoveredCode !== "" || root.hoveredCity !== "" ? Qt.PointingHandCursor : Qt.ArrowCursor
                onPositionChanged: mouse => {
                    if (root.focusedCountry) {
                        root.hoveredCity = map.cityAt(mouse.x, mouse.y)?.city || "";
                        return;
                    }
                    root.hoveredCode = map.countryAt(mouse.x, mouse.y);
                    if (root.hoveredCode !== "") root.lastPointedCode = root.hoveredCode;
                }
                onPressAndHold: mouse => {
                    if (root.focusedCountry) {
                        mouse.accepted = false;
                        return;
                    }
                    const destination = root.byCode[map.countryAt(mouse.x, mouse.y)];
                    if (mouse.button === Qt.LeftButton && destination)
                        root.browseCountry(destination);
                }
                onExited: {
                    root.hoveredCode = "";
                    root.hoveredCity = "";
                }
                onClicked: mouse => {
                    if (root.focusedCountry) {
                        const city = map.cityAt(mouse.x, mouse.y);
                        if (city && mouse.button === Qt.LeftButton)
                            root.citySelected(city);
                        return;
                    }
                    const destination = root.byCode[map.countryAt(mouse.x, mouse.y)];
                    if (!destination) return;
                    if (mouse.button === Qt.RightButton)
                        root.browseCountry(destination);
                    else
                        root.countrySelected(destination);
                }
            }
        }
    }

    RowLayout {
        visible: !root.focusedCountry
        Layout.fillWidth: true

        Text {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            text: root.byCode[root.hoveredCode || root.lastPointedCode]?.label
                || qsTr("Click to connect · Right-click or hold for cities")
            color: Config.styling.text1
            font.pixelSize: 11
            elide: Text.ElideRight
        }

        SmallButton {
            objectName: "vpnMapCities"
            visible: !!root.byCode[root.lastPointedCode]
            text: qsTr("Cities ›")
            accessibleName: qsTr("Browse cities in %1").arg(root.byCode[root.lastPointedCode]?.label || "")
            onClicked: root.browseCountry(root.byCode[root.lastPointedCode])
        }
    }
}
