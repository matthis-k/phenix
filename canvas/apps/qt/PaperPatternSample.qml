import QtQuick

// A swatch of ruled paper. Spacing is in document units, drawn smaller
// so that several lines fit while the steps stay easy to tell apart.
Canvas {
    required property color paper
    required property color rule
    required property int pattern
    property real spacingX:32
    property real spacingY:32
    property real drawScale:.45
    readonly property real pitchX:Math.max(3,spacingX*drawScale)
    readonly property real pitchY:Math.max(3,spacingY*drawScale)
    onPaperChanged:requestPaint()
    onRuleChanged:requestPaint()
    onPatternChanged:requestPaint()
    onPitchXChanged:requestPaint()
    onPitchYChanged:requestPaint()
    onWidthChanged:requestPaint()
    onHeightChanged:requestPaint()
    onPaint:{
        const c=getContext("2d")
        c.fillStyle=paper;c.fillRect(0,0,width,height)
        c.strokeStyle=rule;c.fillStyle=rule;c.lineWidth=1
        if(pattern===0)return
        c.beginPath()
        if(pattern===4){
            for(let y=pitchY/2;y<height;y+=pitchY)
                for(let x=pitchX/2;x<width;x+=pitchX)c.fillRect(x,y,1.5,1.5)
        }else if(pattern===3){
            const dy=Math.sqrt(3)*pitchX/2
            for(let r=-1;r*dy<height+dy;r++)
                for(let x=-pitchX;x<width+pitchX;x+=3*pitchX){
                    const cx=x+(r%2?1.5*pitchX:0),cy=r*dy
                    for(let i=0;i<6;i++){
                        const a=Math.PI*i/3
                        if(i===0)c.moveTo(cx+pitchX*Math.cos(a),cy)
                        else c.lineTo(cx+pitchX*Math.cos(a),cy+pitchX*Math.sin(a))
                    }
                    c.closePath()
                }
        }else{
            for(let y=pitchY/2;y<height;y+=pitchY){c.moveTo(0,y);c.lineTo(width,y)}
            if(pattern===2)for(let x=pitchX/2;x<width;x+=pitchX){c.moveTo(x,0);c.lineTo(x,height)}
        }
        c.stroke()
    }
}
