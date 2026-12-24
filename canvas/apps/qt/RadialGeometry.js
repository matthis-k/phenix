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

function annulus(ctx, center, start, end, inner, outer, fill, outline, weight) {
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
    } else {
        ctx.arc(center,center,outer,rad(start),rad(end),false)
        ctx.arc(center,center,inner,rad(end),rad(start),true)
        ctx.closePath()
    }
    ctx.fillStyle=fill
    ctx.fill()
    if(outline){ctx.strokeStyle=outline;ctx.lineWidth=weight;ctx.stroke()}
}

// Paint below the actual sectors. The opaque plate stops document ink
// showing through their seams; the halo changes nothing outside the wheel.
function backplate(ctx, center, start, end, inner, outer, plate, rim, shadow, shadowClear, halo=26) {
    if (end <= start || outer <= inner) return
    const radius=outer+3
    if (halo>3) {
        const fade=outer+halo
        const gradient=ctx.createRadialGradient(center,center,radius,center,center,fade)
        gradient.addColorStop(0,shadow)
        gradient.addColorStop(1,shadowClear)
        annulus(ctx,center,start,end,inner,fade,gradient,null,0)
    }
    annulus(ctx,center,start,end,inner,radius,plate,rim,1.8)
}

// Entries are not necessarily ordered (the palette lays out in reverse).
function bandSpan(entries) {
    if (!entries.length) return null
    return {
        start:Math.min(...entries.map(entry=>entry.start)),
        end:Math.max(...entries.map(entry=>entry.end)),
        inner:Math.min(...entries.map(entry=>entry.inner)),
        outer:Math.max(...entries.map(entry=>entry.outer)),
    }
}
