#include "path_paint.h"
#include <QCoreApplication>
#include <QJsonDocument>
#include <cstdio>

namespace {
QJsonObject object(const QByteArray &json){return QJsonDocument::fromJson(json).object();}
bool check(bool good,const char *label){
    if(!good)std::fprintf(stderr,"Path paint: %s\n",label);
    return good;
}
QImage drawBand(double offset){
    QImage image(420,360,QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    auto json=object(R"({"mode":"band","a":{"x":35,"y":0},"b":{"x":385,"y":0},"width":1.8,
          "stops":[{"at":0,"rgba":[240,25,30,255]},{"at":1,"rgba":[250,250,250,0]}]})");
    for(const auto *key:{"a","b"}){
        auto point=json.value(key).toObject();point["y"]=offset;json[key]=point;
    }
    QPainterPath path;path.addRect(10,10,400,340);
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    canvas_path_paint::drawBand(&painter,path,canvas_path_paint::prepareBand(json));
    return image;
}
bool analyticBand(){
    for(double offset:{120.,120.1,120.2,120.3,120.4,120.5,120.6,120.7,120.8,120.9}){
        const auto image=drawBand(offset);
        const auto y=qRound(offset-.5);
        if(!check(image.pixelColor(210,y).alpha()>=160,"thin band disappeared between sample rows"))return false;
        if(!check(image.pixelColor(35,y).alpha()>=135,"cap/strip junction lost the centerline"))return false;
        if(!check(image.pixelColor(30,y+8).alpha()==0,"alpha fade did not reach zero"))return false;
    }
    return true;
}
bool seamlessBand(){
    const auto paint=object(R"({"mode":"band","a":{"x":18.25,"y":184.75},"b":{"x":346.75,"y":62.25},"width":42,
        "stops":[{"at":0,"rgba":[70,100,150,144]},{"at":1,"rgba":[70,100,150,144]}]})");
    QPainterPath path;
    path.addRoundedRect(QRectF(1,1,365,245),10,10);
    for(const double dpr:{1.,2.}){
        QImage image(840,660,QImage::Format_ARGB32_Premultiplied);
        image.setDevicePixelRatio(dpr);
        image.fill(Qt::transparent);
        QPainter painter(&image);
        painter.setRenderHint(QPainter::Antialiasing);
        if(dpr>1.){painter.translate(28.,10.);painter.rotate(3.35);painter.scale(.91,.91);}
        const auto inverse=painter.deviceTransform().inverted();
        canvas_path_paint::drawBand(&painter,path,canvas_path_paint::prepareBand(paint));
        painter.end();
        std::size_t edgePixels=0;
        for(int y=0;y<image.height();++y)for(int x=0;x<image.width();++x){
            const auto alpha=image.pixelColor(x,y).alpha();
            if(QRectF(12,12,340,220).contains(inverse.map(QPointF(x+.5,y+.5))) && alpha!=144){
                return check(false,"oblique band cap clips introduced an alpha seam");
            }
            if(alpha>0&&alpha<144)++edgePixels;
        }
        if(!check(edgePixels>0,"outer path lost antialiasing"))return false;
    }
    return true;
}
bool constrainedPins(){
    auto pins=object(R"({"mode":"pins","pins":[{"point":{"x":25,"y":20},"rgba":[255,0,0,255]},
       {"point":{"x":75,"y":83},"rgba":[0,0,255,255]}]})");
    QPainterPath path;path.setFillRule(Qt::WindingFill);
    path.moveTo(0,0);path.lineTo(32,0);path.lineTo(32,75);path.lineTo(68,75);
    path.lineTo(68,0);path.lineTo(100,0);path.lineTo(100,100);path.lineTo(0,100);path.closeSubpath();
    const auto field=canvas_path_paint::field(pins,path,false);
    QImage image(100,100,QImage::Format_ARGB32_Premultiplied);image.fill(Qt::transparent);
    QPainter painter(&image);
    canvas_path_paint::draw(&painter,path,field);painter.end();
    auto pin=image.pixelColor(25,20),opposite=image.pixelColor(72,20);
    return check(pin.red()>245,"a color pin should strongly retain its own color") &&
        check(opposite.blue()>opposite.red(),"a nearby pin across the empty notch bled into the opposite arm") &&
        check(image.pixelColor(50,20).alpha()==0,"notch should remain transparent") &&
        check(image.pixelColor(50,86).alpha()==255,"interior should stay opaque");
}
}
int main(int argc,char **argv){
    QCoreApplication app(argc,argv);
    return analyticBand()&&seamlessBand()&&constrainedPins()?0:1;
}
