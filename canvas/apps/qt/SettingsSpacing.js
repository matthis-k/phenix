.pragma library

// Logical pixels. Inner spacing is deliberately smaller than between settings.
var related = 2
var inline = 6
var setting = 10
var section = 16

// Keep equal-width cards and balance rows: four choices on a pane that fits
// three read better as 2 + 2. Five choices use 3 + 2.
function choiceColumns(count, width) {
    if (count < 2) return 1
    const capacity = Math.max(1, Math.min(count, Math.floor((width + inline) / (76 + inline))))
    return Math.ceil(count / Math.ceil(count / capacity))
}
