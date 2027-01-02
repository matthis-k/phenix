#pragma once

#include "canvas_app.h"
#include <QColor>
#include <QLineF>
#include <QList>
#include <QPainter>
#include <QJsonArray>
#include <QJsonObject>
#include <QSGFlatColorMaterial>
#include <QSGGeometryNode>
#include <QTransform>
#include <QVariantMap>
#include <cmath>
#include <optional>

namespace canvas_paper {
enum class Pattern { Plain, Ruled, Grid, Hex, Dots };

// One lattice in one color. Without a color it is mixed from the paper.
struct Layer {
    Pattern pattern = Pattern::Plain;
    double x = 32., y = 32.;
    QColor color;
    double contrast = .18;

    static QList<Layer> list(const QJsonArray &wire) {
        QList<Layer> layers;
        for (const auto &entry : wire) {
            const auto o = entry.toObject();
            const int pattern = o.value("pattern").toInt();
            if (pattern <= int(Pattern::Plain) || pattern > int(Pattern::Dots)) continue;
            Layer layer{Pattern(pattern), o.value("x").toDouble(32.), o.value("y").toDouble(32.), {}, o.value("contrast").toDouble(.18)};
            const auto rgb = o.value("rgb").toArray();
            if (rgb.size() == 3) layer.color = QColor(rgb[0].toInt(), rgb[1].toInt(), rgb[2].toInt());
            layers.append(layer);
        }
        return layers;
    }
    QColor on(const QColor &paper) const {
        if (color.isValid()) return color;
        // Opaque marks, equally usable on light and dark paper.
        auto channel = [this, light = qGray(paper.rgb()) < 128](int c) {
            return qBound(0, int(c * (1. - contrast) + (light ? 255 : 0) * contrast), 255);
        };
        return QColor(channel(paper.red()), channel(paper.green()), channel(paper.blue()));
    }
    bool operator==(const Layer &other) const {
        return pattern == other.pattern && x == other.x && y == other.y && color == other.color && contrast == other.contrast;
    }
};

struct Style {
    Pattern pattern = Pattern::Plain;
    QColor color = QColor("#faf9f4");
    double x = 32., y = 32.;
    // What the page shows, if known. Otherwise the lattice above.
    std::optional<QList<Layer>> contributed;

    static Style fromPreferences(const QVariantMap &values) {
        Style s;
        const int pattern = values.value("pattern").toInt();
        if (pattern >= int(Pattern::Plain) && pattern <= int(Pattern::Dots))
            s.pattern = Pattern(pattern);
        if (values.value("customColor").toBool()) {
            const QColor custom(values.value("color").toString());
            if (custom.isValid() && custom.alpha() == 255) s.color = custom;
        }
        auto pitch = [&](const char *key) {
            bool valid = false;
            const double n = values.value(key).toDouble(&valid);
            return valid && std::isfinite(n) ? qBound(8., n, 512.) : 32.;
        };
        s.x = pitch("x");
        s.y = pitch("y");
        return s;
    }

    QList<Layer> layers() const {
        if (contributed) return *contributed;
        if (pattern == Pattern::Plain) return {};
        return {Layer{pattern, x, y, {}, .18}};
    }

