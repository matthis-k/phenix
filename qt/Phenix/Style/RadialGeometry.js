.pragma library

// Only separate neighboring wedges. A complete ring has no angular edge.
function inset(start, end, gap) {
    return end-start >= 360-1e-8 ? 0 : gap
}

// Prefer lining up outer child edges with the parent when the natural
// child arc is already close. Large branches keep comfortable targets,
// and very short branches don't stretch across a much wider parent.
function childSpan(parentSpan, count, preferredStep) {
    const natural = Math.min(360, count * preferredStep)
    if (!Number.isFinite(parentSpan) || parentSpan <= 0 || parentSpan > 360)
        return natural
    const ratio = parentSpan / natural
    return ratio >= .9 && ratio <= 1.25 ? parentSpan : natural
}

function annulus(ctx, center, start, end, inner, outer, fill, outline, weight, corner = 0) {
    if (end <= start || outer <= inner) return
    const rad = a => (a-90)*Math.PI/180
    ctx.beginPath()
    if (end-start >= 360-1e-8) {
        // Separate closed contours remove the invisible radial join as
        // well as the gap, so stroking the rim cannot paint a seam.
        function circle(r,direction) {
            const c=center,k=0.5522847498307936*r,s=direction
            ctx.moveTo(c+r,c)
            ctx.bezierCurveTo(c+r,c+s*k,c+k,c+s*r,c,c+s*r)
            ctx.bezierCurveTo(c-k,c+s*r,c-r,c+s*k,c-r,c)
            ctx.bezierCurveTo(c-r,c-s*k,c-k,c-s*r,c,c-s*r)
            ctx.bezierCurveTo(c+k,c-s*r,c+r,c-s*k,c+r,c)
            ctx.closePath()
        }
        circle(outer,1)
        circle(inner,-1)
    } else if (corner > 0 && inner > 0) {
        const a = rad(start), b = rad(end)
        const r = Math.min(corner, (outer - inner) / 2, inner * (b - a) / 3)
        const out = r / outer, inside = r / inner
        const point = (radius, angle) => [center + radius * Math.cos(angle), center + radius * Math.sin(angle)]
        const line = (radius, angle) => ctx.lineTo(...point(radius, angle))
        const bend = (controlRadius, controlAngle, radius, angle) =>
            ctx.quadraticCurveTo(...point(controlRadius, controlAngle), ...point(radius, angle))
        ctx.moveTo(...point(outer, a + out))
        ctx.arc(center, center, outer, a + out, b - out, false)
        bend(outer, b, outer - r, b)
        line(inner + r, b)
        bend(inner, b, inner, b - inside)
        ctx.arc(center, center, inner, b - inside, a + inside, true)
        bend(inner, a, inner + r, a)
        line(outer - r, a)
        bend(outer, a, outer, a + out)
        ctx.closePath()
    } else {
        ctx.arc(center,center,outer,rad(start),rad(end),false)
        ctx.arc(center,center,inner,rad(end),rad(start),true)
        ctx.closePath()
    }
    ctx.fillStyle=fill
    ctx.fill()
    if(outline){ctx.strokeStyle=outline;ctx.lineWidth=weight;ctx.stroke()}
}

function normalize(angle) { return ((angle % 360) + 360) % 360 }

// Visual layout only: both pointer adapters and rendering consume these sectors.
function layoutRing(items, inner, outer, target, parent) {
    if (!items.length || outer <= inner) return []
    const r = (inner + outer) / 2
    const preferred = Math.max(24, 2 * Math.asin(Math.min(1, target / (2 * r))) * 180 / Math.PI)
    const span = parent ? childSpan(parent.end - parent.start, items.length, preferred) : 360
    const step = span / items.length
    const origin = parent ? parent.mid - span / 2 : 0
    return items.map((item, index) => ({
        item, index, inner, outer, start: origin + index * step,
        end: origin + (index + 1) * step, mid: origin + (index + .5) * step
    }))
}

function hit(sectors, x, y, center, gap = 0) {
    const dx = x - center, dy = y - center
    const radius = Math.hypot(dx, dy)
    const angle = normalize(Math.atan2(dy, dx) * 180 / Math.PI + 90)
    for (const sector of sectors) {
        const a = normalize(angle - sector.start)
        const edge = inset(sector.start, sector.end, gap)
        if (radius >= sector.inner && radius < sector.outer &&
                a >= edge && a < sector.end - sector.start - edge)
            return sector
    }
    return null
}

function fitSquare(anchor, bounds, diameter) {
    const side = Math.max(0, Math.min(diameter, bounds.width, bounds.height))
    return {
        x: Math.max(bounds.x, Math.min(anchor.x - side / 2, bounds.x + bounds.width - side)),
        y: Math.max(bounds.y, Math.min(anchor.y - side / 2, bounds.y + bounds.height - side)),
        side
    }
}

function labelBox(a, b, halfHeight, inner, outer, center) {
    const t = ((a + b) / 2 - 90) * Math.PI / 180
    const ux = Math.cos(t), uy = Math.sin(t)
    const cosHalf = Math.cos(Math.min(89, (b - a) / 2 - 2) * Math.PI / 180)
    function fits(x, y, w) {
        if (Math.hypot(Math.max(0, Math.abs(x) - w), Math.max(0, Math.abs(y) - halfHeight)) < inner + 3)
            return false
        for (const dx of [-w, w]) for (const dy of [-halfHeight, halfHeight]) {
            const px = x + dx, py = y + dy, r = Math.hypot(px, py)
            if (r > outer - 3 || (b - a < 360 && px * ux + py * uy < r * cosHalf)) return false
        }
        return true
    }
    let halfWidth = 0, radius = (inner + outer) / 2
    for (let r = inner + halfHeight; r <= outer - halfHeight; r += 3) {
        let lo = 0, hi = 70
        if (!fits(ux * r, uy * r, 0)) continue
        for (let j = 0; j < 8; j++) {
            const m = (lo + hi) / 2
            if (fits(ux * r, uy * r, m)) lo = m
            else hi = m
        }
        if (lo > halfWidth) { halfWidth = lo; radius = r }
    }
    return { x: center + ux * radius, y: center + uy * radius, halfWidth }
}
