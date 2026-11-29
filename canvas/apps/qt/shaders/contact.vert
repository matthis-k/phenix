#version 440
layout(location=0) in vec2 position;
layout(location=1) in vec4 endpoints;
layout(location=2) in vec4 axes;
layout(location=3) in vec4 transfer;
layout(location=4) in vec4 grain;
layout(location=5) in vec4 material;
layout(location=0) out vec2 paper;
layout(location=1) flat out vec4 vEndpoints;
layout(location=2) flat out vec4 vAxes;
layout(location=3) flat out vec4 vTransfer;
layout(location=4) flat out vec4 vGrain;
layout(location=5) flat out vec4 vMaterial;
layout(std140,binding=0) uniform buf { mat4 qt_Matrix; float qt_Opacity; } ubuf;
void main() {
    paper=position; vEndpoints=endpoints; vAxes=axes; vTransfer=transfer;
    vGrain=grain; vMaterial=material;
    gl_Position=ubuf.qt_Matrix*vec4(position,0.0,1.0);
}
