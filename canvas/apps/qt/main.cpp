#include "canvas_app.h"
#include <QtQuick/QQuickPaintedItem>
#include <QtQuick/QQuickWindow>
#include <QtQml/QQmlApplicationEngine>
#include <QtQml/qqml.h>
#include <QGuiApplication>
#include <QPainter>
#include <QPainterPath>
#include <QMouseEvent>
#include <QHoverEvent>
#include <QTabletEvent>
#include <QWheelEvent>
#include <QTouchEvent>
#include <QPointer>
#include <QPolygonF>
#include <QLinearGradient>
#include <QLineF>
#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonObject>
#include <QDir>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTimer>
#include <QHash>
#include <QSet>
#include <QImage>
#include <QUrl>
#include <QVariant>
#include <algorithm>
#include <cmath>

namespace {
QJsonObject object(char *raw) {
    if (!raw) return {};
    const QByteArray bytes(raw);
    canvas_free_string(raw);
    return QJsonDocument::fromJson(bytes).object();
}
QByteArray json(const QJsonArray &value) { return QJsonDocument(value).toJson(QJsonDocument::Compact); }
QByteArray json(const QJsonObject &value) { return QJsonDocument(value).toJson(QJsonDocument::Compact); }
QByteArray payload(const QVariant &value) {
    return json(QJsonArray{QJsonValue::fromVariant(value)}).mid(1).chopped(1);
}
QColor color(const QJsonArray &rgb, double alpha = 1.0) {
    QColor c(rgb.at(0).toInt(), rgb.at(1).toInt(), rgb.at(2).toInt());
    c.setAlphaF(std::clamp(alpha, 0.0, 1.0));
    return c;
}
QTransform transform(const QJsonArray &a) {
    if (a.size() != 6) return {};
    return {a.at(0).toDouble(), a.at(1).toDouble(), a.at(2).toDouble(),
        a.at(3).toDouble(), a.at(4).toDouble(), a.at(5).toDouble()};
}
QTransform viewTransform(const QJsonObject &v) {
    const auto offset = v.value("offset").toObject();
    const auto scale = v.value("scale").toDouble(1.0);
    return {scale, 0, 0, scale, offset.value("x").toDouble(), offset.value("y").toDouble()};
}
QString key(const QJsonValue &id) { return QString::number(id.toInteger()); }
QPointF point(const QJsonArray &a, qsizetype index) { return {a.at(index).toDouble(), a.at(index+1).toDouble()}; }
QJsonObject sample(QPointF pos, double pressure, quint64 time) {
    return {{"position", QJsonObject{{"x", pos.x()}, {"y", pos.y()}}},
            {"pressure", std::clamp(pressure, 0.0, 1.0)}, {"time_ms", qint64(time)}};
}
}

