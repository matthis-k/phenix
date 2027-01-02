import QtQuick

// A swatch of paper with the lattices of a page pattern. Spacing is in document units, drawn smaller
// so that several lines fit while the steps stay easy to tell apart.
Canvas {
    required property var source
    required property color paper
    required property var layers
    property real drawScale:.45
    onPaperChanged:requestPaint()
    onLayersChanged:requestPaint()
    onWidthChanged:requestPaint()
    onHeightChanged:requestPaint()
    onPaint:{
        const c=getContext("2d")
        c.fillStyle=paper;c.fillRect(0,0,width,height)
        c.lineWidth=1
        // Every lattice starts half a cell of the first one from the corner,
        // so that lines of several lattices meet as they do on the page.
        const pitch=side=>Math.max(3,side*drawScale)
        const startX=layers.length?pitch(layers[0].x)/2:0,startY=layers.length?pitch(layers[0].y)/2:0
        for(const layer of layers)draw(c,layer.pattern,pitch(layer.x),pitch(layer.y),startX,startY,source.layerColor(layer,paper))
    }
    function draw(c,pattern,pitchX,pitchY,startX,startY,color) {
        c.strokeStyle=color;c.fillStyle=color
        c.beginPath()
        if(pattern===4){
            for(let y=startY;y<height;y+=pitchY)
                for(let x=startX;x<width;x+=pitchX)c.fillRect(x,y,1.5,1.5)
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
            for(let y=startY;y<height;y+=pitchY){c.moveTo(0,y);c.lineTo(width,y)}
            if(pattern===2)for(let x=startX;x<width;x+=pitchX){c.moveTo(x,0);c.lineTo(x,height)}
        }
        c.stroke()
    }
}
