#version 440
layout(location=0) in vec2 paper;
layout(location=1) in vec2 vContact;
layout(location=2) flat in float vLength;
layout(location=3) flat in vec4 vTransfer;
layout(location=4) flat in vec4 vGrain;
layout(location=5) flat in vec4 vMaterial;
layout(location=0) out vec4 fragColor;
layout(std140,binding=0) uniform buf { mat4 qt_Matrix; float qt_Opacity; } ubuf;
float hash(vec2 p) {
    vec3 q=fract(vec3(p.xyx)*0.1031);
    q+=dot(q,q.yzx+33.33);
    return fract((q.x+q.y)*q.z);
}
// Continuous paper tooth, rather than binary circular dabs or hard
// square cells. Keep the field anchored in paper space across strokes.
float paperNoise(vec2 p){
    vec2 i=floor(p), t=fract(p);
    t=t*t*(3.0-2.0*t);
    return mix(mix(hash(i),hash(i+vec2(1,0)),t.x),
               mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),t.x),t.y);
}
// Same finite-sweep integral and conservative support as the CPU path.
float contactDose(float along,float edge,float length,bool tap){
    float radius=sqrt(max(0.0,1.0-edge*edge));
    if(tap)return smoothstep(0.0,0.25,max(0.0,1.0-edge*edge));
    if(length<=0.000001)return 0.0;
    return 0.5*max(0.0,min(length,along+radius)-max(0.0,along-radius))/max(radius,0.5);
}
void main(){
    bool crisp=vGrain.w>=2.0;
    bool tap=mod(vGrain.w,2.0)>0.5;
    float edge=tap?length(vContact):abs(vContact.y);
    float t=max(0.0,(edge-0.8)*5.0);
    float shoulder=crisp?edge-0.12*t*(1.0-t):edge;
    float dose=contactDose(vContact.x,shoulder,vLength,tap);
    vec2 cell=paper/max(vGrain.x,0.0001);
    // Derivatives must be evaluated before non-uniform discard.
    float footprint=max(fwidth(cell.x),fwidth(cell.y));
    float lod=smoothstep(0.35,1.5,footprint);
    // Paper has structure at more than one length scale. The broad tooth
    // remains resolved at normal tablet zoom even when the finest grain
    // averages out. Fade each physical frequency independently, rather
    // than replacing the entire material by a smooth wash at once.
    float broadLod=smoothstep(0.35,1.5,footprint*0.18);
    if(dose<=0.0){discard;}
    // Fully unresolved bands use their mean. At ordinary zoom only the
    // broad band needs hash evaluation; the fine field stays inexpensive.
    float meanCoverage=clamp(vTransfer.x*(1.0-0.5*vTransfer.y),0.0,1.0);
    float pigment=meanCoverage*(1.0-0.5*vGrain.y);
    float rimTooth=0.5;
    if(lod<0.999){
        // Two continuous scales make irregular paper valleys, rather than
        // regularly spaced cells. The small scale shares the paper seed,
        // independent of where an individual stroke started.
        float tooth=paperNoise(cell*0.73+vec2(13.7,29.1));
        float fine=paperNoise(cell*1.67+vec2(71.0,19.0));
        float relief=clamp(crisp?tooth*0.84+fine*0.16:tooth*0.72+fine*0.28,0.0,1.0);
        rimTooth=relief;
        float threshold=1.0-meanCoverage;
        float spread=(crisp?0.105:0.16)+0.12*lod;
        float recruited=smoothstep(threshold-spread,threshold+spread,relief);
        float rough=1.0-vGrain.y*(1.0-relief);
        // Allow deposition in valleys instead of permanently excluding
        // them. Strongly recruited contacts have a higher minimum dose.
        float coverageSquared=meanCoverage*meanCoverage;
        float floorDose=0.025+0.35*coverageSquared*coverageSquared;
        pigment=mix(mix(floorDose,1.0,recruited)*rough,pigment,lod);
    }
    // Modulate deposited mass, not the footprint or final composited
    // opacity. This allows successive passes to fill paper valleys and
    // retains the additive finite-sweep law. The field is independent of
    // stroke origin, camera position, pressure, and target tile.
    float broad=0.5;
    if(broadLod<0.999){
        broad=paperNoise(cell*0.18+vec2(43.1,83.7));
        pigment*=1.0+0.65*vGrain.y*(2.0*broad-1.0)*(1.0-broadLod);
    }
    // Erode the true support, in paper units, rather than only dimming
    // a mathematically smooth edge. Never extend beyond the original quad.
    float tooth=mix(broad,rimTooth,0.65*(1.0-lod));
    float offset=vGrain.z*(crisp?0.75:1.0)*clamp(vGrain.y,0.0,1.0)*(1.0-broadLod)*
        (1.0-smoothstep(0.18,0.82,tooth))*smoothstep(0.72,0.91,edge);
    if(offset>0.0)dose=contactDose(vContact.x,shoulder+offset,vLength,tap);
    if(dose<=0.0)discard;
    // Valleys have a load-dependent minimum transfer AFTER every
    // paper-frequency modulation. The old floor applied only to the
    // fine band, so the broad band could keep suppressing those sites.
    // Preserve light-pressure texture; dense deposits converge to the
    // selected pigment color through ordinary exponential source-over.
    pigment=max(pigment,meanCoverage*(0.25+0.65*meanCoverage));
    // Paper-dependent erosion of the outer contact only. Retain the
    // existing support and additive sweep integral, but allow valleys
    // to interrupt the contour instead of producing an airbrushed rim.
    // Reuse the resolved broad tooth; unresolved grain leaves no pattern.
    float rim=smoothstep(crisp?0.94:0.85,1.0,edge);
    float edgeLoss=clamp(vGrain.y*(crisp?0.7:1.0),0.0,1.0)*(1.0-broadLod)*
        (1.0-smoothstep(0.2,0.8,broad))*smoothstep(0.72,0.96,edge);
    float mass=vTransfer.z*max(0.0,1.0-vTransfer.w*rim)*pigment*(1.0-edgeLoss)*(crisp?1.16:1.0);
    float alpha=(1.0-exp(-dose*mass*vMaterial.a))*ubuf.qt_Opacity;
    fragColor=vec4(vMaterial.rgb*alpha,alpha);
}
