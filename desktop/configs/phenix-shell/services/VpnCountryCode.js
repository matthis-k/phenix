.pragma library
.import "VpnMapData.js" as Geo

function normalize(value) {
    return String(value || "").toLowerCase().normalize("NFD").replace(/[^a-z0-9]/g, "");
}

const names = (() => {
    const lookup = Object.create(null);
    for (const country of Geo.countries) {
        for (const name of country[1]) lookup[normalize(name)] = country[0];
    }
    return Object.assign(lookup, {
        usa: "US", us: "US", uk: "GB", greatbritain: "GB", republicofkorea: "KR", korea: "KR",
        turkiye: "TR", hongkong: "HK", taiwan: "TW", czechrepublic: "CZ", northmacedonia: "MK",
        moldova: "MD", uae: "AE", vietnam: "VN"
    });
})();

function forName(country) {
    return names[normalize(country)] || "";
}
