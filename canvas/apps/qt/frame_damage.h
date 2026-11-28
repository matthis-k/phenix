#pragma once
#include <algorithm>
#include <cmath>
#include <limits>

namespace canvas_damage {
// Logical item coordinates. Unknown bounds or view changes invalidate the
// entire surface. Empty known geometry does not invalidate anything.
struct Rect{double left,top,right,bottom;};
struct Pixels{int x=0,y=0,width=0,height=0;bool full=false;};
class FrameDamage{
    Rect bounds{};
    bool known=true,any=false;
public:
    void invalidate(){known=false;}
    void add(Rect r){
        if(!std::isfinite(r.left)||!std::isfinite(r.top)||!std::isfinite(r.right)||!std::isfinite(r.bottom)||r.left>r.right||r.top>r.bottom){
            invalidate();return;
        }
        if(!any){bounds=r;any=true;return;}
        bounds={std::min(bounds.left,r.left),std::min(bounds.top,r.top),std::max(bounds.right,r.right),std::max(bounds.bottom,r.bottom)};
    }
    Pixels pixels(double width,double height,double padding=4.)const{
        constexpr double limit=double(std::numeric_limits<int>::max());
        if(!known||!std::isfinite(width)||!std::isfinite(height)||width<0||height<0||width>limit||height>limit||!std::isfinite(padding)||padding<0)return {0,0,0,0,true};
        if(!any||width==0||height==0)return {};
        const auto l=std::floor(std::clamp(bounds.left-padding,0.,width));
        const auto t=std::floor(std::clamp(bounds.top-padding,0.,height));
        const auto r=std::ceil(std::clamp(bounds.right+padding,0.,width));
        const auto b=std::ceil(std::clamp(bounds.bottom+padding,0.,height));
        if(r<=l||b<=t)return {};
        // Rectangular damage is intentionally conservative. Large damage
        // does not benefit from the bookkeeping of a partial update.
        if((r-l)*(b-t)>=width*height*0.75)return {0,0,0,0,true};
        return {int(l),int(t),int(r-l),int(b-t),false};
    }
};
}
