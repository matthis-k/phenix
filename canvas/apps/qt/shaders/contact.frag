#version 440
layout(location=0) in vec2 paper;
layout(location=1) flat in vec4 endpoints;
layout(location=2) flat in vec4 axes;
layout(location=3) flat in vec4 transfer;
layout(location=4) flat in vec4 grain;
layout(location=5) flat in vec4 material;
layout(location=0) out vec4 fragColor;
layout(std140,binding=0) uniform buf { mat4 qt_Matrix; float qt_Opacity; } ubuf;
float hash(vec2 p) {
    vec3 q=fract(vec3(p.xyx)*0.1031);
    q+=dot(q,q.yzx+33.33);
    return fract((q.x+q.y)*q.z);
}
vec2 elliptical(vec2 p) {
    vec2 u=axes.zw; vec2 v=vec2(-u.y,u.x);
    return vec2(dot(p,u)/axes.x,dot(p,v)/axes.y);
}
void main(){
    vec2 p=elliptical(paper-endpoints.xy);
    vec2 d=elliptical(endpoints.zw-endpoints.xy);
    float len=length(d);
    float dose=0.0; float edge=0.0;
    if(grain.w>0.5){
        edge=length(p);
        dose=max(0.0,1.0-edge*edge);
    }else if(len>0.000001){
        vec2 u=d/len;
        float along=dot(p,u);
        edge=abs(dot(p,vec2(-u.y,u.x)));
        float radius=sqrt(max(0.0,1.0-edge*edge));
        // Exact finite sweep integral: adjacent segments do not each stamp a
        // full end-cap. Optical mass is proportional to traversed distance.
        dose=0.5*max(0.0,min(len,along+radius)-max(0.0,along-radius));
    }
    vec2 cell=paper/max(grain.x,0.0001);
    // Derivatives must be evaluated before non-uniform discard.
    float lod=smoothstep(0.35,1.5,max(fwidth(cell.x),fwidth(cell.y)));
    if(dose<=0.0){discard;}
    float tooth=hash(floor(cell));
    float probability=clamp(transfer.x*(1.0-transfer.y+transfer.y*tooth),0.0,1.0);
    float recruited=step(hash(floor(cell)+vec2(grain.z+19.0,71.0)),probability);
    // At minification, converge to expected coverage rather than aliasing
    // individual grains. At native scale retain actual holes in the pigment.
    recruited=mix(recruited,probability,lod);
    float noise=mix(1.0-grain.y*(1.0-tooth),1.0-0.5*grain.y,lod);
    float mass=transfer.z*max(0.0,1.0-transfer.w*edge)*noise*recruited;
    float alpha=(1.0-exp(-dose*mass*material.a))*ubuf.qt_Opacity;
    fragColor=vec4(material.rgb*alpha,alpha);
}
