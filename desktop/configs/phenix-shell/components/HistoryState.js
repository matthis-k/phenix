.pragma library

// A drawable history needs two finite samples in the same visible series
// at distinct times. In particular, zero is a valid measurement.
function state(available, series, minX, maxX) {
    if (!available)
        return "unavailable";
    if (!series.length)
        return "hidden";
    for (const points of series) {
        let first = null;
        for (const point of points) {
            if (!point || !Number.isFinite(point.x) || !Number.isFinite(point.y)
                    || point.x < minX || point.x > maxX)
                continue;
            if (first === null)
                first = point.x;
            else if (first !== point.x)
                return "ready";
        }
    }
    return "collecting";
}
