#pragma once

#include "canvas_app.h"
#include <QColor>
#include <QLineF>
#include <QList>
#include <QPainter>
#include <QSGFlatColorMaterial>
#include <QSGGeometryNode>
#include <QTransform>
#include <QVariantMap>
#include <cmath>

namespace canvas_paper {
enum class Pattern { Plain, Ruled, Grid, Hex, Dots };

struct Style {
    Pattern pattern = Pattern::Plain;
    QColor color = QColor("#faf9f4");
    double x = 32., y = 32.;
    // Invalid follows the paper color.
    QColor rule;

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

    QColor mark() const { return rule.isValid() ? rule : automaticMark(); }
    QColor automaticMark() const {
        // Opaque low-contrast marks, equally usable on light and dark paper.
        auto channel = [light = qGray(color.rgb()) < 128](int c) {
            return (c * 82 + (light ? 255 : 0) * 18) / 100;
        };
        return QColor(channel(color.red()), channel(color.green()), channel(color.blue()));
    }

    bool operator==(const Style &other) const {
        return pattern == other.pattern && color == other.color && x == other.x && y == other.y && rule == other.rule;
    }
};

// Paint and snapping consume the same Rust lattice. Map once to
// logical pixels so mark weight stays independent of view scale.
template<class Line, class Dot>
void visit(const Style &s, const QTransform &view, const QRectF &bounds, Line line, Dot dot) {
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
    const auto color=style.mark();
    p->setPen(QPen(color,1.));
    visit(style,view,bounds,
        [&](QPointF a,QPointF b){p->drawLine(a,b);},
        [&](QPointF c){p->fillRect(QRectF(c-QPointF(1.25,1.25),QSizeF(2.5,2.5)),color);});
    p->restore();
}

class SceneMarks : public QSGGeometryNode {
public:
    SceneMarks():m_geometry(QSGGeometry::defaultAttributes_Point2D(),0) {
        m_geometry.setDrawingMode(QSGGeometry::DrawTriangles);
        setGeometry(&m_geometry);
        setMaterial(&m_material);
    }
    void sync(const Style &style, const QTransform &view, const QRectF &bounds) {
        if (m_ready && style==m_style && view==m_view && bounds==m_bounds) return;
        m_ready=true;m_style=style;m_view=view;m_bounds=bounds;
        QList<QPointF> vertices;
        auto quad=[&](QPointF a,QPointF b,QPointF c,QPointF d){vertices<<a<<b<<c<<a<<c<<d;};
        visit(style,view,bounds,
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
        m_material.setColor(style.mark());
        markDirty(QSGNode::DirtyGeometry | QSGNode::DirtyMaterial);
    }

private:
    bool m_ready=false;
    Style m_style;
    QTransform m_view;
    QRectF m_bounds;
    QSGGeometry m_geometry;
    QSGFlatColorMaterial m_material;
};
} // namespace canvas_paper
