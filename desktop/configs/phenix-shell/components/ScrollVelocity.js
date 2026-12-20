.pragma library

// Estimate content velocity from the final part of the actual scroll gesture.
// A pause, a slow movement or a direction reversal must not produce a long tail.
const historyMs = 85
const minVelocity = 180 // logical pixels per second

function record(history, position, time) {
    let last = history[history.length - 1]
    if (last && time < last.time)
        history = []
    else if (last && time === last.time)
        history = history.slice(0, -1)

    last = history[history.length - 1]
    const before = history[history.length - 2]
    if (before && last && (position - last.position) * (last.position - before.position) < 0)
        history = [last]

    const next = history.filter(sample => time - sample.time <= historyMs)
    next.push({ position: position, time: time })
    return next.slice(-12)
}

function releaseVelocity(history, time, maximumVelocity) {
    if (history.length < 2)
        return 0
    const first = history[0]
    const last = history[history.length - 1]
    const duration = last.time - first.time
    const age = time - last.time
    if (duration < 12 || age < 0 || age >= historyMs)
        return 0

    const distance = last.position - first.position
    if (Math.abs(distance) < 8)
        return 0
    const velocity = distance * 1000 / duration * (1 - age / historyMs)
    if (Math.abs(velocity) < minVelocity)
        return 0
    return Math.max(-maximumVelocity, Math.min(maximumVelocity, velocity))
}