class CanvasItem : public QQuickPaintedItem {
    Q_OBJECT
    Q_PROPERTY(QVariantList tools READ tools NOTIFY toolsChanged)
    Q_PROPERTY(QString tool READ tool WRITE setTool NOTIFY toolChanged)
    Q_PROPERTY(QVariantMap interaction READ interaction NOTIFY interactionChanged)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
public:
    explicit CanvasItem(QQuickItem *parent = nullptr) : QQuickPaintedItem(parent) {
        setAcceptedMouseButtons(Qt::LeftButton);
        setAcceptHoverEvents(true);
        setAcceptTouchEvents(true);
        setAntialiasing(true);
        setFillColor(QColor("#faf9f4"));
        connect(this, &QQuickItem::windowChanged, this, [this](QQuickWindow *next) {
            if (m_window) m_window->removeEventFilter(this);
            m_window = next;
            if (m_window) m_window->installEventFilter(this);
        });
        m_frame.setSingleShot(true);
        m_frame.setInterval(16);
        connect(&m_frame, &QTimer::timeout, this, &CanvasItem::preview);
        m_save.setSingleShot(true);
        m_save.setInterval(350);
        connect(&m_save, &QTimer::timeout, this, [this]{ save(); });
        connect(qApp, &QCoreApplication::aboutToQuit, this, [this]{ if (m_open) save(); });
    }
    QVariantList tools() const { return m_tools; }
    QString tool() const { return m_tool; }
    QVariantMap interaction() const { return m_interaction; }
    QString error() const { return m_error; }
    void setTool(const QString &id) {
        if (id == m_tool || !isGesture(id)) return;
        cancel();
        m_tool = id;
        emit toolChanged();
        reload();
    }
    Q_INVOKABLE bool open(const QUrl &url) {
        if (!url.isLocalFile()) return fail("A local notebook path is required");
        cancel();
        if (!canvas_open(url.toLocalFile().toUtf8().constData())) return fail("Could not open notebook");
        m_save.stop();
        m_open = true;
        m_tools = object(canvas_tools()).value("tools").toArray().toVariantList();
        emit toolsChanged();
        if (!isGesture(m_tool)) {
            m_tool.clear();
            for (const auto &t : m_tools) {
                const auto map = t.toMap();
                if (map.value("gesture").toBool()) { m_tool = map.value("id").toString(); break; }
            }
            emit toolChanged();
        }
        m_groups.clear();
        m_order = {};
        m_images.clear();
        reload(true);
        return save();
    }
    Q_INVOKABLE bool openDefault() {
        const auto folder = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
        if (!QDir().mkpath(folder)) return fail("Could not create notebook directory");
        return open(QUrl::fromLocalFile(folder + "/default.canvas"));
    }
    Q_INVOKABLE bool save() {
        if (!m_open || !canvas_save()) return fail("Save failed");
        m_save.stop();
        return true;
    }
    Q_INVOKABLE void undo() { cancel(); if (canvas_undo()) changed(); }
    Q_INVOKABLE void redo() { cancel(); if (canvas_redo()) changed(); }
    Q_INVOKABLE QVariantMap menu(const QString &id) {
        return object(canvas_menu(id.toUtf8().constData())).toVariantMap();
    }
    Q_INVOKABLE bool action(const QString &id, const QVariant &input) {
        cancel();
        if (!canvas_action(id.toUtf8().constData(), payload(input).constData())) return fail("Tool action failed");
        changed();
        return true;
    }
    Q_INVOKABLE void activate(const QString &id) {
        if (isGesture(id)) setTool(id);
        else action(id, QVariant());
    }
    bool smoke(const QString &path) {
        if (!open(QUrl::fromLocalFile(path))) return false;
        const QString pen = "phenix.ink.pen";
        if (!isGesture(pen)) return false;
        setTool(pen);
        begin(sample({30, 40}, 0.3, 1));
        append(sample({65, 75}, 0.8, 2));
        preview();
        if (m_preview.value("groups").toArray().isEmpty()) return false;
        finish();
        if (m_order.size() != 1) return false;
        undo();
        if (!m_order.isEmpty()) return false;
        redo();
        return m_order.size() == 1 && save() && open(QUrl::fromLocalFile(path)) && m_order.size() == 1;
    }
    void paint(QPainter *p) override {
        p->setRenderHint(QPainter::Antialiasing);
        p->setRenderHint(QPainter::SmoothPixmapTransform);
        const auto previewView = m_preview.value("view").toObject();
        p->setWorldTransform(viewTransform(previewView.isEmpty() ? m_view : previewView), true);
        QSet<QString> hidden;
        for (const auto &id : m_preview.value("hidden_objects").toArray()) hidden.insert(key(id));
        const auto transforms = m_preview.value("object_transforms").toObject();
        for (const auto &id : m_order) {
            const auto k = key(id);
            if (!hidden.contains(k)) drawGroup(p, m_groups.value(k), transforms.value(k).toArray());
        }
        if (!m_preview.value("replace_overlay").toBool())
            for (const auto &g : m_overlay) drawGroup(p, g.toObject());
        for (const auto &g : m_preview.value("groups").toArray()) drawGroup(p, g.toObject());
        if (!m_drawing) for (const auto &g : m_hover.value("groups").toArray()) drawGroup(p, g.toObject());
    }
signals:
    void toolsChanged();
    void toolChanged();
    void interactionChanged();
    void errorChanged();
protected:
    void mousePressEvent(QMouseEvent *e) override {
        if (!m_open || m_drawing) { e->ignore(); return; }
        begin(sample(e->position(), 1, e->timestamp()));
        e->accept();
    }
    void mouseMoveEvent(QMouseEvent *e) override {
        if (m_drawing && !m_tablet) { append(sample(e->position(), 1, e->timestamp())); e->accept(); }
        else e->ignore();
    }
    void mouseReleaseEvent(QMouseEvent *e) override {
        if (m_drawing && !m_tablet) { append(sample(e->position(), 1, e->timestamp())); finish(); e->accept(); }
        else e->ignore();
    }
    void mouseUngrabEvent() override { if (!m_tablet) cancel(); }
    void hoverMoveEvent(QHoverEvent *e) override { hover(e->position()); }
    void hoverLeaveEvent(QHoverEvent *) override { m_hover = {}; update(); }
    void touchEvent(QTouchEvent *e) override {
        e->accept();
        if (m_tablet || m_drawing || !m_open) { m_navigating = false; return; }
        if (e->type() == QEvent::TouchCancel) { m_navigating = false; return; }
        QList<QPointF> points;
        for (const auto &point : e->points())
            if (point.state() != QEventPoint::State::Released) points.append(point.position());
        if (points.size() != 2) { m_navigating = false; return; }
        const QPointF center = (points[0]+points[1])/2;
        const double span = QLineF(points[0],points[1]).length();
        if (span < 1) return;
        if (!m_navigating) {
            m_navigating = true;
            m_navCenter = center;
            m_navSpan = span;
            m_navBase = m_view;
            return;
        }
        const double old = m_navBase.value("scale").toDouble(1);
        const double next = std::clamp(old*span/m_navSpan,0.05,64.0);
        const auto offset = m_navBase.value("offset").toObject();
        const QPointF origin(offset.value("x").toDouble(), offset.value("y").toDouble());
        const QPointF shifted = center + (origin-m_navCenter)*(next/old);
        auto view = m_navBase;
        view["scale"] = next;
        view["offset"] = QJsonObject{{"x", shifted.x()}, {"y", shifted.y()}};
        if (canvas_view(json(view).constData())) reload();
    }
    void touchUngrabEvent() override { m_navigating = false; }
    void wheelEvent(QWheelEvent *e) override {
        if (m_drawing || !m_open) { e->ignore(); return; }
        const double old = m_view.value("scale").toDouble(1);
        const double next = std::clamp(old * std::pow(1.0015, e->angleDelta().y()), 0.05, 64.0);
        const QPointF pivot = e->position();
        const auto offset = m_view.value("offset").toObject();
        const QPointF origin(offset.value("x").toDouble(), offset.value("y").toDouble());
        const QPointF shifted = pivot + (origin-pivot)*(next/old);
        auto view = m_view;
        view["scale"] = next;
        view["offset"] = QJsonObject{{"x", shifted.x()}, {"y", shifted.y()}};
        if (canvas_view(json(view).constData())) reload();
        e->accept();
    }
    bool eventFilter(QObject *watched, QEvent *event) override {
        if (watched != m_window.data()) return false;
        if (!isEnabled()) { if (m_drawing) cancel(); return false; }
        if (event->type() == QEvent::WindowDeactivate) { cancel(); return false; }
        if (event->type() != QEvent::TabletPress && event->type() != QEvent::TabletMove && event->type() != QEvent::TabletRelease) return false;
        auto *e = static_cast<QTabletEvent *>(event);
        const QPointF pos = mapFromScene(e->position());
        if (!m_open || (!m_tablet && !contains(pos))) return false;
        auto s = sample(pos, e->pressure(), e->timestamp());
        const double tx = std::tan(e->xTilt()*3.141592653589793/180);
        const double ty = std::tan(e->yTilt()*3.141592653589793/180);
        if (std::isfinite(tx) && std::isfinite(ty))
            s["tilt"] = QJsonObject{{"inclination", std::atan(std::hypot(tx,ty))}, {"azimuth", std::atan2(tx,-ty)}};
        if (event->type() == QEvent::TabletPress) {
            if (m_drawing) return false;
            m_navigating = false;
            m_tablet = true;
            begin(s);
        } else if (m_tablet && m_drawing) {
            append(s);
            if (event->type() == QEvent::TabletRelease) { finish(); m_tablet = false; }
        } else if (event->type() == QEvent::TabletMove) hover(pos);
        else return false;
        e->accept();
        return true;
    }
private:
    bool isGesture(const QString &id) const {
        for (const auto &t : m_tools) {
            const auto map = t.toMap();
            if (map.value("id").toString() == id) return map.value("gesture").toBool();
        }
        return false;
    }
    bool fail(const QString &message) { m_error = message; emit errorChanged(); return false; }
    void changed() { reload(); m_save.start(); }
    void reload(bool reset = false) {
        if (!m_open || m_tool.isEmpty()) return;
        const auto scene = object(canvas_scene_update(m_tool.toUtf8().constData(), reset));
        if (!scene.contains("groups")) { fail("Scene update failed"); return; }
        if (reset) m_groups.clear();
        m_order = scene.value("order").toArray();
        QSet<QString> live;
        for (const auto &id : scene.value("live_ids").toArray()) live.insert(key(id));
        for (auto it = m_groups.begin(); it != m_groups.end();) {
            if (!live.contains(it.key())) it = m_groups.erase(it); else ++it;
        }
        m_overlay = {};
        for (const auto &g : scene.value("groups").toArray()) {
            const auto group = g.toObject();
            if (group.value("object").isNull()) m_overlay.append(g);
            else m_groups.insert(key(group.value("object")), group);
        }
        m_view = scene.value("view").toObject();
        m_interaction = scene.value("interaction").toObject().toVariantMap();
        emit interactionChanged();
        const auto requested = scene.value("requested_tool").toString();
        if (!requested.isEmpty() && isGesture(requested) && requested != m_tool) { m_tool = requested; emit toolChanged(); }
        m_hover = {};
        update();
    }
    void begin(const QJsonObject &s) {
        if (m_tool.isEmpty()) return;
        m_gestureTool = m_tool;
        m_drawing = true;
        m_samples = {};
        m_preview = {};
        m_hover = {};
        ++m_epoch;
        m_sent = 0;
        append(s);
    }
    void append(const QJsonObject &s) {
        if (m_samples.size() >= 20000) return;
        m_samples.append(s);
        if (!m_frame.isActive()) m_frame.start();
    }
    void preview() {
        if (!m_drawing) return;
        QJsonArray delta;
        for (qsizetype i = m_sent; i < m_samples.size(); ++i) delta.append(m_samples.at(i));
        const auto next = object(canvas_preview(m_gestureTool.toUtf8().constData(), json(delta).constData(), m_epoch, size_t(m_sent)));
        if (!next.contains("groups")) { m_sent = 0; m_preview = {}; fail("Preview failed"); }
        else { m_preview = next; m_sent = m_samples.size(); }
        update();
    }
    void finish() {
        m_frame.stop();
        const bool ok = canvas_commit(m_gestureTool.toUtf8().constData(), json(m_samples).constData());
        cancel();
        if (ok) changed(); else fail("Gesture failed");
    }
    void cancel() {
        m_frame.stop(); m_drawing = false; m_tablet = false; m_navigating = false;
        m_samples = {}; m_preview = {}; m_hover = {}; update();
    }
    void hover(QPointF pos) {
        if (m_open && !m_drawing && !m_tool.isEmpty()) {
            m_hover = object(canvas_hover(m_tool.toUtf8().constData(), pos.x(), pos.y()));
            update();
        }
    }
    void drawGroup(QPainter *p, const QJsonObject &g, const QJsonArray &replacement = {}) {
        p->save();
        p->setWorldTransform(transform(replacement.isEmpty() ? g.value("transform").toArray() : replacement), true);
        for (const auto &v : g.value("paths").toArray()) drawPrimitive(p, v.toObject());
        p->restore();
    }
    void drawPrimitive(QPainter *p, const QJsonObject &d) {
        p->save();
        p->setPen(Qt::NoPen);
        p->setBrush(Qt::NoBrush);
        if (d.contains("label")) {
            const auto pos = point(d.value("position").toArray(), 0);
            QFont font = p->font(); font.setPixelSize(std::max(1, int(d.value("size").toDouble(12))));
            p->setFont(font);
            const QString label = d.value("label").toString();
            const auto metrics = p->fontMetrics();
            QRectF r = metrics.boundingRect(label);
            r.moveCenter(pos);
            const QRectF box = r.adjusted(-3,-3,3,3);
            p->setBrush(QColor(255,255,255,238)); p->drawRoundedRect(box,3,3);
            p->setPen(color(d.value("color").toArray())); p->drawText(box, Qt::AlignCenter, label);
        } else if (d.contains("image")) {
            const auto id = d.value("image").toInteger();
            if (!m_images.contains(id)) {
                const auto size = canvas_asset_len(uint64_t(id));
                if (size && size <= 128*1024*1024) {
                    QByteArray bytes(qsizetype(size), Qt::Uninitialized);
                    if (canvas_asset_copy(uint64_t(id), reinterpret_cast<uint8_t *>(bytes.data()), size)) {
                        const auto image = QImage::fromData(bytes);
                        if (!image.isNull()) {
                            if (m_images.size() >= 16) m_images.clear();
                            m_images.insert(id, image.width()>2048 || image.height()>2048 ? image.scaled(2048,2048,Qt::KeepAspectRatio,Qt::SmoothTransformation) : image);
                        }
                    }
                }
            }
            const auto r = d.value("rect").toArray();
            p->drawImage(QRectF(r.at(0).toDouble(),r.at(1).toDouble(),r.at(2).toDouble(),r.at(3).toDouble()),m_images.value(id));
        } else if (d.contains("ribbon")) {
            const auto a = d.value("ribbon").toArray();
            const auto rgb = d.value("color").toArray();
            if (a.size() >= 10 && a.size()%5 == 0) {
                bool uniform = true;
                for (qsizetype i = 9; i < a.size(); i+=5) uniform &= a.at(i).toDouble() == a.at(4).toDouble();
                if (uniform) {
                    QPainterPath contour; contour.moveTo(point(a,0));
                    for (qsizetype i=5;i<a.size();i+=5) contour.lineTo(point(a,i));
                    for (qsizetype i=a.size()-5;i>=0;i-=5) contour.lineTo(point(a,i+2));
                    contour.closeSubpath(); p->fillPath(contour,color(rgb,a.at(4).toDouble()));
                } else {
                    // Initial raster adapter: non-AA internal boundaries avoid segment halos.
                    // A retained triangle strip is the production replacement.
                    p->setRenderHint(QPainter::Antialiasing,false);
                    for (qsizetype i=0;i+9<a.size();i+=5) {
                        const auto l=point(a,i), r=point(a,i+2), nl=point(a,i+5), nr=point(a,i+7);
                        QLinearGradient grad((l+r)/2,(nl+nr)/2);
                        grad.setColorAt(0,color(rgb,a.at(i+4).toDouble()));
                        grad.setColorAt(1,color(rgb,a.at(i+9).toDouble()));
                        QPolygonF polygon; polygon << l << nl << nr << r;
                        p->setBrush(QBrush(grad)); p->drawPolygon(polygon);
                    }
                }
            }
        } else {
            const auto stroke=d.value("stroke").toObject();
            if (!stroke.isEmpty())
                p->setPen(QPen(color(stroke.value("color").toArray(),stroke.value("opacity").toDouble(1)),stroke.value("width").toDouble(),Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));
            if (d.value("fill").isArray()) p->setBrush(color(d.value("fill").toArray()));
            if (d.contains("points")) {
                const auto a=d.value("points").toArray();
                QPolygonF points;
                for (qsizetype i=0;i+1<a.size();i+=2) points.append(point(a,i));
                p->drawPoints(points);
            } else {
                QPainterPath path;
                for (const auto &command : d.value("commands").toArray()) {
                    const auto c=command.toArray(); const auto op=c.at(0).toString();
                    if (op=="M") path.moveTo(point(c,1));
                    else if (op=="L") path.lineTo(point(c,1));
                    else if (op=="C") path.cubicTo(point(c,1),point(c,3),point(c,5));
                    else if (op=="Z") path.closeSubpath();
                }
                p->drawPath(path);
            }
        }
        p->restore();
    }
    QPointer<QQuickWindow> m_window;
    QVariantList m_tools;
    QString m_tool, m_gestureTool, m_error;
    QVariantMap m_interaction;
    QHash<QString,QJsonObject> m_groups;
    QHash<qint64,QImage> m_images;
    QJsonArray m_order, m_overlay, m_samples;
    QJsonObject m_view, m_preview, m_hover;
    QTimer m_frame, m_save;
    qint64 m_epoch=0;
    qsizetype m_sent=0;
    QJsonObject m_navBase;
    QPointF m_navCenter;
    double m_navSpan=1;
    bool m_open=false, m_drawing=false, m_tablet=false, m_navigating=false;
};

int main(int argc, char **argv) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setOrganizationName("Phenix");
    QCoreApplication::setApplicationName("Canvas");
    qmlRegisterType<CanvasItem>("Phenix.Canvas",1,0,"CanvasSurface");
    QQmlApplicationEngine engine;
    const bool smoke = app.arguments().contains("--smoke-test");
    engine.load(QUrl("qrc:/Main.qml"));
    if (engine.rootObjects().isEmpty()) return 1;
    auto *canvas = engine.rootObjects().first()->findChild<CanvasItem *>("canvasSurface");
    if (!canvas) return 2;
    if (smoke) {
        QTemporaryDir dir;
        return dir.isValid() && canvas->smoke(dir.filePath("smoke.canvas")) ? 0 : 3;
    }
    if (!canvas->openDefault()) qWarning("Could not open default notebook");
    return app.exec();
}
#include "main.moc"
