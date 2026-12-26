.pragma library

const paths = Object.freeze({
    add: "M 12 5 V 19 M 5 12 H 19",
    close: "M 6.5 6.5 L 17.5 17.5 M 17.5 6.5 L 6.5 17.5",
    rename: "M 4 20 L 5.2 15.2 L 15.8 4.6 Q 17 3.4 18.2 4.6 L 19.4 5.8 Q 20.6 7 19.4 8.2 L 8.8 18.8 Z M 13.8 6.6 L 17.4 10.2",
    duplicate: "M 8 8 H 19 Q 20 8 20 9 V 19 Q 20 20 19 20 H 9 Q 8 20 8 19 Z M 5 16 H 4 V 4 H 16 V 5",
    left: "M 14.5 6.5 L 9 12 L 14.5 17.5",
    right: "M 9.5 6.5 L 15 12 L 9.5 17.5",
    more: "M 6 12 H 6.5 M 11.75 12 H 12.25 M 17.5 12 H 18",
    search: "M 16 10 A 6 6 0 1 1 4 10 A 6 6 0 1 1 16 10 Z M 14.5 14.5 L 20 20",
    up: "M 12 19.5 V 4.5 M 6.5 10 L 12 4.5 L 17.5 10",
    down: "M 12 4.5 V 19.5 M 6.5 14 L 12 19.5 L 17.5 14",
    external: "M 13 5 H 19 V 11 M 19 5 L 9 15 M 19 14 V 19 H 5 V 5 H 10",
    play: "M 8 5 L 19 12 L 8 19 Z",
    pause: "M 9 5 V 19 M 15 5 V 19",
    frame: "M 4 4 H 20 V 20 H 4 Z M 8 8 H 16 V 16 H 8 Z"
})
function path(name) {
    return Object.prototype.hasOwnProperty.call(paths, name) ? paths[name] : paths.frame
}
