#pragma once
#include "canvas_app.h"
#include <vector>
namespace canvas_damage {
using Rect=CanvasDamageRect;
using Pixels=CanvasDamagePixels;
// Native adapter collects logical bounds; all policy lives in Rust.
class FrameDamage{
    std::vector<Rect> rects;
    bool known=true;
public:
    void invalidate(){known=false;}
    void add(Rect r){rects.push_back(r);}
    Pixels pixels(double width,double height,double padding=4.)const{
        return canvas_render_damage(rects.data(),rects.size(),known,width,height,padding);
    }
};
}