    bool operator==(const Style &other) const {
        return pattern == other.pattern && color == other.color && x == other.x && y == other.y && contributed == other.contributed;
    }
};

// Paint and snapping consume the same Rust lattice. Map once to
// logical pixels so mark weight stays independent of view scale.
template<class Line, class Dot>
void visit(const Layer &s, const QTransform &view, const QRectF &bounds, Line line, Dot dot) {
    if (s.pattern == Pattern::Plain || bounds.isEmpty()) return;
    bool invertible=false;
    const auto inverse=view.inverted(&invertible);
    if(!invertible)return;
    const auto world=inverse.mapRect(bounds);
    const auto scale=std::hypot(view.m11(),view.m12());
    struct Visitor {
        const QTransform &view;
        QRectF clip;
        Line &line;
        Dot &dot;
    } visitor{view,bounds.adjusted(-2,-2,2,2),line,dot};
    canvas_paper_visit(uint32_t(s.pattern),s.x,s.y,scale,world.left(),world.top(),world.right(),world.bottom(),
        [](void *user,bool isDot,double ax,double ay,double bx,double by){
            auto &v=*static_cast<Visitor*>(user);
            const auto a=v.view.map(QPointF(ax,ay));
            if(isDot) {
                if(v.clip.contains(a))v.dot(a);
            } else v.line(a,v.view.map(QPointF(bx,by)));
        },&visitor);
}

inline void paint(QPainter *p, const Style &style, const QTransform &view, const QRectF &bounds) {
    p->save();
    for(const auto &layer:style.layers()) {
        const auto color=layer.on(style.color);
        p->setPen(QPen(color,1.));
        visit(layer,view,bounds,
            [&](QPointF a,QPointF b){p->drawLine(a,b);},
            [&](QPointF c){p->fillRect(QRectF(c-QPointF(1.25,1.25),QSizeF(2.5,2.5)),color);});
    }
    p->restore();
}

class LayerMarks : public QSGGeometryNode {
public:
    LayerMarks():m_geometry(QSGGeometry::defaultAttributes_Point2D(),0) {
        m_geometry.setDrawingMode(QSGGeometry::DrawTriangles);
        setGeometry(&m_geometry);
        setMaterial(&m_material);
    }
    void sync(const Layer &layer, const QColor &color, const QTransform &view, const QRectF &bounds) {
        if(m_material.color()!=color) {
            m_material.setColor(color);
            markDirty(QSGNode::DirtyMaterial);
        }
        if (m_ready && layer.pattern==m_layer.pattern && layer.x==m_layer.x && layer.y==m_layer.y && view==m_view && bounds==m_bounds) return;
        m_ready=true;m_layer=layer;m_view=view;m_bounds=bounds;
        QList<QPointF> vertices;
        auto quad=[&](QPointF a,QPointF b,QPointF c,QPointF d){vertices<<a<<b<<c<<a<<c<<d;};
        visit(layer,view,bounds,
            [&](QPointF a,QPointF b){
                const QPointF delta=b-a;
                const double len=std::hypot(delta.x(),delta.y());
                if (len>0.) {
                    const QPointF n(-delta.y()*.5/len,delta.x()*.5/len);
                    quad(a+n,b+n,b-n,a-n);
                }
            },
            [&](QPointF c){quad(c+QPointF(-1.25,-1.25),c+QPointF(1.25,-1.25),
                               c+QPointF(1.25,1.25),c+QPointF(-1.25,1.25));});
        m_geometry.allocate(int(vertices.size()));
        auto *points=m_geometry.vertexDataAsPoint2D();
        for(const auto &v:vertices) (points++)->set(float(v.x()),float(v.y()));
        markDirty(QSGNode::DirtyGeometry);
    }

private:
    bool m_ready=false;
    Layer m_layer;
    QTransform m_view;
    QRectF m_bounds;
    QSGGeometry m_geometry;
    QSGFlatColorMaterial m_material;
};

// One child per lattice, painted in order.
class SceneMarks : public QSGNode {
public:
    void sync(const Style &style, const QTransform &view, const QRectF &bounds) {
        const auto layers=style.layers();
        while(childCount()>layers.size()) {
            auto *last=lastChild();
            removeChildNode(last);
            delete last;
        }
        while(childCount()<layers.size())appendChildNode(new LayerMarks);
        auto *node=firstChild();
        for(const auto &layer:layers) {
            static_cast<LayerMarks*>(node)->sync(layer,layer.on(style.color),view,bounds);
            node=node->nextSibling();
        }
    }
};
} // namespace canvas_paper
