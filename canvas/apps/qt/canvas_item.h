#pragma once
#include "canvas_app.h"
#include <array>
#include "ribbon_raster.h"
#include "media_cache.h"
#include "tile_cache.h"
#include "frame_damage.h"
#include "input_adapter.h"
#include "textured_mesh_item.h"
#include <QSGClipNode>
#include <QSGSimpleRectNode>
#include <QSGSimpleTextureNode>
#include <QSGTexture>
#include <functional>
#include <QtMath>
#include <QFocusEvent>
#include <QNativeGestureEvent>
#include <QSettings>
#include <QtQuick/QQuickPaintedItem>
#include <QtQuick/QQuickWindow>
#include <QtQml/QQmlApplicationEngine>
#include <QtQml/QJSValue>
#include <QtQml/qqmlregistration.h>
#include <QGuiApplication>
#include <QPainter>
#include <QPainterPath>
#include <QMap>
#include <QRegion>
#include <cstring>
#include <QMouseEvent>
#include <QHoverEvent>
#include <QTabletEvent>
#include <QWheelEvent>
#include <QTouchEvent>
#include <QPointer>
#include <QPolygonF>
#include <QLineF>
#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonObject>
#include <QDir>
#include <QDebug>
#include <cstdio>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QTextStream>
#include <vector>
#include <memory>
#include <limits>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTimer>
#include <QThreadPool>
#include <QHash>
#include <QCache>
#include <QSet>
#include <QImage>
#include <QImageReader>
#include <QBuffer>
#include <atomic>
#include <QCryptographicHash>
#include <QMimeDatabase>
#ifdef Q_OS_ANDROID
#include <QJniObject>
#include <QCoreApplication>
#else
#include <QPdfDocument>
#endif
#include <QPdfWriter>
#include <QUrl>
#include <QVariant>
#include <algorithm>
#include <utility>
#include <iterator>
#include <cmath>

namespace canvas_detail {
// Qt tilt uses degrees projected onto each axis. Android Qt 6.10
// forwards zeroes instead; recover the original platform inclination and
// orientation by exact device ID and event time, without injecting events.
inline void tabletTilt(const QTabletEvent &event,CanvasPointerSample &sample){
    double inclination=0.,azimuth=0.;
    bool available=false,direction=false;
    const auto *device=event.pointingDevice();
    const auto capabilities=device->capabilities();
    const double x=event.xTilt(),y=event.yTilt();
    if(std::isfinite(x)&&std::isfinite(y)&&
        (x!=0.||y!=0.||(capabilities.testFlag(QInputDevice::Capability::XTilt)&&capabilities.testFlag(QInputDevice::Capability::YTilt)))){
        const double tx=std::tan(std::clamp(x,-89.999,89.999)*3.14159265358979323846/180.);
        const double ty=std::tan(std::clamp(y,-89.999,89.999)*3.14159265358979323846/180.);
        inclination=std::atan(std::hypot(tx,ty));azimuth=std::atan2(tx,-ty);
        available=true;direction=inclination>1e-6;
    }
#ifdef Q_OS_ANDROID
    // Android device id is carried in Qt's tablet uniqueId, not systemId.
    // Always consume a matched record, including when a newer Qt provides
    // native tilt. Do not retain or reuse metadata from another event.
    if(device->uniqueId().isValid()){
        const auto packed=QJniObject::callStaticMethod<jlong>(
            "dev/phenix/canvas/qtpreview/CanvasActivity","takeTilt","(JJ)J",
            jlong(device->uniqueId().numericId()),jlong(event.timestamp()));
        // Some Android Qt builds advertise tilt capability but still return
        // zero on both axes. Prefer a matched native record in that case;
        // retain real nonzero Qt tilt when the bridge supplies it.
        if((!available||(x==0.&&y==0.))&&packed!=jlong(-1)){
            const auto bits=quint64(packed);
            const quint32 a=quint32(bits>>32),b=quint32(bits);
            float tilt=0.f,orientation=0.f;
            std::memcpy(&tilt,&a,sizeof(float));std::memcpy(&orientation,&b,sizeof(float));
            if(std::isfinite(tilt)&&tilt>=0.f&&tilt<=3.14159265358979323846/2.+1e-6){
                inclination=std::min(double(tilt),3.14159265358979323846/2.);
                azimuth=orientation;available=true;
                direction=inclination>1e-6&&std::isfinite(azimuth)&&std::abs(azimuth)<=3.14159265358979323846+1e-6;
            }
        }
    }
#endif
    if(available){sample.flags|=CANVAS_SAMPLE_TILT;sample.inclination=inclination;}
    if(direction){sample.flags|=CANVAS_SAMPLE_AZIMUTH;sample.azimuth=std::clamp(azimuth,-3.14159265358979323846,3.14159265358979323846);}
}
inline QJsonObject object(char *raw) {
    if (!raw) return {};
    const QByteArray bytes(raw);
    canvas_free_string(raw);
    return QJsonDocument::fromJson(bytes).object();
}
inline QByteArray json(const QJsonArray &value) { return QJsonDocument(value).toJson(QJsonDocument::Compact); }
inline QByteArray json(const QJsonObject &value) { return QJsonDocument(value).toJson(QJsonDocument::Compact); }
inline QJsonValue actionValue(const QVariant &value) {
    // QML object literals passed to a QVariant parameter can arrive as
    // QJSValue. QJsonValue::fromVariant alone silently converts them to null.
    if(value.metaType()==QMetaType::fromType<QJSValue>())
        return actionValue(value.value<QJSValue>().toVariant());
    if(value.metaType()==QMetaType::fromType<QVariantMap>()){
        QJsonObject result;
        const auto map=value.toMap();
        for(auto it=map.cbegin();it!=map.cend();++it)result.insert(it.key(),actionValue(it.value()));
        return result;
    }
    if(value.metaType()==QMetaType::fromType<QVariantList>()){
        QJsonArray result;
        for(const auto &item:value.toList())result.append(actionValue(item));
        return result;
    }
    return QJsonValue::fromVariant(value);
}
inline QByteArray payload(const QVariant &value) {
    return json(QJsonArray{actionValue(value)}).mid(1).chopped(1);
}
inline QColor color(const QJsonArray &rgb, double alpha = 1.0) {
    QColor c(rgb.at(0).toInt(), rgb.at(1).toInt(), rgb.at(2).toInt());
    c.setAlphaF(std::clamp(alpha, 0.0, 1.0));
    return c;
}
inline QTransform decodeTransform(const QJsonArray &a) {
    if (a.size() != 6) return {};
    return {a.at(0).toDouble(), a.at(1).toDouble(), a.at(2).toDouble(),
        a.at(3).toDouble(), a.at(4).toDouble(), a.at(5).toDouble()};
}
inline QTransform viewTransform(const QJsonObject &v) {
    const auto offset = v.value("offset").toObject();
    const auto scale = v.value("scale").toDouble(1.0);
    const auto angle=v.value("rotation").toDouble();
    if(angle==0.)return {scale,0,0,scale,offset.value("x").toDouble(),offset.value("y").toDouble()};
    const double c=std::cos(angle)*scale,s=std::sin(angle)*scale;
    return {c,s,-s,c,offset.value("x").toDouble(),offset.value("y").toDouble()};
}
// A camera's uniform scale is the length of its transformed unit axis,
// not its horizontal projection. This remains positive at quarter turns.
inline double cameraScale(const QTransform &t){return std::hypot(t.m11(),t.m12());}
inline bool sameCameraLinear(const QTransform &a,const QTransform &b){
    return a.m11()==b.m11()&&a.m12()==b.m12()&&a.m21()==b.m21()&&a.m22()==b.m22();
}
inline QString rasterLinearKey(const QTransform &view,double ratio){
    return QString::number(view.m11()*ratio,'g',17)+"/"+QString::number(view.m12()*ratio,'g',17)+"/"+
        QString::number(view.m21()*ratio,'g',17)+"/"+QString::number(view.m22()*ratio,'g',17);
}
inline QString key(const QJsonValue &id) { return QString::number(id.toInteger()); }
inline QPointF point(const QJsonArray &a, qsizetype index) { return {a.at(index).toDouble(), a.at(index+1).toDouble()}; }
inline QJsonObject sample(QPointF pos, double pressure, quint64 time) {
    return {{"position", QJsonObject{{"x", pos.x()}, {"y", pos.y()}}},
            {"pressure", std::clamp(pressure, 0.0, 1.0)}, {"time_ms", qint64(time)}};
}
inline CanvasPointerSample pointerSample(QPointF pos,double pressure,quint64 time){
    CanvasPointerSample out{};
    out.x=pos.x();out.y=pos.y();out.pressure=std::clamp(pressure,0.,1.);
    out.flags=CANVAS_SAMPLE_TIME;out.time_ms=double(time);return out;
}
inline CanvasPointerSample typedSample(const QJsonObject &s){
    CanvasPointerSample out{};
    const auto position=s.value("position").toObject();
    out.x=position.value("x").toDouble();out.y=position.value("y").toDouble();
    out.pressure=s.value("pressure").toDouble();
    const auto tilt=s.value("tilt");
    if(tilt.isObject()){
        out.flags|=CANVAS_SAMPLE_TILT;const auto t=tilt.toObject();
        out.inclination=t.value("inclination").toDouble();
        if(t.value("azimuth").isDouble()){out.flags|=CANVAS_SAMPLE_AZIMUTH;out.azimuth=t.value("azimuth").toDouble();}
    }
    if(s.value("time_ms").isDouble()){out.flags|=CANVAS_SAMPLE_TIME;out.time_ms=s.value("time_ms").toDouble();}
    if(s.value("input_speed").isDouble()){out.flags|=CANVAS_SAMPLE_SPEED;out.input_speed=s.value("input_speed").toDouble();}
    return out;
}
}

using namespace canvas_detail;

class CanvasItem : public QQuickPaintedItem {
    Q_OBJECT
    QML_NAMED_ELEMENT(CanvasSurface)
    Q_PROPERTY(QQuickItem* inputExclusion READ inputExclusion WRITE setInputExclusion)
    Q_PROPERTY(QQuickItem* secondaryInputExclusion READ secondaryInputExclusion WRITE setSecondaryInputExclusion)
    Q_PROPERTY(QQuickItem* auxiliaryInputExclusion READ auxiliaryInputExclusion WRITE setAuxiliaryInputExclusion)
    Q_PROPERTY(QVariantList tools READ tools NOTIFY toolsChanged)
    Q_PROPERTY(QString tool READ tool WRITE setTool NOTIFY toolChanged)
    Q_PROPERTY(QVariantMap interaction READ interaction NOTIFY interactionChanged)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
    Q_PROPERTY(bool fingerDraw READ fingerDraw WRITE setFingerDraw NOTIFY fingerDrawChanged)
    Q_PROPERTY(QVariantList bindings READ bindings NOTIFY bindingsChanged)
    Q_PROPERTY(double viewScale READ viewScale NOTIFY viewScaleChanged)
    Q_PROPERTY(bool rotationEnabled READ rotationEnabled WRITE setRotationEnabled NOTIFY rotationEnabledChanged)
    Q_PROPERTY(double viewRotation READ viewRotation NOTIFY viewRotationChanged)
    Q_PROPERTY(bool gpuTexturesActive READ gpuTexturesActive CONSTANT)
    Q_PROPERTY(QString graphitePath READ graphitePath NOTIFY graphitePathChanged)
    Q_PROPERTY(QString rendererVersion READ rendererVersion CONSTANT)
public:
    explicit CanvasItem(QQuickItem *parent = nullptr) : QQuickPaintedItem(parent) {
        setAcceptedMouseButtons(Qt::LeftButton|Qt::MiddleButton|Qt::RightButton|Qt::BackButton|Qt::ForwardButton);
        setAcceptHoverEvents(true);
        setAcceptTouchEvents(true);
        setAntialiasing(true);
        setFillColor(QColor("#faf9f4"));
        connect(this, &QQuickItem::windowChanged, this, [this](QQuickWindow *next) {
            if (m_window) m_window->removeEventFilter(this);
            m_window = next;
            if (m_window) m_window->installEventFilter(this);
        });
        // A C++-created item may already belong to its window before the
        // windowChanged connection is established (including test fixtures).
        m_window=window();
        if(m_window)m_window->installEventFilter(this);
        m_fingerDraw=QSettings().value("input/fingerInk",false).toBool();
        m_rotationEnabled=QSettings().value("input/viewportRotation",true).toBool();

        m_hold.setSingleShot(true);
        m_hold.setInterval(550);
        connect(&m_hold,&QTimer::timeout,this,[this]{
            if(!m_touchContacts||m_touchBlocked||m_tablet||m_navCount>1||m_holdMoved)return;
            // A long press is an alternate invocation of the same context
            // menu as a mouse right click. Do not commit the held gesture.
            const auto pos=m_holdOrigin;
            if(showContext(pos)){cancel();m_touchBlocked=true;}
        });
        m_frame.setSingleShot(true);
        m_frame.setInterval(16);
        connect(&m_frame, &QTimer::timeout, this, &CanvasItem::preview);
        m_zoomSettle.setSingleShot(true);
        m_zoomSettle.setInterval(120);
        connect(&m_zoomSettle,&QTimer::timeout,this,[this]{
            m_zoomPreview=false;m_rasterInteractive=false;
            update(); // exact raster resolution after interaction settles
            if(!m_prefetchDelta.isNull()&&!m_drawing)m_prefetchIdle.start();
        });
        m_prefetchIdle.setSingleShot(true);
        m_prefetchIdle.setInterval(80);
        connect(&m_prefetchIdle,&QTimer::timeout,this,[this]{
            if(!m_open||m_drawing||m_rasterInteractive||m_navigating||m_prefetchDelta.isNull())return;
            m_prefetchRequested=true;update();
        });
        m_save.setSingleShot(true);
        m_save.setInterval(350);
        connect(&m_save, &QTimer::timeout, this, [this]{ save(); });
        connect(qApp, &QCoreApplication::aboutToQuit, this, [this]{ if (m_open) save(); });
        connect(qApp, &QGuiApplication::applicationStateChanged, this, [this](Qt::ApplicationState state){
            if(m_open && state!=Qt::ApplicationActive) save();
        });
    }
    QQuickItem *inputExclusion() const {return m_inputExclusion.data();}
    void setInputExclusion(QQuickItem *item){m_inputExclusion=item;}
    QQuickItem *secondaryInputExclusion() const {return m_secondaryInputExclusion.data();}
    void setSecondaryInputExclusion(QQuickItem *item){m_secondaryInputExclusion=item;}
    QQuickItem *auxiliaryInputExclusion() const{return m_auxiliaryInputExclusion.data();}
    void setAuxiliaryInputExclusion(QQuickItem *item){m_auxiliaryInputExclusion=item;}
    bool gpuTexturesActive()const{return m_hybrid;}
    QString rendererVersion()const{return QStringLiteral("Contact accumulation / ") + QStringLiteral(CANVAS_BUILD_REVISION);}
    QString graphitePath()const{return m_graphitePath.isEmpty()?(m_hybrid?"Accelerated backend":"Software backend"):m_graphitePath;}
    void updateGraphitePath(const QString &path){
        if(m_graphitePath==path)return;
        m_graphitePath=path;emit graphitePathChanged();
        qInfo("Graphite stroke path: %s",qPrintable(path));
    }
    QVariantList tools() const { return m_tools; }
    QString tool() const { return m_tool; }
    QVariantMap interaction() const { return m_interaction; }
    QString error() const { return m_error; }
    QVariantList bindings() const { return m_profile.toVariantList(); }
    Q_INVOKABLE QVariantList defaultBindings() const { return InputAdapter::defaults().toVariantList(); }
    Q_INVOKABLE bool setBindings(const QVariantList &bindings) {
        const auto profile=QJsonArray::fromVariantList(bindings);
        if (!installBindings(profile)) return false;
        QSettings().setValue("input/profile",QJsonDocument(profile).toJson(QJsonDocument::Compact));
        return true;
    }
    bool fingerDraw() const { return m_fingerDraw; }
    void setFingerDraw(bool value) { if (m_fingerDraw != value) { cancel(); m_fingerDraw = value; QSettings().setValue("input/fingerInk",value); emit fingerDrawChanged(); } }
    void setTool(const QString &id) {
        if (id == m_tool || !isGesture(id)) return;
        cancel();
        m_tool = id;
        updateGraphitePath({});
        emit toolChanged();
        reload();
    }
    Q_INVOKABLE bool open(const QUrl &url) {
        if (!url.isLocalFile()) return fail("A local notebook path is required");
        cancel();
        if(m_open && !save()) return false;
        const auto path=QFileInfo(url.toLocalFile()).absoluteFilePath();
        if (!canvas_open(path.toUtf8().constData())) return fail("Could not open notebook");
        // Compact analytic contacts are shared by both native backends.
        if(!canvas_contact_rendering(true))return fail("Could not configure renderer");
        qInfo("Canvas contact renderer: %s",m_hybrid?"GPU":"CPU");
        m_save.stop();
        m_open = true;
        cancelParameterPreviews();m_parameterPreviews.clear();
        // View state is a local presentation preference, not a document
        // edit or an undo entry. Separate notebooks retain separate views.
        m_viewPreference="notebookView/"+QString::fromLatin1(QCryptographicHash::hash(QDir::cleanPath(path).toUtf8(),QCryptographicHash::Sha256).toHex());
        const auto savedView=QJsonDocument::fromJson(QSettings().value(m_viewPreference).toByteArray());
        if(savedView.isObject()){
            const auto view=savedView.object();
            const auto offset=view.value("offset").toObject();
            const double scale=view.value("scale").toDouble();
            if(offset.value("x").isDouble()&&offset.value("y").isDouble()&&std::isfinite(scale)&&scale>0)
                canvas_view(savedView.toJson(QJsonDocument::Compact).constData());
        }
        canvas_input_precision(m_precision);
        // Explicit reference tools own construction intent. Start each
        // editor in normal interaction mode; no persisted global toggle.
        if(!canvas_interaction_profile(false))return fail("Could not initialize interaction mode");
        const auto catalog = object(canvas_tools());
        m_tools = catalog.value("tools").toArray().toVariantList();
        emit toolsChanged();
        if (!m_profileLoaded) {
            const auto saved=QSettings().value("input/profile").toByteArray();
            if (saved.isEmpty() || !installBindings(QJsonDocument::fromJson(saved).array()))
                installBindings(InputAdapter::defaults());
            m_profileLoaded=true;
        }
        m_input.reset();
        if (!isGesture(m_tool)) {
            m_tool.clear();
            for (const auto &id : catalog.value("default_shortcuts").toArray()) {
                if (isGesture(id.toString())) { m_tool=id.toString(); break; }
            }
            if (m_tool.isEmpty()) for (const auto &t : m_tools) {
                const auto map = t.toMap();
                if (map.value("gesture").toBool()) { m_tool = map.value("id").toString(); break; }
            }
            emit toolChanged();
        }
        m_groups.clear();m_preparedGroups.clear();
        m_cache = {};
        m_viewCache.clear();m_worldTiles.clear();m_tileAnchorValid=false;
        m_cachedCount = 0;
        m_order = {};m_sceneBounds.reset();m_sceneSlots.clear();
        m_liveIds = {};
        m_images.clear();
        reload(true);
        emit toolSettingsChanged();
        return save();
    }
    Q_INVOKABLE bool openDefault() {
        const auto folder = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
        if (!QDir().mkpath(folder)) return fail("Could not create notebook directory");
        return open(QUrl::fromLocalFile(folder + "/default.canvas"));
    }
    Q_INVOKABLE bool save() {
        if (!m_open || !canvas_save()) return fail("Save failed");
        if(!m_viewPreference.isEmpty()&&!m_view.isEmpty()){
            QSettings preferences;
            const auto encoded=json(m_view);
            if(preferences.value(m_viewPreference).toByteArray()!=encoded){
                preferences.setValue(m_viewPreference,encoded);
                preferences.sync();
            }
        }
        m_save.stop();
        return true;
    }
    Q_INVOKABLE void undo() { cancel(); if (canvas_undo()) {changed();emit toolSettingsChanged();} }
    Q_INVOKABLE void redo() { cancel(); if (canvas_redo()) {changed();emit toolSettingsChanged();} }
    Q_SIGNAL void contextRequested(const QVariantList &sections,QPointF position);
    Q_SIGNAL void radialRequested(const QString &tool,QPointF position);
    Q_INVOKABLE bool requestRadial(QPointF pos){
        if(!isEnabled()||!m_open||m_drawing||m_navigating||!contains(pos)||overInputExclusion(mapToScene(pos)))return false;
        const auto radial=menu(m_tool).value("radial").toMap();
        if(radial.isEmpty())return false;
        emit radialRequested(m_tool,mapToScene(pos));return true;
    }
    // Native Android hover positions are physical global pixels; Qt
    // item geometry and the wheel anchor use logical scene coordinates.
    bool requestRadialFromNativeGlobal(QPointF raw){
        if(!m_window||!m_window->isActive())return false;
        const auto global=raw/m_window->devicePixelRatio();
        return requestRadial(mapFromScene(m_window->mapFromGlobal(global)));
    }
    bool showContext(QPointF pos){
        const auto menu=object(canvas_context_menu(m_tool.toUtf8().constData(),pos.x(),pos.y(),true));
        const auto sections=menu.value("sections").toArray().toVariantList();
        if(sections.isEmpty())return false;
        emit contextRequested(sections,pos);return true;
    }
    bool fingerGesture(const QString &tool,QPointF pos) const {
        for(const auto &entry:m_tools){
            const auto t=entry.toMap();
            if(t.value("id").toString()==tool)
                return t.value("gesture").toBool() && (m_fingerDraw || !t.value("requires_finger_ink").toBool() || canvas_control_hit(tool.toUtf8().constData(),pos.x(),pos.y()));
        }
        return false;
    }
    Q_INVOKABLE bool importFile(const QString &id,const QUrl &url){
        if(!m_open||url.isEmpty())return false;
        bool enabled=false;
        for(const auto &entry:m_tools){
            const auto tool=entry.toMap();
            if(tool.value("id").toString()==id&&!tool.value("file_input").toStringList().isEmpty()){enabled=true;break;}
        }
        if(!enabled)return fail("Import tool is not enabled");
        QTemporaryDir scratch;
        if(!scratch.isValid())return fail("Cannot create import workspace");
        QFile input(url.isLocalFile()?url.toLocalFile():url.toString());
        if(!input.open(QIODevice::ReadOnly))return fail("Cannot read selected file");
        const auto data=input.read(128*1024*1024+1);
        if(data.isEmpty()||data.size()>128*1024*1024)return fail("File is empty or exceeds 128 MiB");
        const auto mime=QMimeDatabase().mimeTypeForData(data).name();
        const auto source=scratch.filePath("source");
        QFile copy(source);
        if(!copy.open(QIODevice::WriteOnly)||copy.write(data)!=data.size())return fail("Cannot stage source file");
        copy.close();
        QJsonArray previews;
        auto page=[&](const QImage &image,QSizeF extent,int number){
            if(image.isNull()||extent.isEmpty())return false;
            const auto path=scratch.filePath(QString("preview-%1.png").arg(previews.size()));
            if(!image.save(path,"PNG"))return false;
            previews.append(QJsonObject{{"path",path},{"width",extent.width()},{"height",extent.height()},{"page",number<0?QJsonValue(QJsonValue::Null):QJsonValue(number)}});
            return true;
        };
        if(mime=="application/pdf"){
            if(id!="phenix.media.import-pdf")return fail("Select an image file");
#ifdef Q_OS_ANDROID
            const auto result=QJniObject::callStaticObjectMethod("dev/phenix/canvas/qtpreview/PdfPreview","render",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                QJniObject::fromString(source).object<jstring>(),QJniObject::fromString(scratch.path()).object<jstring>());
            const auto response=QJsonDocument::fromJson(result.toString().toUtf8()).object();
            if(response.value("pages").toArray().isEmpty())return fail(response.value("error").toString("Cannot render PDF"));
            previews=response.value("pages").toArray();
#else
            QPdfDocument pdf(nullptr);
            if(pdf.load(source)!=QPdfDocument::Error::None)return fail("Cannot open PDF");
            if(pdf.pageCount()<1||pdf.pageCount()>64)return fail("PDF must contain 1–64 pages");
            for(int i=0;i<pdf.pageCount();++i){
                const auto extent=pdf.pagePointSize(i);
                if(extent.width()>10000||extent.height()>10000||extent.isEmpty())return fail("Invalid PDF page dimensions");
                QSize pixels=(extent*2.).toSize();
                if(pixels.width()>2048||pixels.height()>2048)pixels.scale(2048,2048,Qt::KeepAspectRatio);
                if(!page(pdf.render(i,pixels),extent,i))return fail("Cannot render PDF page");
            }
#endif
        }else if(mime.startsWith("image/")){
            QImageReader reader(source);
            reader.setAutoTransform(true);
            auto size=reader.size();
            if(!size.isValid())return fail("Unsupported image format");
            if(size.width()>2048||size.height()>2048){size.scale(2048,2048,Qt::KeepAspectRatio);reader.setScaledSize(size);}
            const auto image=reader.read();
            if(!page(image,QSizeF(image.size()),-1))return fail("Cannot decode image");
        }else return fail("Unsupported file type");
        const auto origin=QPointF(width()/2.,height()/2.);
        const QVariant inputValue=QJsonObject{{"source",source},{"mime",mime},{"previews",previews},{"origin",QJsonObject{{"x",origin.x()},{"y",origin.y()}}}}.toVariantMap();
        return action(id,inputValue);
    }
    Q_INVOKABLE void setDockGestureEdge(bool right) {
#ifdef Q_OS_ANDROID
        // Android View and Window mutations must run on its UI thread.
        QNativeInterface::QAndroidApplication::runOnAndroidMainThread([right]() -> QVariant {
            if(!QNativeInterface::QAndroidApplication::isActivityContext())return {};
            const auto context=QNativeInterface::QAndroidApplication::context();
            QJniObject::callStaticMethod<void>("dev/phenix/canvas/qtpreview/DockGestures","apply",
                "(Landroid/content/Context;Z)V",context.object<jobject>(),jboolean(right));
            return {};
        });
#else
        Q_UNUSED(right);
#endif
    }
    Q_INVOKABLE QVariant uiPreference(const QString &key,const QVariant &fallback) const {
        return QSettings().value("ui/"+key,fallback);
    }
    Q_INVOKABLE void setUiPreference(const QString &key,const QVariant &value) {
        QSettings().setValue("ui/"+key,value);
    }
    Q_INVOKABLE QVariantList defaultPins() const {
        return object(canvas_tools()).value("default_shortcuts").toArray().toVariantList();
    }
    Q_INVOKABLE QVariantMap menu(const QString &id) {
        return object(canvas_menu(id.toUtf8().constData())).toVariantMap();
    }
    double viewScale() const {return m_view.value("scale").toDouble(1.);}
    double viewRotation() const {return m_view.value("rotation").toDouble();}
    bool rotationEnabled() const {return m_rotationEnabled;}
    void setRotationEnabled(bool value){
        if(m_rotationEnabled==value)return;
        // Rebase any navigation on the next contact frame; never cancel ink.
        m_navCount=0;m_rotationEnabled=value;
        QSettings().setValue("input/viewportRotation",value);emit rotationEnabledChanged();
    }
    Q_INVOKABLE bool resetViewRotation(){
        if(!m_open||m_drawing||m_navigating)return false;
        const QPointF center(width()/2.,height()/2.);
        return navigate(m_view,center,center,1.,false,-viewRotation());
    }
    ~CanvasItem() override {
        if(m_previewCancel)m_previewCancel->store(true,std::memory_order_relaxed);
        m_previewWorkers.waitForDone();
    }
    QVariantList parameterPreviews(const QVariantList &requests) {
        return parameterPreviewsImpl(requests,true);
    }
    struct ParameterPreviewJob {qsizetype index;QString key;int w,h;};
    struct ParameterPreviewBatch {
        QVariantList results;
        std::vector<ParameterPreviewJob> pending;
        QJsonArray wire;
        double dpr=1.;
        qint64 prepareNs=0,pluginNs=0,rasterNs=0;
    };
    using ParameterSnapshot=std::shared_ptr<CanvasParameterPreviewSnapshot>;
    ParameterPreviewBatch prepareParameterPreviews(const QVariantList &requests) {
        QElapsedTimer timer;timer.start();
        ParameterPreviewBatch batch;
        for(qsizetype i=0;i<requests.size();++i)batch.results.append(QVariantMap{});
        if(!m_open||requests.size()>64)return batch;
        batch.dpr=window()?std::clamp(window()->devicePixelRatio(),1.,3.):1.;
        for(qsizetype i=0;i<requests.size();++i){
            const auto request=actionValue(requests[i]).toObject();
            const auto id=request.value("tool").toString(),key=request.value("key").toString();
            const auto w=request.value("width").toInt(),h=request.value("height").toInt();
            if(id.isEmpty()||w<8||w>1024||h<8||h>256)continue;
            const auto settings=request.value("values").toObject();
            auto context=settings;if(!key.isEmpty())context.remove(key);
            const auto cacheKey=id+"|"+key+"|"+QString::number(w)+"x"+QString::number(h)+"|"+QString::number(batch.dpr)+"|"+QString::fromUtf8(json(context));
            if(const auto *cached=m_parameterPreviews.get(cacheKey.toStdString())){batch.results[i]=*cached;continue;}
            batch.pending.push_back({i,cacheKey,w,h});
            batch.wire.append(QJsonObject{{"tool",id},{"key",key},{"values",settings},{"viewport",QJsonObject{{"width",w},{"height",h}}}});
        }
        batch.prepareNs=timer.nsecsElapsed();
        return batch;
    }
    static ParameterSnapshot captureParameterSnapshot(){
        return ParameterSnapshot(canvas_parameter_preview_snapshot(),canvas_parameter_preview_snapshot_free);
    }
    // Shared renderer; all mutable caches, painters and pixels used here
    // are job-local. Never access a live editor or CanvasItem from a worker.
    static std::vector<QVariantMap> renderParameterPreviews(ParameterPreviewBatch &batch,
            const ParameterSnapshot &snapshot,bool parallelRaster,const std::atomic_bool *cancel=nullptr){
        std::vector<QVariantMap> rendered(batch.pending.size());
        const auto stopped=[&]{return cancel&&cancel->load(std::memory_order_relaxed);};
        if(!snapshot||batch.pending.empty()||stopped())return rendered;
        QElapsedTimer timer;timer.start();
        const auto sweeps=object(canvas_parameter_preview_sweeps(snapshot.get(),json(batch.wire).constData())).value("items").toArray();
        batch.pluginNs=timer.nsecsElapsed();timer.restart();
        if(size_t(sweeps.size())!=batch.pending.size()||stopped())return rendered;
        const double dpr=batch.dpr;
        canvas_work::rendererWorkers().run(batch.pending.size(),[&](size_t i){
            if(stopped())return;
            const auto &job=batch.pending[i];
            const auto sweep=sweeps.at(qsizetype(i)).toObject();
            const auto scale=sweep.value("scale").toDouble();
            if(!sweep.contains("paths")||!std::isfinite(scale)||scale<=0.)return;
            QImage image(int(std::ceil(job.w*dpr)),int(std::ceil(job.h*dpr)),QImage::Format_ARGB32_Premultiplied);
            if(image.isNull())return;
            image.setDevicePixelRatio(dpr);image.fill(Qt::transparent);
            QPainter painter(&image);painter.setRenderHint(QPainter::Antialiasing);painter.scale(scale,scale);
            const auto wire=sweep.value("contacts").toArray();
            if(!wire.isEmpty()){
                std::vector<double> data;data.reserve(size_t(wire.size()));
                for(const auto &v:wire)data.push_back(v.toDouble());
                PreparedGroup group;
                const QJsonObject packet{{"contacts",QJsonObject{{"offset",0},{"count",wire.size()}}},{"paths",QJsonArray{}}};
                if(!prepareTypedGroup(packet,nullptr,data.data(),data.size(),group,false)||
                   !paintContactWith(&painter,group,nullptr,nullptr,cancel))return;
            }
            // Dynamic image primitives resolve bytes against the same
            // immutable notebook snapshot, never the active session.
            canvas_media::Cache images(8ll*1024*1024);
            const auto loadAsset=[&](qint64 id)->QByteArray{
                const auto size=canvas_parameter_preview_asset_len(snapshot.get(),uint64_t(id));
                if(!size||size>128*1024*1024)return {};
                QByteArray bytes(qsizetype(size),Qt::Uninitialized);
                if(!canvas_parameter_preview_asset_copy(snapshot.get(),uint64_t(id),reinterpret_cast<uint8_t*>(bytes.data()),size))return {};
                return bytes;
            };
            for(const auto &path:sweep.value("paths").toArray()){
                if(stopped())return;
                paintPreparedWith(&painter,preparePrimitive(path.toObject()),nullptr,true,images,loadAsset,false);
            }
            painter.end();
            if(stopped())return;
            QByteArray bytes;QBuffer buffer(&bytes);
            if(buffer.open(QIODevice::WriteOnly)&&image.save(&buffer,"PNG")){
                rendered[i]={{"source","data:image/png;base64,"+QString::fromLatin1(bytes.toBase64())},{"scale",scale}};
            }
        },parallelRaster);
        batch.rasterNs=timer.nsecsElapsed();
        return rendered;
    }
    QVariantList publishParameterPreviews(ParameterPreviewBatch &batch,const std::vector<QVariantMap> &rendered){
        for(size_t i=0;i<batch.pending.size()&&i<rendered.size();++i){
            const auto source=rendered[i].value("source").toString();
            if(!source.isEmpty()){
                const auto bytes=size_t(source.size())*sizeof(QChar)+sizeof(QVariantMap)+size_t(batch.pending[i].key.size())*sizeof(QChar);
                m_parameterPreviews.put(batch.pending[i].key.toStdString(),rendered[i],bytes);
            }
            batch.results[batch.pending[i].index]=rendered[i];
        }
        return batch.results;
    }
    QVariantList parameterPreviewsImpl(const QVariantList &requests,bool parallelRaster){
        auto batch=prepareParameterPreviews(requests);
        if(batch.pending.empty())return batch.results;
        const auto rendered=renderParameterPreviews(batch,captureParameterSnapshot(),parallelRaster);
        return publishParameterPreviews(batch,rendered);
    }
    // A single outstanding batch. QML keeps a single replaceable pending
    // request per visible track; no worker queue can grow with input rate.
    Q_INVOKABLE bool requestParameterPreviews(const QVariantList &requests){
        if(m_previewInFlight)return false;
        auto batch=std::make_shared<ParameterPreviewBatch>(prepareParameterPreviews(requests));
        m_previewInFlight=true;
        const auto cancel=std::make_shared<std::atomic_bool>(false);
        m_previewCancel=cancel;
        const auto snapshot=batch->pending.empty()?ParameterSnapshot{}:captureParameterSnapshot();
        m_previewWorkers.setMaxThreadCount(1);
        m_previewWorkers.start([this,batch,snapshot,cancel]{
            std::vector<QVariantMap> rendered;
            try{rendered=renderParameterPreviews(*batch,snapshot,false,cancel.get());}
            catch(...){qWarning("Parameter preview worker failed");}
            QMetaObject::invokeMethod(this,[this,batch,cancel,rendered=std::move(rendered)]{
                m_previewInFlight=false;m_previewCancel.reset();
                const bool valid=!cancel->load(std::memory_order_relaxed);
                if(qEnvironmentVariableIsSet("PHENIX_PREVIEW_PROFILE")||batch->pluginNs+batch->rasterNs>100000000)
                    qInfo("parameter preview: prepare=%.2fms plugin=%.2fms raster+encode=%.2fms jobs=%zu cancelled=%d",
                        batch->prepareNs/1e6,batch->pluginNs/1e6,batch->rasterNs/1e6,batch->pending.size(),!valid);
                emit parameterPreviewsReady(valid?publishParameterPreviews(*batch,rendered):QVariantList{},valid);
            },Qt::QueuedConnection);
        });
        return true;
    }
    Q_INVOKABLE void cancelParameterPreviews(){
        if(m_previewCancel)m_previewCancel->store(true,std::memory_order_relaxed);
    }
    QVariantMap parameterPreview(const QString &id,const QString &key,const QVariant &values,int w,int h) {
        return parameterPreviews({QVariantMap{{"tool",id},{"key",key},{"values",values},{"width",w},{"height",h}}}).value(0).toMap();
    }
    Q_INVOKABLE bool setParameter(const QString &id,const QString &key,const QVariant &value) {
        QElapsedTimer timing;timing.start();
        const auto next=actionValue(value);
        if(next.isNull()||next.isUndefined())return fail("Invalid tool parameter");
        if(m_drawing){
            const auto descriptor=object(canvas_menu(id.toUtf8().constData())).value("panel").toObject();
            if(!descriptor.value("values").toObject().contains(key))return fail("Unknown tool parameter");
            m_pendingParameters[id].insert(key,next.toVariant());
            return true;
        }
        const auto encoded=QJsonDocument(QJsonArray{next}).toJson(QJsonDocument::Compact).mid(1).chopped(1);
        const auto outcome=object(canvas_set_parameter(id.toUtf8().constData(),key.toUtf8().constData(),encoded.constData()));
        const auto applyNs=timing.nsecsElapsed();timing.restart();
        if(!outcome.value("ok").toBool())return fail(outcome.value("error").toString("Invalid tool parameter"));
        if(outcome.value("changed").toBool()){
            m_error.clear();emit errorChanged();
            if(outcome.value("refresh_scene").toBool()){
                cancel();changed();
            }else if(!m_hover.isEmpty()){
                // Brush settings change the next hover footprint, not
                // committed geometry. Invalidate only the transient paint.
                canvas_damage::FrameDamage damage;transientDamage(damage,m_hover);
                m_hover={};presentDamage(damage);
            }
            emit toolSettingsChanged();
        }
        const auto notifyNs=timing.nsecsElapsed();
        if(qEnvironmentVariableIsSet("PHENIX_PREVIEW_PROFILE")||applyNs+notifyNs>16000000)
            qInfo("parameter apply: %s/%s apply=%.2fms reload+notify=%.2fms scene=%d",
                qPrintable(id),qPrintable(key),applyNs/1e6,notifyNs/1e6,outcome.value("refresh_scene").toBool());
        return true;
    }
    Q_INVOKABLE QVariantMap objectProperties(const QString &tool,const QString &id){
        return object(canvas_object_properties(tool.toUtf8().constData(),id.toUtf8().constData())).toVariantMap();
    }
    Q_INVOKABLE QVariantMap actionResult(const QString &id,const QVariant &input){
        cancel();
        auto result=object(canvas_action_result(id.toUtf8().constData(),payload(input).constData()));
        if(result.value("ok").toBool()){
            m_error.clear();emit errorChanged();changed();emit toolSettingsChanged();
        }else if(result.isEmpty()){
            result=QJsonObject{{"ok",false},{"error","Unable to apply object edit"}};
        }
        return result.toVariantMap();
    }
    Q_INVOKABLE bool action(const QString &id, const QVariant &input) {
        cancel();
        if (!canvas_action(id.toUtf8().constData(), payload(input).constData())) return fail("Tool action failed");
        m_error.clear();emit errorChanged();
        changed();
        emit toolSettingsChanged();
        return true;
    }
    Q_INVOKABLE void activate(const QString &id) {
        if (isGesture(id)) setTool(id);
        else action(id, QVariant());
    }
    bool smoke(const QString &path) {
        if (!open(QUrl::fromLocalFile(path))) return smokeFailure("open", error());
        const QString pen = "phenix.ink.pen";
        if (!isGesture(pen)) return smokeFailure("pen not registered", QString::number(m_tools.size()));
        setTool(pen);
        begin(sample({30, 40}, 0.3, 1));
        append(sample({65, 75}, 0.8, 2));
        preview();
        if (m_preview.value("groups").toArray().isEmpty()) return smokeFailure("preview", error());
        finish();
        if (m_order.size() != 1) return smokeFailure("commit", QString::number(m_order.size()) + " " + error());
        undo();
        if (!m_order.isEmpty()) return smokeFailure("undo", QString::number(m_order.size()));
        redo();
        if (m_order.size()!=1) return smokeFailure("redo",QString::number(m_order.size()));
        if (!save()) return smokeFailure("save",error());
        if (!open(QUrl::fromLocalFile(path))) return smokeFailure("reopen",error());
        if (m_order.size()!=1) return smokeFailure("reopened objects",QString::number(m_order.size()));
        const auto originalView=m_view;
        if(!navigate(m_view,{40,60},{120,160},1.75)||m_view==originalView)return smokeFailure("navigate","view unchanged");
        const auto expectedView=m_view;
        QTemporaryDir other;
        if(!other.isValid()||!open(QUrl::fromLocalFile(other.filePath("other.canvas")))||
           m_view!=originalView||!m_order.isEmpty())return smokeFailure("independent notebook view","view leaked between notebooks");
        if(!open(QUrl::fromLocalFile(path))||m_view!=expectedView||m_order.size()!=1)
            return smokeFailure("restore notebook view","pan or zoom was lost");
        // Restore the original viewport so subsequent renderer fixtures
        // continue to test their existing world-space coordinates.
        if(!canvas_view(json(originalView).constData()))return smokeFailure("reset fixture view",error());
        reload();
        if(!save())return smokeFailure("save fixture view",error());
        std::fprintf(stderr,"Notebook viewport persistence: PASS\n");
        return true;
    }
    // Shell scenario: UI-selected parameters must reach the actual ink
    // plugin and raster output, not merely update a label.
    bool shellDeferredParameter(){
        if(m_tool!="phenix.ink.pen")return false;
        const auto count=m_order.size();
        const auto value=[&]{return menu(m_tool).value("panel").toMap().value("values").toMap().value("width").toDouble();};
        const double previous=value();
        begin(sample({320,180},1.,10));append(sample({460,180},1.,20));
        if(!setParameter(m_tool,"width",7.)||!m_drawing||value()!=previous)return false;
        finish();
        return m_order.size()==count+1 && value()==7.;
    }
    // Exercise the same navigation path as a pinch while settings are open.
    bool shellPreviewNavigation(double factor){
        return navigate(m_view,QPointF(400,240),QPointF(400,240),factor,true);
    }
    void shellClearParameterPreviews(){m_parameterPreviews.clear();}
    bool shellParameterStroke(){
        if(m_tool!="phenix.ink.pen")return false;
        const auto count=m_order.size();
        begin(sample({80,120},1.,10));append(sample({240,120},1.,20));finish();
        if(m_order.size()!=count+1)return false;
        QImage image(320,200,QImage::Format_ARGB32_Premultiplied);image.fill(Qt::white);
        {QPainter painter(&image);paint(&painter);}
        const auto pixel=image.pixelColor(160,120);
        const auto expected=QColor(220,150,150);
        const bool ok=std::abs(pixel.red()-expected.red())<=2&&std::abs(pixel.green()-expected.green())<=2&&std::abs(pixel.blue()-expected.blue())<=2
            &&image.pixelColor(160,124)!=QColor(Qt::white)&&image.pixelColor(160,128)==QColor(Qt::white);
        std::fprintf(stderr,"UI parameter stroke: %s (%d,%d,%d)\n",ok?"PASS":"FAIL",pixel.red(),pixel.green(),pixel.blue());
        return ok;
    }
    bool pluginGallery(const QString &path,const QString &artifactDir){
        const auto cases=object(canvas_scenario_catalog()).value("cases").toArray();
        if(cases.isEmpty()||!QDir().mkpath(artifactDir))return false;
        QFile manifest(artifactDir+"/manifest.tsv");
        if(!manifest.open(QIODevice::WriteOnly|QIODevice::Text))return false;
        QTextStream out(&manifest);
        out<<"tool\tmethod\tdevice\tindex\tfile\tpixel_sha256\tblank\tvisible_objects\n";
        bool ok=true;size_t rendered=0;
        for(const auto &entry:cases){
            const auto row=entry.toObject();
            const auto tool=row.value("tool").toString();
            const auto index=row.value("index").toInteger(-1);
            if(tool.isEmpty()||index<0||!canvas_scenario_replay(tool.toUtf8().constData(),size_t(index),path.toUtf8().constData())){
                std::fprintf(stderr,"scenario replay failed: %s/%lld\n",qPrintable(tool),static_cast<long long>(index));ok=false;continue;
            }
            // Fresh editor and independent presentation cache for every case.
            cancel();m_save.stop();m_open=true;m_tool=tool;m_error.clear();
            m_groups.clear();m_preparedGroups.clear();m_preparedOverlay.clear();m_overlay={};
            m_images.clear();m_cache={};m_cachedCount=0;m_viewCache.clear();m_worldTiles.clear();m_tileAnchorValid=false;
            m_order={};m_liveIds={};m_view={};m_sceneBounds.reset();m_sceneSlots.clear();
            if(!canvas_contact_rendering(true)){ok=false;continue;}
            reload(true);
            if(!m_error.isEmpty()){ok=false;continue;}
            QImage image(640,480,QImage::Format_ARGB32_Premultiplied);
            const QColor paper("#faf9f4");image.fill(paper);
            {QPainter painter(&image);paint(&painter);}
            if(tool=="phenix.ink.highlighter"&&row.value("method").toString()=="overlapping-strokes"){
                const auto single=image.pixelColor(40,50);
                if(m_order.size()!=2||single==paper||single!=image.pixelColor(70,50)||single!=image.pixelColor(70,35)){
                    std::fprintf(stderr,"Highlighter overlap must preserve opacity and two object identities\n");ok=false;
                }
            }
            if(tool=="phenix.ink.pencil"&&row.value("method").toString()=="pigment-buildup"){
                bool historyOk=m_order.size()==4;
                for(int pass=0;pass<3;++pass)historyOk=canvas_undo()&&historyOk;
                reload();
                QImage single(image.size(),image.format());single.fill(paper);
                {QPainter painter(&single);paint(&painter);}
                historyOk=historyOk&&m_order.size()==1;
                bool darker=false,monotonic=true;
                for(int y=0;y<image.height();++y){
                    for(int x=0;x<image.width();++x){
                        const auto a=single.pixelColor(x,y),b=image.pixelColor(x,y);
                        darker|=b.red()<a.red();
                        // Allow one least-significant-bit rounding difference
                        // in the native premultiplied-alpha implementation.
                        monotonic&=b.red()<=a.red()+1&&b.green()<=a.green()+1&&b.blue()<=a.blue()+1;
                        monotonic&=b.red()>=89&&b.green()>=89&&b.blue()>=89;
                    }
                }
                for(int pass=0;pass<3;++pass)historyOk=canvas_redo()&&historyOk;
                reload();
                QImage restored(image.size(),image.format());restored.fill(paper);
                {QPainter painter(&restored);paint(&painter);}
                if(!historyOk||!darker||!monotonic||restored!=image||m_order.size()!=4){
                    std::fprintf(stderr,"Graphite buildup must darken toward pigment color and undo/redo exactly\n");ok=false;
                }
                if(!single.save(artifactDir+"/"+QString("%1-%2-single.png").arg(tool).arg(index)))ok=false;
            }
            const auto file=QString("%1-%2.png").arg(tool).arg(index);
            if(!image.save(artifactDir+"/"+file)){ok=false;continue;}
            const auto bytes=QByteArray::fromRawData(reinterpret_cast<const char*>(image.constBits()),image.sizeInBytes());
            const auto digest=QCryptographicHash::hash(bytes,QCryptographicHash::Sha256).toHex();
            bool blank=true;
            for(int y=0;y<image.height()&&blank;++y){
                const auto *pixels=reinterpret_cast<const QRgb*>(image.constScanLine(y));
                for(int x=0;x<image.width();++x)if(pixels[x]!=paper.rgba()){blank=false;break;}
            }
            out<<tool<<'\t'<<row.value("method").toString()<<'\t'<<row.value("device").toString()<<'\t'<<index<<'\t'<<file<<'\t'<<digest<<'\t'<<(blank?1:0)<<'\t'<<m_order.size()<<'\n';
            ++rendered;
        }
        out.flush();
        std::fprintf(stderr,"plugin gallery: %zu/%lld rendered\n",rendered,static_cast<long long>(cases.size()));
        return ok&&rendered==size_t(cases.size())&&out.status()==QTextStream::Ok;
    }
    bool inputScenario(const QString &name,const QString &path,const QString &artifactDir) {
        auto check=[&](bool ok,const char *step){
            std::fprintf(stderr,"input/%s: %s: %s\n",qPrintable(name),step,ok?"PASS":"FAIL");
            return ok;
        };
        // A quick shape commits an unpainted mathematical definition and a
        // painted appearance. Test both storage and visible content.
        auto paintedIds=[&](){
            QStringList result;
            for(const auto &id:m_order){
                const auto k=key(id);
                const auto g=m_preparedGroups.constFind(k);
                if(g!=m_preparedGroups.cend()){
                    if(!g->primitives.empty())result.append(k);
                }else if(!m_groups.value(k).value("paths").toArray().isEmpty())result.append(k);
            }
            return result;
        };
        if(!check(open(QUrl::fromLocalFile(path)),"open")) return false;
        if(!check(installBindings(InputAdapter::defaults()),"default profile")) return false;
        setTool("phenix.ink.pen");
        auto keyEvent=[&](int key,Qt::KeyboardModifiers mods,bool down){
            QKeyEvent event(down?QEvent::KeyPress:QEvent::KeyRelease,key,mods);
            if(down) keyPressEvent(&event);else keyReleaseEvent(&event);
        };
        auto mouse=[&](QEvent::Type type,QPointF p,Qt::MouseButton button,Qt::MouseButtons buttons,Qt::KeyboardModifiers mods=Qt::NoModifier){
            QMouseEvent event(type,p,p,button,buttons,mods);
            if(type==QEvent::MouseButtonPress)mousePressEvent(&event);
            else if(type==QEvent::MouseButtonRelease)mouseReleaseEvent(&event);
            else mouseMoveEvent(&event);
        };
        auto drag=[&](QPointF a,QPointF b,Qt::MouseButton button=Qt::LeftButton){
            mouse(QEvent::MouseButtonPress,a,button,button);
            mouse(QEvent::MouseMove,b,Qt::NoButton,button);
            mouse(QEvent::MouseButtonRelease,b,button,Qt::NoButton);
        };
        bool ok=true;
        if(name=="mouse"){
            drag({30,40},{90,50});
            ok &= check(m_order.size()==1,"left drag creates ink");
            const auto before=m_view;
            drag({30,40},{80,80},Qt::MiddleButton);
            ok &= check(m_order.size()==1 && m_view!=before,"middle drag pans");
            mouse(QEvent::MouseButtonPress,{30,40},Qt::RightButton,Qt::RightButton);
            ok &= check(!m_drawing,"unbound right button does not draw");
            mouse(QEvent::MouseButtonRelease,{30,40},Qt::RightButton,Qt::NoButton);
        }else if(name=="keyboard"){
            drag({30,40},{90,50});
            keyEvent(Qt::Key_Z,Qt::ControlModifier,true);
            keyEvent(Qt::Key_Z,Qt::ControlModifier,false);
            ok &= check(m_order.isEmpty(),"Ctrl+Z undoes");
            keyEvent(Qt::Key_Y,Qt::ControlModifier,true);
            keyEvent(Qt::Key_Y,Qt::ControlModifier,false);
            ok &= check(m_order.size()==1,"Ctrl+Y redoes");
            keyEvent(Qt::Key_Space,Qt::NoModifier,true);
            mouse(QEvent::MouseButtonPress,{30,40},Qt::LeftButton,Qt::LeftButton);
            ok &= check(m_gestureTool=="phenix.navigation.pan","Space + drag resolves pan");
            keyEvent(Qt::Key_Space,Qt::NoModifier,false);
            mouse(QEvent::MouseMove,{80,80},Qt::NoButton,Qt::LeftButton);
            ok &= check(m_gestureTool=="phenix.navigation.pan","released modifier does not change gesture");
            mouse(QEvent::MouseButtonRelease,{80,80},Qt::LeftButton,Qt::NoButton);
            mouse(QEvent::MouseButtonPress,{40,60},Qt::LeftButton,Qt::LeftButton);
            keyEvent(Qt::Key_Escape,Qt::NoModifier,true);
            keyEvent(Qt::Key_Escape,Qt::NoModifier,false);
            mouse(QEvent::MouseButtonRelease,{90,80},Qt::LeftButton,Qt::NoButton);
            ok &= check(!m_drawing && m_order.size()==1,"Escape cancels without commit");
            // Reset the viewport for stable hit locations; verify the actual
            // Qt keyboard adapter plus selection plugin, not only Rust routing.
            canvas_view("{\"offset\":{\"x\":0,\"y\":0},\"scale\":1}");
            reload();
            drag({30,100},{90,100});
            keyEvent(Qt::Key_Q,Qt::NoModifier,true);
            mouse(QEvent::MouseButtonPress,{55,44},Qt::LeftButton,Qt::LeftButton);
            ok &= check(m_gestureTool=="phenix.selection.select"&&m_tool=="phenix.ink.pen",
                "Q temporarily selects without switching active ink");
            keyEvent(Qt::Key_Q,Qt::NoModifier,false);
            ok &= check(m_gestureTool=="phenix.selection.select","temporary selection stays latched through release");
            mouse(QEvent::MouseButtonRelease,{55,44},Qt::LeftButton,Qt::NoButton);
            ok &= check(m_order.size()==2&&m_tool=="phenix.ink.pen"&&!m_drawing,"temporary selection commits without adding ink");
            keyEvent(Qt::Key_Escape,Qt::NoModifier,true);
            keyEvent(Qt::Key_Escape,Qt::NoModifier,false);
            keyEvent(Qt::Key_V,Qt::NoModifier,true);
            keyEvent(Qt::Key_V,Qt::NoModifier,false);
            mouse(QEvent::MouseButtonPress,{55,44},Qt::LeftButton,Qt::LeftButton);
            mouse(QEvent::MouseButtonRelease,{55,44},Qt::LeftButton,Qt::NoButton);
            keyEvent(Qt::Key_Shift,Qt::ShiftModifier,true);
            mouse(QEvent::MouseButtonPress,{55,100},Qt::LeftButton,Qt::LeftButton,Qt::ShiftModifier);
            ok &= check(m_gestureTool=="phenix.selection.select"&&
                m_gestureInvocation.value("settings").toObject().value("operation").toString()=="add",
                "Shift invokes additive selection without switching tools");
            keyEvent(Qt::Key_Shift,Qt::NoModifier,false);
            mouse(QEvent::MouseButtonRelease,{55,100},Qt::LeftButton,Qt::NoButton);
            keyEvent(Qt::Key_Delete,Qt::NoModifier,true);
            keyEvent(Qt::Key_Delete,Qt::NoModifier,false);
            ok &= check(m_order.isEmpty(),"Delete removes both selected objects");
        }else if(name=="pen"){
            // Construct real Qt tablet event payloads; delivery is direct to
            // the same window filter used by platform tablet events.
            QPointingDevice device("Scenario pen",123,QInputDevice::DeviceType::Stylus,
                QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure|QInputDevice::Capability::XTilt|QInputDevice::Capability::YTilt,1,3);
            auto tablet=[&](QEvent::Type type,QPointF p,double pressure,Qt::MouseButton button,Qt::MouseButtons buttons){
                const auto scene=mapToScene(p);
                QTabletEvent event(type,&device,scene,scene,pressure,15,20,0,0,0,Qt::NoModifier,button,buttons);
                eventFilter(m_window.data(),&event);
            };
            // Native tablet events over a floating panel belong to the UI,
            // not the canvas. This also exercises the window event filter.
            QQuickItem exclusion(this);
            exclusion.setPosition({10,10});exclusion.setSize({100,20});
            setInputExclusion(&exclusion);
            tablet(QEvent::TabletPress,{30,20},0.5,Qt::LeftButton,Qt::LeftButton);
            ok &= check(!m_drawing,"tablet press over dock is not ink");
            tablet(QEvent::TabletMove,{200,100},0.5,Qt::NoButton,Qt::LeftButton);
            ok &= check(!m_drawing && m_uiTabletDevice.has_value(),"dock pen drag retains UI ownership");
            tablet(QEvent::TabletRelease,{200,100},0.,Qt::LeftButton,Qt::NoButton);
            ok &= check(!m_drawing && !m_uiTabletDevice.has_value(),"dock pen release clears UI ownership");
            setInputExclusion(nullptr);
            int radialRequests=0;QPointF radialAt;
            const auto radialConnection=connect(this,&CanvasItem::radialRequested,this,[&](const QString &tool,QPointF pos){
                if(tool=="phenix.ink.pen"){++radialRequests;radialAt=mapFromScene(pos);}
            });
            tablet(QEvent::TabletMove,{220,160},0.,Qt::NoButton,Qt::NoButton);
            keyEvent(Qt::Key_E,Qt::NoModifier,true);keyEvent(Qt::Key_E,Qt::NoModifier,false);
            ok &= check(radialRequests==1&&QLineF(radialAt,{220,160}).length()<.01&&!m_drawing&&m_order.isEmpty()&&m_tool=="phenix.ink.pen","hover E opens radial settings without drawing or changing tool");
            tablet(QEvent::TabletPress,{230,170},0.,Qt::RightButton,Qt::RightButton);
            tablet(QEvent::TabletMove,{250,170},0.,Qt::NoButton,Qt::RightButton);
            tablet(QEvent::TabletRelease,{250,170},0.,Qt::RightButton,Qt::NoButton);
            ok &= check(radialRequests==2&&QLineF(radialAt,{230,170}).length()<.01&&!m_drawing&&m_order.isEmpty()&&!m_radialButtonLatched,"barrel-only hover opens once and consumes release");
            disconnect(radialConnection);
            tablet(QEvent::TabletPress,{30,40},0.2,Qt::LeftButton,Qt::LeftButton);
            tablet(QEvent::TabletMove,{55,45},0.5,Qt::NoButton,Qt::LeftButton);
            tablet(QEvent::TabletMove,{90,50},0.9,Qt::NoButton,Qt::LeftButton);
            ok &= check(m_tablet && m_samples.size()==3,"pressure samples routed");
            ok &= check((m_samples.front().flags&CANVAS_SAMPLE_TILT)!=0,"tilt normalized");
            const auto count=m_samples.size();
            handleTouch(QEvent::TouchBegin,{{10,10},{20,20}},{},1,Qt::NoModifier);
            ok &= check(m_tablet && m_samples.size()==count && !m_navigating,"palm contact cannot interrupt pen");
            tablet(QEvent::TabletRelease,{600,450},0.,Qt::LeftButton,Qt::NoButton);
            ok &= check(m_order.size()==1 && !m_drawing,"tablet release commits once");
            QImage releaseFrame(640,480,QImage::Format_ARGB32_Premultiplied);
            releaseFrame.fill(Qt::white);
            {QPainter p(&releaseFrame);paint(&p);}
            ok &= check(releaseFrame.pixelColor(400,300)==QColor(Qt::white),"zero-pressure release does not draw hover tail");
            const auto beforePalm=m_view;
            handleTouch(QEvent::TouchUpdate,{{10,10},{40,40}},{},2,Qt::NoModifier);
            handleTouch(QEvent::TouchUpdate,{{5,5},{70,70}},{},3,Qt::NoModifier);
            ok &= check(!m_navigating && m_view==beforePalm,"palm remains ignored after pen lift");
            handleTouch(QEvent::TouchEnd,{},QPointF(70,70),4,Qt::NoModifier);
            handleTouch(QEvent::TouchBegin,{{20,20},{50,50}},{},5,Qt::NoModifier);
            ok &= check(m_navigating,"new touch sequence can navigate");
            handleTouch(QEvent::TouchEnd,{},QPointF(50,50),6,Qt::NoModifier);
            tablet(QEvent::TabletPress,{55,40},0.8,Qt::LeftButton,Qt::LeftButton|Qt::RightButton);
            ok &= check(m_gestureTool!=m_tool && m_gestureTool.startsWith("phenix.ink."),"barrel hold selects eraser");
            tablet(QEvent::TabletMove,{55,55},0.8,Qt::NoButton,Qt::LeftButton|Qt::RightButton);
            tablet(QEvent::TabletRelease,{55,55},0.8,Qt::LeftButton,Qt::NoButton);
            ok &= check(m_order.isEmpty(),"eraser removes stroke");
            // Exercise the real append path without timing a 20k-event
            // platform dispatch loop or committing an unrelated test stroke.
            auto longSample=canvas_detail::pointerSample(QPointF(30,40),0.5,0);
            begin(longSample);
            for(size_t i=1;i<=20000;++i){longSample.x=30.+double(i%200);longSample.time_ms=double(i);append(longSample);}
            ok &= check(m_samples.size()==20001 && m_samples.back().time_ms==20000.,"long gesture retains final sample");
            cancel();
        }else if(name=="touch"){
            setFingerDraw(false);
            const auto before=m_view;
            handleTouch(QEvent::TouchBegin,{{30,40}},{},1,Qt::NoModifier);
            handleTouch(QEvent::TouchUpdate,{{80,50}},{},2,Qt::NoModifier);
            handleTouch(QEvent::TouchEnd,{},QPointF(80,50),3,Qt::NoModifier);
            ok &= check(m_order.isEmpty() && !m_drawing && m_view.value("offset")!=before.value("offset"),"finger pans without drawing by default");
            setFingerDraw(true);
            handleTouch(QEvent::TouchBegin,{{30,40}},{},4,Qt::NoModifier);
            handleTouch(QEvent::TouchUpdate,{{80,50}},{},5,Qt::NoModifier);
            handleTouch(QEvent::TouchEnd,{},QPointF(80,50),6,Qt::NoModifier);
            ok &= check(m_order.size()==1 && !m_drawing,"optional finger drawing commits once");
            // Native-equivalent stable contact IDs, simultaneous and staggered releases.
            const auto contacts=[](int count,bool released){
                QJsonArray out;
                for(int i=0;i<count;++i)out.append(QJsonObject{{"id",i+10},{"x",30.+i*40.},{"y",60.},{"released",released}});
                return out;
            };
            const auto tapView=m_view;
            handleTouch(QEvent::TouchBegin,{{30,60},{70,60}},{},20,Qt::NoModifier,contacts(2,false));
            ok &= check(m_order.size()==1,"two-finger tap does not undo before release");
            handleTouch(QEvent::TouchEnd,{},QPointF(70,60),60,Qt::NoModifier,contacts(2,true));
            ok &= check(m_order.isEmpty()&&m_view==tapView&&m_tool=="phenix.ink.pen","two-finger tap undoes once without navigation");
            handleTouch(QEvent::TouchBegin,{{30,60},{70,60},{110,60}},{},100,Qt::NoModifier,contacts(3,false));
            handleTouch(QEvent::TouchEnd,{},QPointF(110,60),140,Qt::NoModifier,contacts(3,true));
            ok &= check(m_order.size()==1&&m_view==tapView&&m_tool=="phenix.ink.pen","three-finger tap redoes once without navigation");
            auto profile=InputAdapter::defaults();
            for(int i=0;i<profile.size();++i){
                auto b=profile[i].toObject();
                if(b.value("chord").toArray()==QJsonArray{"touch.tap2"}){profile.removeAt(i);break;}
            }
            ok &= check(installBindings(profile),"touch command binding can be removed");
            handleTouch(QEvent::TouchBegin,{{30,60},{70,60}},{},150,Qt::NoModifier,contacts(2,false));
            handleTouch(QEvent::TouchEnd,{},QPointF(70,60),190,Qt::NoModifier,contacts(2,true));
            ok &= check(m_order.size()==1,"unbound touch tap does not edit");
            ok &= check(installBindings(InputAdapter::defaults()),"restore default touch bindings");
            handleTouch(QEvent::TouchBegin,{{30,60}},{},7,Qt::NoModifier);
            handleTouch(QEvent::TouchUpdate,{{30,60},{80,60}},{},8,Qt::NoModifier);
            ok &= check(!m_drawing && m_navigating,"second contact cancels uncommitted ink");
            handleTouch(QEvent::TouchUpdate,{{20,70},{100,70}},{},9,Qt::NoModifier);
            ok &= check(m_view.value("scale").toDouble()>before.value("scale").toDouble() && m_order.size()==1,"pinch zooms without ink");
            handleTouch(QEvent::TouchEnd,{},QPointF(100,70),10,Qt::NoModifier);
            ok &= check(!m_navigating,"lift ends navigation");
            handleTouch(QEvent::TouchBegin,{{30,60}},{},11,Qt::NoModifier);
            handleTouch(QEvent::TouchCancel,{},{},12,Qt::NoModifier);
            ok &= check(!m_drawing && m_order.size()==1,"touch cancellation does not commit");
            setFingerDraw(false);
            canvas_view("{\"offset\":{\"x\":0,\"y\":0},\"scale\":1}");reload();
            setRotationEnabled(true);
            const auto pair=[](QPointF a,QPointF b,bool reversed){
                QJsonObject x{{"id",10},{"x",a.x()},{"y",a.y()},{"released",false}};
                QJsonObject y{{"id",20},{"x",b.x()},{"y",b.y()},{"released",false}};
                return reversed?QJsonArray{y,x}:QJsonArray{x,y};
            };
            const auto start=QPointF(80,100),end=QPointF(120,100);
            const auto rotatedA=QPointF(100,80),rotatedB=QPointF(100,120);
            handleTouch(QEvent::TouchBegin,{start,end},{},1000,Qt::NoModifier,pair(start,end,false));
            handleTouch(QEvent::TouchUpdate,{rotatedB,rotatedA},{},1040,Qt::NoModifier,pair(rotatedA,rotatedB,true));
            ok &= check(std::abs(viewRotation()-3.14159265358979323846/2.)<1e-8&&
                QLineF(canvas_detail::viewTransform(m_view).map(QPointF(100,100)),QPointF(100,100)).length()<1e-6&&m_order.size()==1,
                "touch rotation keeps centroid fixed despite reversed contact order");
            handleTouch(QEvent::TouchCancel,{},{},1050,Qt::NoModifier);
            ok &= check(resetViewRotation()&&viewRotation()==0.,"touch rotation reset");
            canvas_view("{\"offset\":{\"x\":0,\"y\":0},\"scale\":1}");reload();
            setTool("phenix.geometry.rectangle-tool");
            handleTouch(QEvent::TouchBegin,{{100,90}},{},13,Qt::NoModifier);
            handleTouch(QEvent::TouchUpdate,{{180,150}},{},14,Qt::NoModifier);
            handleTouch(QEvent::TouchEnd,{},QPointF(180,150),15,Qt::NoModifier);
            ok &= check(m_order.size()==3 && paintedIds().size()==2,"touch construction works with finger ink disabled");
            const auto definition=key(m_order.size()==3?m_order.at(1):QJsonValue());
            setTool("phenix.selection.select");
            handleTouch(QEvent::TouchBegin,{{140,90}},{},16,Qt::NoModifier);
            handleTouch(QEvent::TouchEnd,{},QPointF(140,90),17,Qt::NoModifier);
            action("phenix.selection.delete",QVariant());
            ok &= check(m_order.size()==2 && paintedIds().size()==1 && m_order.size()>1 && key(m_order.at(1))==definition,"touch selection deletes artwork but preserves construction");
        }else if(name=="trackpad"){
            // Rotation-ready cache math: a quarter turn must retain its
            // uniform scale but never alias unrotated or reflected tiles.
            const QTransform straight(2.,0.,0.,2.,10.,20.);
            const QTransform quarter(0.,2.,-2.,0.,10.,20.);
            const QTransform moved(0.,2.,-2.,0.,40.,70.);
            const QTransform half(-2.,0.,0.,-2.,10.,20.);
            ok &= check(canvas_detail::cameraScale(quarter)==2.&&canvas_detail::cameraScale(half)==2.,
                "camera scale survives quarter and half turns");
            ok &= check(!canvas_detail::sameCameraLinear(straight,quarter)&&canvas_detail::sameCameraLinear(quarter,moved),
                "only translation permits pan-only prefetch");
            ok &= check(canvas_detail::rasterLinearKey(straight,.5)!=canvas_detail::rasterLinearKey(quarter,.5)&&
                canvas_detail::rasterLinearKey(quarter,.5)!=canvas_detail::rasterLinearKey(half,.5)&&
                canvas_detail::rasterLinearKey(quarter,.5)==canvas_detail::rasterLinearKey(moved,.5),
                "raster orientation is part of tile identity, translation is separate");
            drag({30,40},{90,50});
            auto scroll=[&](QPoint pixels,QPoint angles,Qt::KeyboardModifiers mods){
                QWheelEvent event(QPointF(50,50),QPointF(50,50),pixels,angles,Qt::NoButton,mods,Qt::ScrollUpdate,false);
                wheelEvent(&event);
            };
            const auto before=m_view;
            scroll({14,-25},{},Qt::NoModifier);
            ok &= check(m_view.value("scale")==before.value("scale") && m_view.value("offset")!=before.value("offset"),"precise scroll pans");
            scroll({0,25},{},Qt::ControlModifier);
            const double zoomed=m_view.value("scale").toDouble();
            ok &= check(zoomed>before.value("scale").toDouble(),"Ctrl + precise scroll zooms");
            scroll({},{0,120},Qt::NoModifier);
            ok &= check(m_view.value("scale").toDouble()>zoomed && m_order.size()==1,"wheel zooms without ink");
            const auto beforePinch=m_view;
            ok &= check(handleNativeGesture(Qt::ZoomNativeGesture,{50,50},0.2,{}),"native pinch handled");
            ok &= check(m_view.value("scale").toDouble()>beforePinch.value("scale").toDouble(),"native pinch zooms");
            const auto beforePan=m_view;
            ok &= check(handleNativeGesture(Qt::PanNativeGesture,{50,50},0,{12,-8}),"native pan handled");
            ok &= check(m_view.value("offset")!=beforePan.value("offset"),"native pan translates");
            setRotationEnabled(true);
            const auto beforeRotate=m_view;
            const auto anchor=canvas_detail::viewTransform(beforeRotate).inverted().map(QPointF(50,50));
            ok &= check(handleNativeGesture(Qt::RotateNativeGesture,{50,50},20,{}),"native rotation handled");
            ok &= check(std::abs(viewRotation()-20.*3.14159265358979323846/180.)<1e-8&&
                QLineF(canvas_detail::viewTransform(m_view).map(anchor),QPointF(50,50)).length()<1e-6&&m_order.size()==1,
                "native rotation preserves anchor and document");
            setRotationEnabled(false);const auto locked=m_view;
            ok &= check(handleNativeGesture(Qt::RotateNativeGesture,{50,50},30,{})&&m_view==locked,"rotation lock consumes twist without changing view");
            ok &= check(resetViewRotation()&&viewRotation()==0.&&viewScale()==locked.value("scale").toDouble(),"reset preserves zoom");
            setRotationEnabled(true);
            mouse(QEvent::MouseButtonPress,{30,80},Qt::LeftButton,Qt::LeftButton);
            const auto during=m_view;
            scroll({10,10},{},Qt::NoModifier);
            ok &= check(m_view==during,"scroll cannot interrupt active ink");
            ok &= check(!handleNativeGesture(Qt::ZoomNativeGesture,{50,50},0.2,{}) && m_view==during,"pinch cannot interrupt ink");
            mouse(QEvent::MouseButtonRelease,{60,90},Qt::LeftButton,Qt::NoButton);
        }else if(name=="parity"){
            // Same construction result through each frontend adapter, using
            // both capture gestures for the same representation.
            QPointingDevice penDevice("Parity pen",987,QInputDevice::DeviceType::Stylus,QPointingDevice::PointerType::Pen,
                QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,1,3);
            QPointingDevice padDevice("Parity pad",988,QInputDevice::DeviceType::TouchPad,QPointingDevice::PointerType::Finger,
                QInputDevice::Capability::Position,2,3);
            QJsonObject reference;
            auto gesture=[&](const QString &kind,QPointF a,QPointF b){
                if(kind=="touch"){
                    handleTouch(QEvent::TouchBegin,{a},{},1,Qt::NoModifier);
                    if(a!=b)handleTouch(QEvent::TouchUpdate,{b},{},2,Qt::NoModifier);
                    handleTouch(QEvent::TouchEnd,{},b,3,Qt::NoModifier);
                }else if(kind=="pen"){
                    auto tablet=[&](QEvent::Type type,QPointF p,Qt::MouseButton button,Qt::MouseButtons buttons){
                        const auto scene=mapToScene(p);
                        QTabletEvent event(type,&penDevice,scene,scene,0.6,15,20,0,0,0,Qt::NoModifier,button,buttons);
                        eventFilter(m_window.data(),&event);
                    };
                    tablet(QEvent::TabletPress,a,Qt::LeftButton,Qt::LeftButton);
                    if(a!=b)tablet(QEvent::TabletMove,b,Qt::NoButton,Qt::LeftButton);
                    tablet(QEvent::TabletRelease,b,Qt::LeftButton,Qt::NoButton);
                }else if(kind=="trackpad"){
                    QMouseEvent press(QEvent::MouseButtonPress,a,a,a,Qt::LeftButton,Qt::LeftButton,Qt::NoModifier,&padDevice);
                    mousePressEvent(&press);
                    if(a!=b){QMouseEvent move(QEvent::MouseMove,b,b,b,Qt::NoButton,Qt::LeftButton,Qt::NoModifier,&padDevice);mouseMoveEvent(&move);}
                    QMouseEvent release(QEvent::MouseButtonRelease,b,b,b,Qt::LeftButton,Qt::NoButton,Qt::NoModifier,&padDevice);
                    mouseReleaseEvent(&release);
                }else drag(a,b);
            };
            for(const auto &kind:QStringList{"mouse","pen","touch","trackpad"}){
                for(int taps=0;taps<2;++taps){
                    if(!open(QUrl::fromLocalFile(path+"-"+kind+QString::number(taps))))return false;
                    setFingerDraw(false);setTool("phenix.geometry.rectangle-tool");
                    if(taps){gesture(kind,{100,80},{100,80});ok &= check(m_order.isEmpty() && m_interaction.value("pending").toBool(),"first point remains pending");gesture(kind,{220,170},{220,170});}
                    else gesture(kind,{100,80},{220,170});
                    const auto painted=paintedIds();
                    const bool committed=m_order.size()==2 && painted.size()==1;
                    ok &= check(committed,"rectangle and definition commit through device adapter");
                    if(!committed)continue;
                    const auto definition=key(m_order.first());
                    ok &= check(painted.first()!=definition,"definition is unpainted");
                    // Compare native geometry by rendering the painted group,
                    // independent of the chosen transport representation.
                    QImage image(640,480,QImage::Format_ARGB32_Premultiplied);image.fill(Qt::white);
                    {QPainter painter(&image);painter.setRenderHint(QPainter::Antialiasing);drawCommitted(&painter,painted.first());}
                    QByteArray pixels(reinterpret_cast<const char *>(image.constBits()),image.sizeInBytes());
                    QJsonObject group{{"pixels",QString::fromLatin1(QCryptographicHash::hash(pixels,QCryptographicHash::Sha256).toHex())}};
                    if(reference.isEmpty())reference=group;
                    else ok &= check(reference==group,"same rectangle render geometry across devices and capture methods");
                    setTool("phenix.selection.select");
                    gesture(kind,{160,80},{160,80});
                    action("phenix.selection.delete",QVariant());
                    ok &= check(m_order.size()==1 && paintedIds().isEmpty() && key(m_order.first())==definition,"same artwork deletion and retained definition across devices");
                }
            }
        }else if(name=="media"){
            QTemporaryDir files;
            QImage img(64,32,QImage::Format_ARGB32);img.fill(QColor("#4477aa"));
            const auto source=files.filePath("image.png");
            ok &= check(img.save(source),"create image fixture");
            bool registered=false;
            for(const auto &entry:m_tools)if(entry.toMap().value("id").toString()=="phenix.media.import")registered=true;
            ok &= check(registered,"image import available in tool catalog");
            ok &= check(importFile("phenix.media.import",QUrl::fromLocalFile(source))&&m_order.size()==1,"image file imports as an editable object");
            ok &= check(!importFile("phenix.media.import-pdf",QUrl::fromLocalFile(source))&&m_order.size()==1,"deferred PDF import cannot create content");
            ok &= check(!isGesture("phenix.media.import-pdf"),"deferred PDF creation absent");
            setTool("phenix.ink.pen");
            drag({30,35},{60,45});
            ok &= check(m_order.size()==2,"can draw after image import");
            ok &= check(!isGesture("phenix.table.create"),"deferred table creation absent");
        }else if(name=="mixed"){
            drag({30,40},{90,50});
            mouse(QEvent::MouseButtonPress,{40,65},Qt::LeftButton,Qt::LeftButton);
            QFocusEvent lost(QEvent::FocusOut,Qt::OtherFocusReason);focusOutEvent(&lost);
            mouse(QEvent::MouseButtonRelease,{90,80},Qt::LeftButton,Qt::NoButton);
            ok &= check(!m_drawing && m_order.size()==1,"focus loss cancels gesture");
            drag({30,80},{90,90});
            ok &= check(m_order.size()==2,"next gesture recovers");
            mouse(QEvent::MouseButtonPress,{30,110},Qt::LeftButton,Qt::LeftButton);
            const auto before=m_samples.size();
            QPointingDevice otherPen("Other pen",456,QInputDevice::DeviceType::Stylus,
                QPointingDevice::PointerType::Pen,QInputDevice::Capability::Position|QInputDevice::Capability::Pressure,1,3);
            QTabletEvent foreign(QEvent::TabletPress,&otherPen,mapToScene({50,120}),mapToScene({50,120}),0.5,0,0,0,0,0,Qt::NoModifier,Qt::LeftButton,Qt::LeftButton);
            eventFilter(m_window.data(),&foreign);
            ok &= check(m_drawing && !m_tablet && m_samples.size()==before,"pen cannot steal mouse gesture");
            handleTouch(QEvent::TouchBegin,{{20,20},{40,40}},{},1,Qt::NoModifier);
            mouse(QEvent::MouseButtonRelease,{90,115},Qt::LeftButton,Qt::NoButton);
            handleTouch(QEvent::TouchUpdate,{{15,15},{50,50}},{},2,Qt::NoModifier);
            ok &= check(!m_navigating && m_order.size()==3,"foreign touch cannot resume after mouse release");
            handleTouch(QEvent::TouchEnd,{},QPointF(50,50),3,Qt::NoModifier);
        }else return false;
        if(!artifactDir.isEmpty()){
            QDir().mkpath(artifactDir);
            QImage image(240,180,QImage::Format_ARGB32_Premultiplied);
            image.fill(QColor("#faf9f4"));
            {QPainter painter(&image);paint(&painter);}
            ok &= check(image.save(artifactDir+"/input-"+name+".png"),"capture render");
        }
        return ok;
    }
    // Exercise the real window, not an isolated shader or an offscreen
    // QPainter substitute. grabWindow includes synchronous frame readback;
    // report it separately from CPU preview preparation.
    bool contactSceneBench(const QString &path,const QString &artifactDir,bool expectGpu){
        if(m_hybrid!=expectGpu||!open(QUrl::fromLocalFile(path))||!window())return false;
        QDir().mkpath(artifactDir);
        const QString mode=expectGpu?"gpu-accum":"cpu";
        auto capture=[&]{
            QCoreApplication::processEvents();
            return window()->grabWindow();
        };
        auto check=[&](bool passed,const char *what){
            std::fprintf(stderr,"contact-scene/%s %s: %s\n",qPrintable(mode),what,passed?"PASS":"FAIL");return passed;
        };
        auto stroke=[&](const QString &tool,QPointF a,QPointF b){
            setTool(tool);begin(sample(a,.9,0));append(sample(b,.9,8));preview();m_frame.stop();finish();
        };
        const QString pencil="phenix.ink.pencil",pen="phenix.ink.pen",highlighter="phenix.ink.highlighter";
        setTool(pencil);
        if(!setParameter(pencil,"width",24.))return false;
        const auto blank=capture();
        if(blank.isNull()||!blank.save(artifactDir+"/contact-"+mode+"-blank.png"))return false;
        const auto priorDamage=m_partialFrameUpdates;
        begin(sample({60,150},.9,0));append(sample({580,150},.9,8));preview();m_frame.stop();
        if(!expectGpu&&!check(m_partialFrameUpdates>priorDamage,"contact-only preview schedules software damage"))return false;
        const auto live=capture();
        const bool liveMesh=std::any_of(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return bool(g.contact);});
        // Preserve the actual failed frame for diagnosis, too.
        if(!live.isNull()&&!live.save(artifactDir+"/contact-"+mode+"-live.png"))return false;
        if(!check(liveMesh&&!live.isNull()&&live!=blank,"live preview uses shared analytic contacts")){
            std::fprintf(stderr,"contact live diagnostic: mesh=%d null=%d equal_blank=%d software_damage_updates=%llu\n",
                int(liveMesh),int(live.isNull()),int(live==blank),static_cast<unsigned long long>(m_partialFrameUpdates-priorDamage));
            return false;
        }
        finish();
        const auto committed=capture();
        if(!check(m_order.size()==1&&!committed.isNull()&&committed!=blank,"commit retains graphite"))return false;
        const auto first=m_preparedGroups.constFind(key(m_order.first()));
        if(!check(first!=m_preparedGroups.cend()&&bool(first->contact),"committed analytic representation"))return false;
        // Ordinary content after graphite must remain above it, not behind
        // a global GPU overlay. Verify actual visible pixel color.
        setTool(pen);
        if(!setParameter(pen,"width",20.)||!setParameter(pen,"color",QVariantList{220,30,30})||!setParameter(pen,"pressure_range",QVariantList{1.,1.}))return false;
        stroke(pen,{300,80},{300,220});
        const auto mixed=capture();
        auto at=[&](const QImage &im,int x,int y){return im.pixelColor(qBound(0,qRound(x*double(im.width())/width()),im.width()-1),qBound(0,qRound(y*double(im.height())/height()),im.height()-1));};
        if(mixed.isNull())return false;
        const auto overlap=at(mixed,300,150);
        if(!check(m_order.size()==2&&overlap.red()>overlap.green()+90,"document stacking"))return false;
        // Same-layer highlighter union must remain idempotent.
        setTool(highlighter);
        stroke(highlighter,{260,150},{340,150});const auto highlighted=capture();
        stroke(highlighter,{260,150},{340,150});const auto repeated=capture();
        if(!check(m_order.size()==4&&at(highlighted,300,150)==at(repeated,300,150),"highlighter union"))return false;
        if(!live.save(artifactDir+"/contact-"+mode+"-live.png")||
           !committed.save(artifactDir+"/contact-"+mode+"-committed.png")||
           !repeated.save(artifactDir+"/contact-"+mode+"-mixed.png"))return false;
        undo();undo();undo();
        if(!check(m_order.size()==1&&capture()==committed,"undo restores graphite"))return false;
        redo();if(!check(m_order.size()==2&&capture()==mixed,"redo restores stacking"))return false;
        {
            setTool("phenix.ink.eraser");
            if(!setParameter("phenix.ink.eraser","mode","partial")||!setParameter("phenix.ink.eraser","radius",12.))return false;
            begin(sample({190,100},.9,0));append(sample({190,230},.9,8));preview();m_frame.stop();
            const auto replacement=std::find_if(m_preparedPreview.begin(),m_preparedPreview.end(),[&](const auto &g){return bool(g.contact)&&!g.replacement.isEmpty();});
            const auto partialLive=capture();
            if(!check(replacement!=m_preparedPreview.end()&&!partialLive.isNull(),"partial erase uses negotiated fragment material"))return false;
            finish();const auto partialCommit=capture();
            // Exclude cursor feedback at the end of the eraser gesture.
            const QRect contentBand(0,120,partialCommit.width(),60);
            if(!partialLive.save(artifactDir+"/contact-"+mode+"-partial-live.png")||
               !partialCommit.save(artifactDir+"/contact-"+mode+"-partial.png"))return false;
            if(!check(m_order.size()==3,"partial erase creates two fragments")||
               !check(at(partialCommit,300,150)==overlap,"partial erase preserves stacking")||
               !check(partialLive.copy(contentBand)==partialCommit.copy(contentBand),"partial erase preview and commit match"))return false;
            undo();if(!check(m_order.size()==2&&capture()==mixed,"partial erase undo"))return false;
            if(!setParameter("phenix.ink.eraser","mode","stroke"))return false;
        }
        undo();setTool("phenix.ink.eraser");
        stroke("phenix.ink.eraser",{100,120},{100,180});
        if(!check(m_order.isEmpty()&&capture()==blank,"whole stroke erase"))return false;
        undo();if(!check(m_order.size()==1&&capture()==committed,"eraser undo"))return false;
        if(expectGpu){
            // Distinct small raster runs separated by analytic contacts.
            // Removing the first raster run renumbers every later run,
            // but their content, physical phase and bounds are unchanged.
            stroke(pen,{80,300},{120,300});
            stroke(pencil,{170,300},{210,300});
            stroke(pen,{260,300},{300,300});
            stroke(pencil,{350,300},{390,300});
            stroke(pen,{440,300},{480,300});
            setTool("phenix.ink.eraser");
            const auto before=capture();
            const auto builds=m_hybridFullRasterBuilds.load();
            begin(sample({100,280},.9,0));append(sample({100,320},.9,8));preview();m_frame.stop();
            const auto erased=capture();
            const auto delta=m_hybridFullRasterBuilds.load()-builds;
            if(!check(!before.isNull()&&!erased.isNull()&&at(erased,100,300)==at(blank,100,300)&&
                at(erased,280,300)==at(before,280,300)&&at(erased,460,300)==at(before,460,300),
                "erasing early run preserves downstream composition"))return false;
            if(!check(delta<=1,"unchanged downstream raster runs retain textures during erase"))return false;
            cancel();
            if(!check(capture()==before,"stable raster reuse restores exact pixels after cancel"))return false;
            for(int i=0;i<5;++i)undo();
            if(!check(m_order.size()==1&&capture()==committed,"mixed raster reuse fixture undo"))return false;
        }
        setTool(pencil);
        if(expectGpu){
            const auto base=m_view;
            m_measureContactCull=true;
            // Compare identical scene renders with and without culling:
            // fully offscreen, partly visible, then restored.
            for(const auto offset:{QPointF(8192.,8192.),QPointF(-280.,0.),QPointF(0.,0.)}){
                if(!navigate(base,{0,0},offset,1.))return false;
                m_contactCull=false;m_contactVisibleChunks.store(0);update();
                const auto reference=capture();const auto all=m_contactVisibleChunks.load();
                m_contactCull=true;m_contactVisibleChunks.store(0);update();
                const auto culled=capture();const auto visible=m_contactVisibleChunks.load();
                if(!check(!reference.isNull()&&reference==culled,"contact viewport culling pixel parity"))return false;
                if(offset.x()==8192.&&!check(all>0&&visible==0,"offscreen contact chunks excluded"))return false;
                std::fprintf(stderr,"contact-culling all=%zu visible=%zu\n",all,visible);
            }
            m_measureContactCull=false;
            if(!check(capture()==committed,"contact culling restores visible stroke"))return false;
            // Crossing the three-member tile-run threshold on pen-up must
            // not move graphite. Exercise rotation, non-unit zoom, and
            // fractional translation together, rather than only identity
            // cameras where discarding the off-diagonal terms is invisible.
            const QPointF pivot(width()/2.,height()/2.);
            if(!navigate(base,pivot,pivot+QPointF(.375,.625),1.25,false,.47))return false;
            const auto priorCount=m_order.size();
            stroke(pencil,{70,260},{570,260});
            const auto two=capture();
            begin(sample({70,350},.9,0));append(sample({570,350},.9,8));preview();m_frame.stop();
            const auto rotatedLive=capture();finish();const auto rotatedCommit=capture();
            if(two.isNull()||rotatedLive.size()!=two.size()||rotatedCommit.size()!=two.size())return false;
            if(!rotatedLive.save(artifactDir+"/contact-"+mode+"-rotated-pen-up-live.png")||
               !rotatedCommit.save(artifactDir+"/contact-"+mode+"-rotated-pen-up-committed.png"))return false;
            // Tile/direct paths can differ slightly at antialiased edges.
            // Compare changed-pixel support, not exact optical intensity.
            size_t both=0,either=0;
            const auto changed=[](QRgb a,QRgb b){
                return std::abs(qRed(a)-qRed(b))+std::abs(qGreen(a)-qGreen(b))+std::abs(qBlue(a)-qBlue(b))>96;
            };
            for(int y=0;y<two.height();++y)for(int x=0;x<two.width();++x){
                const auto b=two.pixel(x,y);
                const bool l=changed(b,rotatedLive.pixel(x,y)),r=changed(b,rotatedCommit.pixel(x,y));
                both+=l&&r;either+=l||r;
            }
            std::fprintf(stderr,"rotated graphite pen-up support intersection=%zu union=%zu\\n",both,either);
            if(!check(m_order.size()==priorCount+2&&either>100&&double(both)/double(either)>.85,
                "rotated graphite pen-up preserves pixel placement"))return false;
            undo();undo();
            if(!navigate(base,{0,0},{0,0},1.)||!check(capture()==committed,"rotated graphite fixture restores baseline"))return false;
        }
        QFile file(artifactDir+"/contact-"+mode+"-performance.tsv");
        if(!file.open(QIODevice::WriteOnly|QIODevice::Text))return false;
        QTextStream out(&file);out<<"backend\tsamples\tstage\tn\tp50_ms\tp95_ms\tmax_ms\n";
        auto report=[&](int n,const QString &stage,std::vector<double> times){
            if(times.empty())return;
            std::sort(times.begin(),times.end());
            auto percentile=[&](double p){return times[size_t(std::ceil(p*times.size()))-1];};
            out<<mode<<'\t'<<n<<'\t'<<stage<<'\t'<<times.size()<<'\t'<<percentile(.5)<<'\t'<<percentile(.95)<<'\t'<<times.back()<<'\n';out.flush();
        };
        QElapsedTimer timer;
        // Long eraser gestures on the same committed graphite stroke.
        // Separate CPU preview preparation, synchronous frame readback,
        // and commit; compare the early and late parts of the gesture.
        // A second cut after many gap retraces exercises retained fragments.
        {
            const QString eraser="phenix.ink.eraser";
            setTool(eraser);
            if(!setParameter(eraser,"radius",12.))return false;
            for(const QString &eraseMode:QStringList{"stroke","partial"}){
                if(!setParameter(eraser,"mode",eraseMode))return false;
                for(int count:{256,1024}){
                    std::vector<double> early,late,frames,commits;
                    const auto pos=[&](int i){
                        const int third=count*3/4;
                        if(i<third){
                            const double wave=1.-std::abs(std::fmod(double(i)/8.,2.)-1.);
                            return QPointF(190.,100.+130.*wave);
                        }
                        if(i==third)return QPointF(190.,100.);
                        if(i==third+1)return QPointF(430.,100.);
                        const double wave=1.-std::abs(std::fmod(double(i-third-1)/8.,2.)-1.);
                        return QPointF(430.,100.+130.*wave);
                    };
                    begin(sample(pos(0),.9,0));
                    QImage last;
                    for(int i=1;i<=count;++i){
                        append(sample(pos(i),.9,i*4));
                        if(i%16==0){
                            timer.start();preview();m_frame.stop();
                            (i<=count/2?early:late).push_back(timer.nsecsElapsed()/1e6);
                            timer.restart();last=capture();frames.push_back(timer.nsecsElapsed()/1e6);
                            if(last.isNull())return false;
                        }
                    }
                    timer.restart();finish();commits.push_back(timer.nsecsElapsed()/1e6);
                    const auto erased=capture();
                    const auto tag=QString("eraser_%1_").arg(eraseMode);
                    report(count,tag+"early_prepare",early);report(count,tag+"late_prepare",late);
                    report(count,tag+"frame_readback",frames);report(count,tag+"commit",commits);
                    if(!check(m_order.size()==(eraseMode=="partial"?3:0),"long eraser preserves expected fragments")||
                       !check(!erased.isNull(),"long eraser produces image")||
                       !erased.save(artifactDir+"/contact-"+mode+"-"+eraseMode+"-erase-"+QString::number(count)+".png"))return false;
                    undo();if(!check(m_order.size()==1&&capture()==committed,"long eraser undo restores original pigment"))return false;
                }
            }
            if(!setParameter(eraser,"mode","stroke"))return false;
            setTool(pencil);
        }
        for(int count:{256,1024,4096}){
            std::vector<double> prepare,frame,commit,growing,growingFrames;
            size_t retainedChunkUpdates=0;
            std::shared_ptr<const TexturedContactNode::Chunks> lastCapturedChunks;
            for(int repeat=0;repeat<7;++repeat){
                const auto pos=[&](int i){
                    const double t=double(i)/(count-1),distance=count/256.;
                    return QPointF(320.+240.*std::sin(t*distance*3.0),285.+75.*std::sin(t*distance*5.0));
                };
                begin(sample(pos(0),.3,0));
                for(int i=1;i<count;++i)append(sample(pos(i),.3+.6*double(i)/(count-1),i*4));
                timer.start();preview();m_frame.stop();const double prep=timer.nsecsElapsed()/1e6;
                timer.restart();const auto image=capture();const double read=timer.nsecsElapsed()/1e6;
                if(image.isNull()||!m_preview.contains("groups"))return false;
                timer.restart();finish();const double committedMs=timer.nsecsElapsed()/1e6;
                if(m_order.size()!=2)return false;
                if(repeat){prepare.push_back(prep);frame.push_back(read);commit.push_back(committedMs);}
                undo();capture();
            }
            // The growing trace measures the tail update cost at fixed
            // lengths, including the existing full-prefix work in the candidate.
            begin(sample({40,280},.4,0));
            for(int i=1;i<=count;++i){
                append(sample({40.+(i%500),280.+20.*std::sin(i*.03)},.6,i*4));
                if(i%32==0){
                    const auto previous=std::find_if(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return bool(g.contact);});
                    auto prior=previous==m_preparedPreview.end()?nullptr:previous->contact;
                    timer.start();preview();m_frame.stop();if(i>count/2)growing.push_back(timer.nsecsElapsed()/1e6);
                    if(expectGpu&&prior&&!prior->meshes.empty()&&!m_preparedPreview.empty()){
                        const auto match=std::find_if(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return bool(g.contact);});
                        if(match!=m_preparedPreview.end()){
                            const auto current=match->contact;
                            if(!current->meshes.empty()&&prior->meshes.front()==current->meshes.front())++retainedChunkUpdates;
                            // Check the fast path and the fallback after
                            // skipped GUI updates against the actual prefix.
                            for(const auto &base:{prior,lastCapturedChunks}){
                                size_t expected=0;
                                if(base)while(expected<base->meshes.size()&&expected<current->meshes.size()&&base->meshes[expected]==current->meshes[expected])++expected;
                                if(!check(current->sharedPrefix(base)==expected,"contact retained prefix matches scene version"))return false;
                            }
                            if(i%128==0)lastCapturedChunks=current;
                        }
                    }
                    // Previously this loop prepared packets without drawing
                    // them. Exercise the retained scene while the trace grows.
                    if(i%128==0){
                        timer.restart();const auto image=capture();
                        if(image.isNull())return false;
                        if(i>count/2)growingFrames.push_back(timer.nsecsElapsed()/1e6);
                    }
                }
            }
            if(!expectGpu&&count==4096){
                const auto reuses=m_cpuContactPrefixReuses,sceneReuses=m_cpuContactSceneReuses;
                update();const auto accumulated=capture();
                if(!check(!accumulated.isNull()&&m_cpuContactPrefixReuses>reuses&&m_cpuContactSceneReuses>sceneReuses,
                    "CPU live stroke reuses stable pigment and committed scene"))return false;
                m_contactReferenceReplay=true;update();const auto direct=capture();
                m_contactReferenceReplay=false;update();const auto rebuilt=capture();
                if(!check(direct==accumulated&&rebuilt==accumulated,"CPU live prefix matches full replay"))return false;
                if(!check(m_cpuContactPrefixTiles.bytes()<=8u*1024u*1024u,"CPU prefix cache budget"))return false;
                std::fprintf(stderr,"CPU contact stable chunk draws=%zu prefix hits=%zu scene hits=%zu\n",
                    m_cpuContactStableDraws,m_cpuContactPrefixReuses,m_cpuContactSceneReuses);
                if(!accumulated.save(artifactDir+"/contact-cpu-accum-live.png"))return false;
            }
            if(expectGpu&&count==4096){
                const auto accumulated=capture();
                const auto checkpoint=m_contactAccumulationCheckpoint->load();
                if(!check(checkpoint>0,"live native accumulation publishes stable chunks"))return false;
                m_contactReferenceReplay=true;update();
                const auto direct=capture();
                m_contactReferenceReplay=false;update();
                const auto rebuilt=capture();
                if(!check(!direct.isNull()&&direct.size()==accumulated.size()&&rebuilt==accumulated,"live accumulation rebuild parity"))return false;
                const auto a=accumulated.convertToFormat(QImage::Format_RGB32);
                const auto b=direct.convertToFormat(QImage::Format_RGB32);
                double sum=0.;int maximum=0;
                for(int y=0;y<a.height();++y){
                    const auto *pa=reinterpret_cast<const QRgb*>(a.constScanLine(y));
                    const auto *pb=reinterpret_cast<const QRgb*>(b.constScanLine(y));
                    for(int x=0;x<a.width();++x)for(int d:{std::abs(qRed(pa[x])-qRed(pb[x])),std::abs(qGreen(pa[x])-qGreen(pb[x])),std::abs(qBlue(pa[x])-qBlue(pb[x]))}){
                        sum+=d;maximum=std::max(maximum,d);
                    }
                }
                const double mean=sum/(3.*a.width()*a.height());
                std::fprintf(stderr,"live accumulation chunks=%zu mean_rgb_error=%f max_rgb_error=%d\n",checkpoint,mean,maximum);
                if(!accumulated.save(artifactDir+"/contact-accum-live.png")||
                   !direct.save(artifactDir+"/contact-accum-reference.png"))return false;
                // Both paths now render all pigment in the same native
                // half-float format before the final window composite.
                // Require exact parity, not a relaxed RGB error limit.
                if(!check(direct==accumulated,"incremental accumulation matches full precision replay"))return false;
                finish();
                const auto finalStroke=capture();
                if(!finalStroke.save(artifactDir+"/contact-accum-committed.png")||
                   !check(finalStroke==accumulated,"long stroke preview matches commit"))return false;
                undo();
                if(!check(capture()==committed,"long stroke undo restores scene"))return false;
                redo();
                if(!check(capture()==finalStroke,"long stroke redo restores pigment"))return false;
                // Force the native accumulation path to rebuild at deep
                // zoom. Compare identical half-float targets, not direct
                // window blending, to isolate geometric culling.
                const auto overview=m_view;
                m_contactCull=false;
                if(!navigate(overview,{40,280},{320,240},8.,false))return false;
                timer.restart();const auto exhaustive=capture();const double exhaustiveMs=timer.nsecsElapsed()/1e6;
                const auto beforeCull=m_contactAccumulationCulled->load();
                const auto beforeAllocations=m_contactTargetAllocations->load();
                m_contactCull=true;update();
                timer.restart();const auto culled=capture();const double culledMs=timer.nsecsElapsed()/1e6;
                const auto skipped=m_contactAccumulationCulled->load()-beforeCull;
                if(!check(!exhaustive.isNull()&&culled==exhaustive,"native accumulation culling pixel parity")||
                   !check(skipped>0,"native accumulation omits offscreen chunks")||
                   !check(m_contactTargetAllocations->load()==beforeAllocations,"native accumulation reuses compatible target after invalidation"))return false;
                std::fprintf(stderr,"native accumulation culling skipped=%zu exhaustive_ms=%.4f culled_ms=%.4f\n",skipped,exhaustiveMs,culledMs);
                if(!navigate(overview,{0,0},{0,0},1.,false)||
                   !check(capture()==finalStroke,"native accumulation zoom restores pigment"))return false;
                undo();
            }
            cancel();
            if(expectGpu&&!check(capture()==committed&&m_contactAccumulationCheckpoint->load()==0,"live accumulation cancel restores scene"))return false;
            if(expectGpu&&count>=1024&&!check(retainedChunkUpdates>0,"growing preview retains GPU chunks"))return false;
            report(count,"preview_prepare",prepare);report(count,"frame_readback",frame);report(count,"commit",commit);report(count,"growing_preview_prepare",growing);report(count,"growing_frame_readback",growingFrames);
        }
        // Isolate graphite zoom from mixed raster-tile navigation. Use the
        // already committed long horizontal graphite stroke, keeping the
        // view anchored on its center. Vary scale for every measured frame.
        if(expectGpu){
            const auto graphiteBase=m_view;
            for(int scale:{1,2,4,8}){
                std::vector<double> nav,frames,total;
                QImage last;
                for(int i=0;i<13;++i){
                    timer.restart();
                    if(!navigate(graphiteBase,{320,150},{320,150},scale*(1.+.004*i),true))return false;
                    const double navigation=timer.nsecsElapsed()/1e6;
                    timer.restart();last=capture();
                    const double frameMs=timer.nsecsElapsed()/1e6;
                    if(last.isNull())return false;
                    if(i){nav.push_back(navigation);frames.push_back(frameMs);total.push_back(navigation+frameMs);}
                }
                const auto tag=QString::number(scale)+"x";
                report(scale,"graphite_zoom_"+tag+"_navigation",nav);
                report(scale,"graphite_zoom_"+tag+"_frame_readback",frames);
                report(scale,"graphite_zoom_"+tag+"_combined",total);
                if(!last.save(artifactDir+"/graphite-zoom-"+tag+".png"))return false;
            }
            m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;
            if(!navigate(graphiteBase,{320,150},{320,150},1.,false))return false;
            update();
            if(!check(capture()==committed,"graphite zoom restores original pixels"))return false;
            // Dense and overlapping graphite, including long curved
            // strokes. Keep the content under the zoom anchor so this
            // measures fragment overdraw rather than merely offscreen culling.
            for(int j=0;j<32;++j){
                const double y=150.+(j%8-3.5)*4.;
                const double pressure=.25+.7*double(j%5)/4.;
                begin(sample({60.,y},pressure,0));
                for(int i=1;i<=128;++i){
                    const double t=double(i)/128.;
                    append(sample({60.+520.*t,y+8.*std::sin(t*12.+j*.7)},pressure,i*4));
                }
                preview();m_frame.stop();finish();
            }
            const auto denseReference=capture();
            if(!check(m_order.size()==33&&!denseReference.isNull()&&denseReference!=committed,"dense graphite zoom fixture"))return false;
            size_t boundGroups=0,boundChunks=0;
            for(const auto &id:m_order){
                const auto g=m_preparedGroups.constFind(key(id));
                if(g==m_preparedGroups.cend()||!g->contact||!g->hasBounds)continue;
                auto reference=g->bounds;
                for(const auto &b:g->contact->meshBounds)if(b)reference=reference.united(*b);
                if(!check(g->committedContactBounds==reference,"retained contact bounds match exhaustive mesh bounds"))return false;
                ++boundGroups;boundChunks+=g->contact->meshBounds.size();
            }
            if(!check(boundGroups==33&&boundChunks>=boundGroups,"dense retained bounds cover committed contacts"))return false;
            std::fprintf(stderr,"dense retained bounds groups=%zu chunks=%zu\n",boundGroups,boundChunks);
            if(!denseReference.save(artifactDir+"/graphite-dense-overview.png"))return false;
            // A committed suffix must update only its affected tiles. The
            // cold dense fixture has already populated the shared cache.
            const auto appendBefore=m_contactRunCounters->appended.load();
            const auto replayBefore=m_contactRunCounters->replayed.load();
            const auto membersBefore=m_contactRunCounters->members.load();
            stroke(pencil,{300,146},{340,152});
            const auto appended=capture();
            const auto appendDelta=m_contactRunCounters->appended.load()-appendBefore;
            const auto memberDelta=m_contactRunCounters->members.load()-membersBefore;
            if(!check(!appended.isNull()&&m_order.size()==34&&appendDelta>0&&
                m_contactRunCounters->replayed.load()==replayBefore&&memberDelta==appendDelta,
                "dense scene appends only new tile members"))return false;
            std::fprintf(stderr,"dense contact append tiles=%zu members=%zu\\n",appendDelta,memberDelta);
            undo();
            if(!check(capture()==denseReference,"dense tile replay after undo restores scene"))return false;
            for(int scale:{1,2,4,8}){
                std::vector<double> nav,frames,total;
                QImage last;
                const auto allocations=m_contactTargetAllocations->load();
                const auto reused=m_contactRunCounters->reused.load(),replayed=m_contactRunCounters->replayed.load();
                const auto fallbacks=m_contactRunCounters->fallbacks.load();
                for(int i=0;i<13;++i){
                    timer.restart();
                    if(!navigate(graphiteBase,{320,150},{320,150},scale*(1.+.004*i),true))return false;
                    const double navigation=timer.nsecsElapsed()/1e6;
                    timer.restart();last=capture();
                    const double frameMs=timer.nsecsElapsed()/1e6;
                    if(last.isNull())return false;
                    if(i){nav.push_back(navigation);frames.push_back(frameMs);total.push_back(navigation+frameMs);}
                }
                std::fprintf(stderr,"dense graphite target allocations scale=%d count=%zu\n",scale,m_contactTargetAllocations->load()-allocations);
                std::fprintf(stderr,"dense spatial composition scale=%d reused=%zu replayed=%zu fallbacks=%zu\n",scale,
                    m_contactRunCounters->reused.load()-reused,m_contactRunCounters->replayed.load()-replayed,
                    m_contactRunCounters->fallbacks.load()-fallbacks);
                if(!check(m_contactRunCounters->reused.load()>reused&&m_contactRunCounters->fallbacks.load()==fallbacks,
                    "dense interactive zoom reuses composed document tiles"))return false;
                const auto tag=QString::number(scale)+"x";
                report(33,"graphite_dense_zoom_"+tag+"_navigation",nav);
                report(33,"graphite_dense_zoom_"+tag+"_frame_readback",frames);
                report(33,"graphite_dense_zoom_"+tag+"_combined",total);
                if(!last.save(artifactDir+"/graphite-dense-zoom-"+tag+".png"))return false;
            }
            m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;
            if(!navigate(graphiteBase,{320,150},{320,150},1.,false))return false;
            update();
            if(!check(capture()==denseReference,"dense graphite zoom restores original pixels"))return false;
            // Fractional pan offsets must not produce a new composition
            // domain on every frame. Keep the zoom fixed and restore exact
            // settled pixels when returning to the baseline.
            {
                const auto reused=m_contactRunCounters->reused.load();
                const auto fallbacks=m_contactRunCounters->fallbacks.load();
                std::vector<double> elapsed;
                QImage last;
                for(int i=1;i<=12;++i){
                    timer.restart();
                    if(!navigate(graphiteBase,{320,150},{320.+.125*i,150.+.25*i},1.,true))return false;
                    last=capture();
                    elapsed.push_back(timer.nsecsElapsed()/1e6);
                    if(last.isNull())return false;
                }
                if(!check(m_contactRunCounters->reused.load()>reused&&m_contactRunCounters->fallbacks.load()==fallbacks,
                    "dense fractional pan reuses composed tiles"))return false;
                report(33,"graphite_dense_fractional_pan_combined",elapsed);
                if(!last.save(artifactDir+"/graphite-dense-fractional-pan.png"))return false;
                m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;
                if(!navigate(graphiteBase,{320,150},{320,150},1.,false))return false;
                update();
                if(!check(capture()==denseReference,"dense graphite pan restores original pixels"))return false;
            }
            for(int j=0;j<32;++j)undo();
            if(!check(m_order.size()==1&&capture()==committed,"dense fixture undo restores original scene"))return false;
        }
        {
            // New, empty layer underneath existing content. Verify the
            // preview is obscured by upper-layer ink, just like the commit.
            const QString layers="phenix.layers.manage";
            if(!action(layers,QVariantMap{{"op","add"},{"name","Upper ink"}}))return false;
            stroke(pen,{300,260},{300,400});
            const auto upper=capture();
            if(upper.isNull())return false;
            const auto red=at(upper,300,330);
            if(!check(red.red()>red.green()+90,"upper layer fixture"))return false;
            if(!action(layers,QVariantMap{{"op","add"},{"name","Empty lower layer"}}))return false;
            if(m_layerOrder.size()!=3)return false;
            const auto lowerId=m_layerOrder.last().toVariant(),bottomId=m_layerOrder.first().toVariant();
            if(!check(action(layers,QVariantMap{{"op","reorder"},{"id",lowerId},{"target",bottomId}}),"reorder empty layer"))return false;
            setTool(pencil);
            begin(sample({60,330},.9,0));append(sample({580,330},.9,8));preview();m_frame.stop();
            const auto lowerLive=capture();
            if(!check(!lowerLive.isNull()&&lowerLive!=upper&&at(lowerLive,300,330)==red,"lower empty layer preview ordering"))return false;
            finish();const auto lowerCommit=capture();
            if(!check(!lowerCommit.isNull()&&lowerLive==lowerCommit,"lower layer preview matches commit"))return false;
            if(!lowerCommit.save(artifactDir+"/contact-"+mode+"-layers.png"))return false;
        }
        {
            // Exercise a real document edit while a rotated view is warm,
            // then compare against direct paint with raster reuse disabled.
            setTool(pen);
            const auto base=m_view;
            const QPointF pivot(width()/2.,height()/2.);
            if(!navigate(base,pivot,pivot,1.,false,.35))return false;
            const auto rotated=m_view;
            const auto before=capture();
            const auto count=m_order.size();
            if(before.isNull())return false;
            auto direct=[&]{
                const bool tiles=m_hybridTiles,views=m_reuseViews,world=m_reuseTiles,pan=m_reusePan;
                m_hybridTiles=false;m_reuseViews=false;m_reuseTiles=false;m_reusePan=false;
                m_cache={};m_cachedCount=0;update();
                const auto image=capture();
                m_hybridTiles=tiles;m_reuseViews=views;m_reuseTiles=world;m_reusePan=pan;
                update();return image;
            };
            // Draw in display coordinates; rotated projection and damage
            // calculation must agree about the changed document region.
            stroke(pen,pivot+QPointF(-72.,-34.),pivot+QPointF(64.,23.));
            const auto edited=capture();
            if(!check(m_order.size()==count+1&&m_view==rotated&&!edited.isNull()&&edited!=before,
                "rotated edit changes pixels without changing camera"))return false;
            if(!edited.save(artifactDir+"/contact-"+mode+"-rotated-edit.png"))return false;
            if(!check(edited==direct(),"rotated edit matches full raster repaint"))return false;
            if(!navigate(rotated,{0,0},{8192,8192},1.)||capture().isNull())return false;
            if(!navigate(rotated,{0,0},{0,0},1.)||!check(capture()==edited,"rotated edit survives cached revisit"))return false;
            undo();
            if(!check(m_order.size()==count&&m_view==rotated&&capture()==before,"rotated undo restores prior pixels"))return false;
            if(!check(direct()==before,"rotated undo matches full raster repaint"))return false;
            redo();
            if(!check(m_order.size()==count+1&&capture()==edited,"rotated redo restores edited pixels"))return false;
            undo();
            if(!check(capture()==before,"rotated edit fixture restores baseline"))return false;
            if(!navigate(base,{0,0},{0,0},1.))return false;
        }
        if(expectGpu){
            // Dense ordinary content in the mixed renderer. Measure cold
            // whole-run raster vs warm world tiles on nonidentical views.
            for(int i=0;i<48;++i)stroke(pen,{30.+i%8*72.,30.+i/8*56.},{85.+i%8*72.,75.+i/8*56.});
            const auto base=m_view;
            auto pan=[&](int i){return navigate(base,{0,0},{double(i%4)*32.,double(i%3)*16.},1.);};
            std::vector<QImage> reference;
            std::vector<double> cold,warm;
            m_hybridTiles=false;
            for(int i=0;i<12;++i){
                if(!pan(i))return false;
                timer.restart();reference.push_back(capture());cold.push_back(timer.nsecsElapsed()/1e6);
            }
            m_hybridTiles=true;
            const auto hits=m_hybridTileHits.load();
            const auto rasters=m_hybridTileRasters.load();
            for(int i=0;i<12;++i){
                if(!pan(i))return false;
                timer.restart();const auto image=capture();warm.push_back(timer.nsecsElapsed()/1e6);
                // The same physical pixel lattice at integer translation
                // must match the untiled reference exactly.
                if(!check(image==reference[size_t(i)],"hybrid tile pan matches reference"))return false;
            }
            if(!check(m_hybridTileHits.load()>hits&&m_hybridTileRasters.load()>rasters,"hybrid tile pan retains raster work"))return false;
            report(48,"hybrid_pan_uncached",cold);report(48,"hybrid_pan_tiles",warm);
            // Compare settled rotated tile paint against whole-run paint
            // on the same backend and physical pixel lattice. Revisit
            // angles and translate without changing their linear transform.
            {
                const QPointF pivot(width()/2.,height()/2.);
                const double angles[]={.35,1.5707963267948966,-.6,.35,.35};
                const QPointF offsets[]={{0,0},{0,0},{0,0},{0,0},{32,16}};
                std::vector<QImage> rotatedReference;
                std::vector<double> directTimes,tiledTimes;
                m_hybridTiles=false;
                for(int i=0;i<5;++i){
                    if(!navigate(base,pivot,pivot+offsets[i],1.,false,angles[i]))return false;
                    timer.restart();const auto image=capture();directTimes.push_back(timer.nsecsElapsed()/1e6);
                    if(image.isNull())return false;
                    rotatedReference.push_back(image);
                }
                m_hybridTiles=true;
                const auto rotationHits=m_hybridTileHits.load();
                const auto rotationRasters=m_hybridTileRasters.load();
                for(int i=0;i<5;++i){
                    if(!navigate(base,pivot,pivot+offsets[i],1.,false,angles[i]))return false;
                    timer.restart();const auto image=capture();tiledTimes.push_back(timer.nsecsElapsed()/1e6);
                    if(!image.save(artifactDir+"/contact-"+mode+"-rotated-"+QString::number(i)+".png"))return false;
                    if(!check(image==rotatedReference[size_t(i)],"rotated hybrid tiles match direct paint")){
                        rotatedReference[size_t(i)].save(artifactDir+"/contact-"+mode+"-rotated-reference-"+QString::number(i)+".png");
                        return false;
                    }
                }
                if(!check(m_hybridTileHits.load()>rotationHits&&m_hybridTileRasters.load()>rotationRasters,
                    "rotated hybrid tiles build distinct lattices and reuse revisits"))return false;
                report(48,"hybrid_rotation_direct",directTimes);report(48,"hybrid_rotation_tiles",tiledTimes);
                if(!pan(0)||!check(capture()==reference[0],"rotation reset restores original mixed pixels"))return false;
            }
            // Several nearby zoom factors share a raster resolution
            // during interaction; settling returns exact pixels.
            std::vector<double> exactZoom,interactiveZoom;
            const auto zoom=[&](int i,bool interactive){
                return navigate(base,{320,240},{320,240},1.01+0.004*i,interactive);
            };
            for(int i=0;i<12;++i){
                if(!zoom(i,false))return false;
                timer.restart();const auto image=capture();exactZoom.push_back(timer.nsecsElapsed()/1e6);
                if(image.isNull())return false;
            }
            const auto exactFinal=capture();
            if(!navigate(base,{320,240},{320,240},1.))return false;
            if(capture().isNull())return false;
            const auto zoomHits=m_hybridTileHits.load();
            for(int i=0;i<12;++i){
                if(!zoom(i,true))return false;
                timer.restart();const auto image=capture();interactiveZoom.push_back(timer.nsecsElapsed()/1e6);
                if(image.isNull())return false;
            }
            if(!check(m_hybridTileHits.load()>zoomHits,"interactive zoom reuses resolution tiles"))return false;
            m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;update();
            if(!check(capture()==exactFinal,"interactive zoom settles to exact pixels"))return false;
            report(48,"hybrid_zoom_exact",exactZoom);report(48,"hybrid_zoom_interactive",interactiveZoom);
            // A genuinely cold zoom bucket must populate reusable tiles
            // rather than repeatedly falling back to exact whole-run paint.
            // Use an integral device origin for comparison against the
            // untiled path (fractional translations resample world tiles).
            const auto coldBase=QJsonObject{{"scale",1.},{"offset",QJsonObject{{"x",0.},{"y",0.}}}};
            if(!navigate(coldBase,{0,0},{0,0},2.301,false))return false;
            const auto exactColdReference=capture();
            const auto coldZoomFallbacks=m_hybridBudgetFallbacks.load();
            const auto coldZoomRasters=m_hybridTileRasters.load();
            if(!navigate(coldBase,{0,0},{0,0},2.3,true)||capture().isNull())return false;
            const auto coldZoomHits=m_hybridTileHits.load();
            if(!navigate(coldBase,{0,0},{0,0},2.301,true)||capture().isNull())return false;
            if(!check(m_hybridBudgetFallbacks.load()==coldZoomFallbacks&&
                m_hybridTileRasters.load()>coldZoomRasters&&m_hybridTileHits.load()>coldZoomHits,
                "cold zoom populates and reuses raster bucket without budget fallback"))return false;
            m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;update();
            const auto coldZoomSettled=capture();
            m_hybridTiles=false;update();
            if(!check(!coldZoomSettled.isNull()&&coldZoomSettled==exactColdReference&&capture()==coldZoomSettled,"cold zoom settles to exact reference at integral origin"))return false;
            // A fractional-origin settled tile must match ordinary
            // rasterization rather than filtering an already sampled tile.
            const auto fractional=QPointF(0.375,-0.625);
            if(!navigate(coldBase,{0,0},fractional,2.301,false))return false;
            const auto fractionalReference=capture();
            m_hybridTiles=true;update();
            const auto fractionalTiled=capture();
            if(!check(!fractionalReference.isNull()&&fractionalTiled==fractionalReference,"fractional settled tiles match exact raster reference"))return false;
            if(!navigate(coldBase,{0,0},fractional+QPointF(32.,16.),2.301,false)||capture().isNull())return false;
            const auto fractionalHits=m_hybridTileHits.load();
            if(!navigate(coldBase,{0,0},fractional,2.301,false)||
                !check(capture()==fractionalReference&&m_hybridTileHits.load()>fractionalHits,"fractional phase retains integer-pan tile reuse"))return false;
            // A distant pan detaches all original raster nodes. Returning
            // must reuse the texture resource rather than raster or upload.
            if(!pan(0))return false;
            const auto revisitReference=capture();
            if(revisitReference.isNull())return false;
            std::vector<double> revisit;
            for(int i=0;i<12;++i){
                if(!navigate(base,{0,0},{8192.,8192.},1.))return false;
                if(capture().isNull())return false;
                const auto uploads=m_hybridTextureUploads.load();
                const auto reuses=m_hybridTextureReuses.load();
                if(!pan(0))return false;
                timer.restart();const auto returned=capture();revisit.push_back(timer.nsecsElapsed()/1e6);
                if(!check(returned==revisitReference,"offscreen texture revisit matches reference"))return false;
                if(!check(m_hybridTextureUploads.load()==uploads&&m_hybridTextureReuses.load()>reuses,"offscreen texture revisit avoids upload"))return false;
            }
            report(48,"hybrid_texture_revisit",revisit);
            // A new physical scale gives a genuinely cold lattice.
            // Use the exact non-tiled frame as reference, then exercise
            // automatic budget admission with an integral pan.
            const auto coldPanBase=m_view;
            m_hybridTiles=false;
            if(!navigate(coldPanBase,{0,0},{0,0},1.5))return false;
            const auto scaled=m_view;
            if(!navigate(scaled,{0,0},{32,16},1.))return false;
            const auto budgetReference=capture();
            if(budgetReference.isNull())return false;
            m_hybridTiles=true;
            const auto fallbacks=m_hybridBudgetFallbacks.load();
            std::vector<double> budgetFrames;
            for(int i=0;i<12;++i){
                if(!navigate(scaled,{0,0},{32,16},1.,true))return false;
                timer.restart();const auto image=capture();budgetFrames.push_back(timer.nsecsElapsed()/1e6);
                if(!check(image==budgetReference,"budgeted navigation preserves complete paint"))return false;
            }
            if(!check(m_hybridBudgetFallbacks.load()>fallbacks,"cold raster admission uses complete fallback"))return false;
            m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;update();
            if(!check(capture()==budgetReference,"budgeted raster settles exactly"))return false;
            report(48,"hybrid_budgeted_pan",budgetFrames);
            // Exercise directional prefetch at a fresh resolution.
            // A completed idle pass must never alter the visible pixels.
            if(!navigate(coldPanBase,{0,0},{-320,0},1.75))return false;
            if(!navigate(m_view,{0,0},{64,0},1.,true))return false;
            m_zoomSettle.stop();m_zoomPreview=false;m_rasterInteractive=false;
            const auto beforePrefetch=capture();
            const auto prepared=m_hybridPrefetchPrepared.load();
            const auto prefetchedHits=m_hybridPrefetchHits.load();
            m_prefetchRequested=true;update();
            if(!check(capture()==beforePrefetch,"idle prefetch preserves visible pixels"))return false;
            const auto newPrepared=m_hybridPrefetchPrepared.load()-prepared;
            if(!navigate(m_view,{0,0},{256,0},1.))return false;
            timer.restart();const auto predictedPan=capture();const auto predictedMs=timer.nsecsElapsed()/1e6;
            m_hybridTiles=false;update();
            if(!check(capture()==predictedPan,"prefetched pan matches direct paint"))return false;
            m_hybridTiles=true;update();
            // The deterministic core test checks direction and membership.
            // The host soft deadline can legitimately decline every task.
            std::fprintf(stderr,"prefetch prepared=%llu promoted=%llu pan_ms=%.4f\n",
                static_cast<unsigned long long>(newPrepared),
                static_cast<unsigned long long>(m_hybridPrefetchHits.load()-prefetchedHits),predictedMs);
        }
        return true;
    }
    // Observational benchmark: identical visible fixtures at different
    // document sizes, plus dense, long-stroke and seeded mixed documents.
    // No timing threshold determines correctness.
    bool largeCanvasBench(const QString &directory,const QString &artifactDir,bool expectGpu){
        if(m_hybrid!=expectGpu||!window())return false;
        QDir().mkpath(artifactDir);
        QFile raw(artifactDir+"/large-canvas-"+QString(expectGpu?"gpu":"cpu")+"-raw.tsv");
        QFile summary(artifactDir+"/large-canvas-"+QString(expectGpu?"gpu":"cpu")+"-summary.tsv");
        if(!raw.open(QIODevice::WriteOnly|QIODevice::Text)||!summary.open(QIODevice::WriteOnly|QIODevice::Text))return false;
        m_measureFrameStages=true;
        QFile stageFile(artifactDir+"/large-canvas-"+QString(expectGpu?"gpu":"cpu")+"-scene-stages.tsv");
        if(!stageFile.open(QIODevice::WriteOnly|QIODevice::Text))return false;
        QTextStream stageRows(&stageFile);
        stageRows<<"backend\tfixture\tstage\titeration\tvisited_groups\traster_entries\tordered_traversal_inclusive_ms\traster_flush_inclusive_ms\tcontact_flush_inclusive_ms\tcoverage_flush_inclusive_ms\traster_plan_ms\n";
        QFile workFile(artifactDir+"/large-canvas-"+QString(expectGpu?"gpu":"cpu")+"-frame-work.tsv");
        if(!workFile.open(QIODevice::WriteOnly|QIODevice::Text))return false;
        QTextStream rows(&raw),stats(&summary),workRows(&workFile);
        const QString fields="backend\tfixture\tseed\tvisible_objects\tremote_objects\tsamples_per_stroke\trandomized\tmixed_remote\tstage";
        rows<<fields<<"\titeration\tms\n";
        stats<<fields<<"\titerations\tp50_ms\tp95_ms\tmax_ms\n";
        workRows<<fields<<"\titeration\tms\traster_hits\traster_builds\ttexture_uploads\tbudget_fallbacks\tfull_raster_builds\tfull_raster_paint_ms\tcontact_reuses\tcontact_appends\tcontact_replays\tcontact_members\tcontact_fallbacks\tcontact_target_allocations\tcoverage_compiles\tcoverage_reuses\n";
        struct Case{const char *name;size_t local,remote,detail;uint64_t seed;bool random,mixed;};
        bool seedOk=false;
        const auto rotatingSeed=qEnvironmentVariable("CANVAS_BENCH_SEED").toULongLong(&seedOk);
        const std::vector<Case> cases={
            {"scale-128",128,0,8,42,false,false},
            {"scale-1128",128,1000,8,42,false,false},
            {"scale-10128",128,10000,8,42,false,false},
            {"scale-100128",128,100000,8,42,false,false},
            {"sparse",16,1000,8,42,false,false},
            {"dense",512,1000,8,42,false,false},
            {"detailed",128,1000,64,42,false,false},
            {"long-strokes",32,1000,256,42,false,false},
            {"random-mixed-fixed",128,1000,24,20261130,true,true},
            {"random-mixed-rotating",128,1000,24,seedOk?rotatingSeed:uint64_t(987654321),true,true}
        };
        const QString mode=expectGpu?"gpu":"cpu";
        const auto suite=qEnvironmentVariable("CANVAS_BENCH_GROUP","all");
        if(suite!="all"&&suite!="scale"&&suite!="workload"&&suite!="mixed")return false;
        size_t completed=0;
        QElapsedTimer clock;
        auto capture=[&]{
            QCoreApplication::processEvents();
            return window()->grabWindow();
        };
        auto rss=[]()->QString{
            QFile status("/proc/self/status");
            if(!status.open(QIODevice::ReadOnly))return "unavailable";
            for(auto line:status.readAll().split('\n'))if(line.startsWith("VmRSS:"))return QString::fromUtf8(line.mid(6).trimmed());
            return "unavailable";
        };
        QImage baseline,rotatedBaseline;
        for(const auto &c:cases){
            const QString name=QString::fromLatin1(c.name);
            const QString group=name.startsWith("scale-")?"scale":name.startsWith("random-")?"mixed":"workload";
            if(suite!="all"&&suite!=group)continue;
            const auto prefix=QString("%1\t%2\t%3\t%4\t%5\t%6\t%7\t%8\t").arg(mode).arg(name)
                .arg(qulonglong(c.seed)).arg(qulonglong(c.local)).arg(qulonglong(c.remote)).arg(qulonglong(c.detail)).arg(int(c.random)).arg(int(c.mixed));
            QMap<QString,std::vector<double>> timings;
            auto record=[&](const QString &stage,double elapsed,int i){
                rows<<prefix<<stage<<'\t'<<i<<'\t'<<elapsed<<'\n';
                timings[stage].push_back(elapsed);
                rows.flush(); // retain completed samples even on interruption
            };
            // Sample monotonic render-thread counters around each readback,
            // not around navigation packet preparation. Preserve the timing
            // schema consumed by existing CI and write attribution separately.
            auto snapshotWork=[&]{
                return std::array<quint64,14>{
                    m_hybridTileHits.load(),m_hybridTileRasters.load(),
                    m_hybridTextureUploads.load(),m_hybridBudgetFallbacks.load(),
                    m_hybridFullRasterBuilds.load(),m_hybridFullRasterPaintNs.load(),
                    quint64(m_contactRunCounters->reused.load()),quint64(m_contactRunCounters->appended.load()),
                    quint64(m_contactRunCounters->replayed.load()),quint64(m_contactRunCounters->members.load()),
                    quint64(m_contactRunCounters->fallbacks.load()),quint64(m_contactTargetAllocations->load()),
                    m_hybridCoverageCompiles.load(),m_hybridCoverageReuses.load()};
            };
            auto timed=[&](const QString &stage,int i,auto work){
                const bool frame=stage.endsWith("_frame_readback")||stage=="prefetch_idle";
                const auto before=frame?snapshotWork():std::array<quint64,14>{};
                auto stageSnapshot=[&]{return std::array<quint64,7>{m_sceneVisited.load(),m_sceneRasterEntries.load(),
                    m_sceneTraversalNs.load(),m_sceneRasterFlushNs.load(),m_sceneContactFlushNs.load(),m_sceneCoverageFlushNs.load(),m_scenePlanNs.load()};};
                const auto stagesBefore=frame?stageSnapshot():std::array<quint64,7>{};
                clock.restart();const bool ok=work();const double elapsed=clock.nsecsElapsed()/1e6;
                const auto after=frame?snapshotWork():std::array<quint64,14>{};
                if(frame){
                    const auto stagesAfter=stageSnapshot();
                    stageRows<<mode<<'\t'<<name<<'\t'<<stage<<'\t'<<i;
                    for(size_t n=0;n<stagesBefore.size();++n){
                        stageRows<<'\t';
                        if(n<2)stageRows<<qulonglong(stagesAfter[n]-stagesBefore[n]);
                        else stageRows<<double(stagesAfter[n]-stagesBefore[n])/1e6;
                    }
                    stageRows<<'\n';stageRows.flush();
                }
                record(stage,elapsed,i);
                if(frame){
                    workRows<<prefix<<stage<<'\t'<<i<<'\t'<<elapsed;
                    for(size_t n=0;n<before.size();++n){
                        workRows<<'\t';
                        if(n==5)workRows<<double(after[n]-before[n])/1e6;
                        else workRows<<qulonglong(after[n]-before[n]);
                    }
                    workRows<<'\n';workRows.flush();
                }
                return ok;
            };
            const auto path=QDir(directory).filePath(name+".canvas");
            clock.start();
            if(!canvas_benchmark_fixture(path.toUtf8().constData(),c.local,c.remote,c.detail,c.seed,c.random,c.mixed))return false;
            record("fixture_generation",clock.nsecsElapsed()/1e6,0);
            if(!timed("open_and_prepare",0,[&]{return open(QUrl::fromLocalFile(path));}))return false;
            m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
            const auto home=QJsonObject{{"scale",1.},{"offset",QJsonObject{{"x",0.},{"y",0.}}}};
            if(!canvas_view(json(home).constData()))return false;
            reload();
            QImage initial;
            const auto firstVisited=m_sceneVisited.load();
            if(!timed("first_frame_readback",0,[&]{initial=capture();return !initial.isNull();}))return false;
            const auto initialVisited=m_sceneVisited.load()-firstVisited;
            if(m_order.size()!=qsizetype(c.local+c.remote))return false;
            // Scale fixtures place every remote ordinary path beyond
            // (4096,4096); the local prefix is identical. At most the
            // first remote slot can be an unconditional contact barrier.
            // Count work, not elapsed time: a cold viewport may run more
            // than one paint during readback, but must not scan 100k.
            const auto checkLocalWork=[&](quint64 visited,const char *stage){
                if(!name.startsWith("scale-")||c.remote==0)return true;
                const auto bound=quint64(4*(c.local+1));
                const bool ok=visited<=bound;
                std::fprintf(stderr,"viewport-bounded work %s %s %s visited=%llu bound=%llu %s\n",
                    qPrintable(mode),qPrintable(name),stage,
                    static_cast<unsigned long long>(visited),static_cast<unsigned long long>(bound),ok?"PASS":"FAIL");
                return ok;
            };
            if(!checkLocalWork(initialVisited,"cold-local-frame"))return false;
            if(name=="scale-128")baseline=initial;
            // Correctness is mandatory; timing thresholds remain observational.
            if(name.startsWith("scale-")){
                const bool same=initial==baseline;
                std::fprintf(stderr,"large canvas %s visible-prefix parity: %s\n",qPrintable(name),same?"match":"DIFF");
                if(!same)return false;
            }
            std::fprintf(stderr,"large canvas %s backend=%s seed=%llu objects=%lld RSS=%s\n",qPrintable(name),qPrintable(mode),
                static_cast<unsigned long long>(c.seed),static_cast<long long>(m_order.size()),qPrintable(rss()));
            if(!initial.save(artifactDir+"/large-"+mode+"-"+name+".png"))return false;
            auto viewFrame=[&](const QString &stage,int i,QPointF delta,double scale,bool interactive){
                if(!timed(stage+"_navigation",i,[&]{return navigate(home,{0,0},delta,scale,interactive);}))return false;
                // Keep speculative work separate from measured navigation.
                m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
                return timed(stage+"_frame_readback",i,[&]{return !capture().isNull();});
            };
            // Independent traces, not a random walk which might drift
            // entirely away from the local fixture.
            for(int i=0;i<16;++i){
                if(!viewFrame("small_pan",i,{double((i%5)*17-34),double((i%3)*13-13)},1.,true))return false;
            }
            for(int i=0;i<8;++i){
                const auto delta=i%2?QPointF(0.,0.):QPointF(-4096.-(i/2)*384.,-4096.);
                if(!viewFrame("far_pan_revisit",i,delta,1.,false))return false;
            }
            for(int i=0;i<12;++i){
                if(!viewFrame("zoom",i,{0.,0.},0.8+0.06*i,true))return false;
            }
            if(!viewFrame("zoom_settle",0,{0.,0.},1.,false))return false;
            // Rotation trace measures navigation and rendered frames on
            // both backends. Preserve the same local/remote fixture and
            // include repeated angles and combined zoom/rotation.
            const QPointF pivot(width()/2.,height()/2.);
            const double angles[]={0.,.12,.35,.7,1.5707963267948966,-.35,.35,.12};
            for(int i=0;i<8;++i){
                const double scale=i%2?1.15:1.;
                if(!timed("rotate_zoom_navigation",i,[&]{return navigate(home,pivot,pivot,scale,true,angles[i]);}))return false;
                m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
                if(!timed("rotate_zoom_frame_readback",i,[&]{return !capture().isNull();}))return false;
            }
            if(!timed("rotation_settle_navigation",0,[&]{return navigate(home,pivot,pivot,1.,false,.35);}))return false;
            QImage rotated;
            const auto rotatedVisited=m_sceneVisited.load();
            if(!timed("rotation_settle_frame_readback",0,[&]{rotated=capture();return !rotated.isNull();}))return false;
            if(!checkLocalWork(m_sceneVisited.load()-rotatedVisited,"settled-rotated-frame"))return false;
            if(name.startsWith("scale-")){
                // Inspect the actual shared index as well as traversal
                // counters, independently of exact-view cache hits.
                const auto device=viewTransform(m_view)*QTransform::fromScale(window()->devicePixelRatio(),window()->devicePixelRatio());
                const double pad=2.*CANVAS_RASTER_TILE_SIDE+2.*CANVAS_RASTER_TILE_GUTTER+8.;
                const QRectF extent(0.,0.,width()*window()->devicePixelRatio(),height()*window()->devicePixelRatio());
                const auto candidates=sceneCandidates(device,extent,pad,true);
                const auto query=canvas_ordered_query_view(candidates.get());
                if(!candidates||query.count==0||query.count>c.local+1){
                    std::fprintf(stderr,"viewport-bounded index %s %s candidates=%zu local=%zu FAIL\n",
                        qPrintable(mode),qPrintable(name),query.count,c.local);return false;
                }
                std::fprintf(stderr,"viewport-bounded index %s %s candidates=%zu local=%zu PASS\n",
                    qPrintable(mode),qPrintable(name),query.count,c.local);
            }
            if(!rotated.save(artifactDir+"/large-"+mode+"-"+name+"-rotated.png"))return false;
            if(name=="scale-128")rotatedBaseline=rotated;
            if(name.startsWith("scale-")&&rotated!=rotatedBaseline){
                std::fprintf(stderr,"large canvas %s rotated visible-prefix parity: DIFF\n",qPrintable(name));return false;
            }
            // Revisit an exact settled rotated view after another angle.
            if(!navigate(home,pivot,pivot,1.,false,-.6)||capture().isNull()||
                !navigate(home,pivot,pivot,1.,false,.35)||capture()!=rotated){
                std::fprintf(stderr,"large canvas %s rotated revisit parity: DIFF\n",qPrintable(name));return false;
            }
            if(!navigate(home,pivot,pivot,1.,false,0.)||capture()!=initial){
                std::fprintf(stderr,"large canvas %s rotation reset parity: DIFF\n",qPrintable(name));return false;
            }
            std::fprintf(stderr,"large canvas %s rotation parity: match\n",qPrintable(name));
            // Replay normal production input over the local viewport.
            for(const QString &tool:QStringList{"phenix.ink.pen","phenix.ink.pencil","phenix.ink.eraser"}){
                setTool(tool);
                for(int i=0;i<3;++i){
                    const auto pos=[&](int j){return QPointF(60.+j*5.,220.+18.*std::sin(j*0.18+i));};
                    begin(sample(pos(0),.7,0));
                    for(int j=1;j<64;++j)append(sample(pos(j),.7,j*4));
                    if(!timed(tool+"_preview",i,[&]{preview();m_frame.stop();return true;}))return false;
                    const auto previewVisited=m_sceneVisited.load();
                    if(!timed(tool+"_live_frame_readback",i,[&]{return !capture().isNull();}))return false;
                    if(!checkLocalWork(m_sceneVisited.load()-previewVisited,"live-edit-preview"))return false;
                    if(tool=="phenix.ink.eraser"){
                        if(!timed(tool+"_cancel",i,[&]{cancel();return true;}))return false;
                        continue;
                    }
                    if(!timed(tool+"_commit",i,[&]{finish();return true;}))return false;
                    if(!timed(tool+"_committed_frame_readback",i,[&]{return !capture().isNull();}))return false;
                    if(!timed(tool+"_undo",i,[&]{undo();return true;}))return false;
                    if(!timed(tool+"_undo_frame_readback",i,[&]{return !capture().isNull();}))return false;
                }
            }
            // Prefetch is measured separately from normal navigation.
            if(expectGpu){
                if(!viewFrame("prefetch_prepare",0,{0.,0.},1.25,false))return false;
                m_prefetchIdle.stop();
                const auto before=m_hybridPrefetchPrepared.load(),hits=m_hybridPrefetchHits.load();
                m_prefetchDelta={-256.,0.};
                m_prefetchRequested=true;update();
                if(!timed("prefetch_idle",0,[&]{return !capture().isNull();}))return false;
                if(!viewFrame("prefetch_next_pan",0,{-256.,0.},1.25,false))return false;
                std::fprintf(stderr,"large canvas %s prefetch generated=%llu consumed=%llu\n",qPrintable(name),
                    static_cast<unsigned long long>(m_hybridPrefetchPrepared.load()-before),
                    static_cast<unsigned long long>(m_hybridPrefetchHits.load()-hits));
                m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
            }
            for(auto it=timings.begin();it!=timings.end();++it){
                auto &values=it.value();std::sort(values.begin(),values.end());
                const auto at=[&](double p){return values[size_t(std::ceil(p*values.size()))-1];};
                stats<<prefix<<it.key()<<'\t'<<values.size()<<'\t'<<at(.5)<<'\t'<<at(.95)<<'\t'<<values.back()<<'\n';
            }
            rows.flush();stats.flush();
            ++completed;
            std::fprintf(stderr,"large canvas fixture complete: %s %s\n",qPrintable(mode),qPrintable(name));
        }
        m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
        m_measureFrameStages=false;
        const size_t expected=suite=="all"?10:suite=="mixed"?2:4;
        return completed==expected;
    }
    bool benchmark(const QString &path,const QString &artifactDir) {
        if(!open(QUrl::fromLocalFile(path))||!installBindings(InputAdapter::defaults()))return false;
        // Transport-only comparison fixture: both encodings must use
        // identical primitives, not compare two different material models.
        // Production and contactSceneBench always negotiate contacts.
        if(!canvas_contact_rendering(false))return false;
        reload(true);
        QDir().mkpath(artifactDir);
        QFile file(artifactDir+"/performance.tsv");
        if(!file.open(QIODevice::WriteOnly|QIODevice::Text))return false;
        QTextStream report(&file);
        report<<"workload\tobjects\tsamples\titerations\tp50_ms\tp95_ms\tmax_ms\n";
        auto measure=[&](const QString &name,int objects,int samples,int iterations,auto operation){
            std::vector<double> times;times.reserve(iterations);
            operation(-1); // untimed warmup
            for(int i=0;i<iterations;++i){
                QElapsedTimer timer;timer.start();operation(i);times.push_back(timer.nsecsElapsed()/1e6);
            }
            std::sort(times.begin(),times.end());
            const auto at=[&](double q){return times[std::min(times.size()-1,size_t(std::ceil(q*times.size())-1))];};
            report<<name<<'\t'<<objects<<'\t'<<samples<<'\t'<<iterations<<'\t'<<at(.50)<<'\t'<<at(.95)<<'\t'<<times.back()<<'\n';
            report.flush();
            std::fprintf(stderr,"bench %s objects=%d samples=%d p50=%.4fms p95=%.4fms max=%.4fms\n",qPrintable(name),objects,samples,at(.5),at(.95),times.back());
        };
        bool ok=true;
        auto benchCheck=[](bool value,const char *expression,int line){if(!value)std::fprintf(stderr,"benchmark invariant failed line %d: %s\n",line,expression);return value;};
        // Cold includes Rust geometry, transport, native raster and PNG;
        // warm measures dependency-aware cache lookup without rerendering.
        for(const auto &tool:QStringList{"phenix.ink.pen","phenix.ink.pencil"}){
            const auto panel=menu(tool).value("panel").toMap();
            const auto values=panel.value("values");
            QStringList keys;
            for(const auto &entry:panel.value("parameters").toList()){
                const auto descriptor=entry.toMap(),kind=descriptor.value("kind").toMap();
                if(kind.value("type")=="number"&&kind.value("max").toDouble()>kind.value("min").toDouble()){
                    const auto key=descriptor.value("key").toString();
                    // Numeric settings need not provide a visual sweep.
                    if(!parameterPreview(tool,key,values,160,36).value("source").toString().isEmpty())
                        keys.append(key);
                }
            }
            if(keys.isEmpty())return false;
            for(int count:{1,10,20}){
                QVariantList requests;
                for(int i=0;i<count;++i)requests.append(QVariantMap{{"tool",tool},{"key",keys[i%keys.size()]},{"values",values},{"width",160+i},{"height",36}});
                m_parameterPreviews.clear();
                const auto serialReference=parameterPreviewsImpl(requests,false);
                m_parameterPreviews.clear();
                const auto parallelReference=parameterPreviewsImpl(requests,true);
                ok &= benchCheck(bool(serialReference==parallelReference),"serialReference==parallelReference",__LINE__);
                measure("parameter_previews_serial_raster/"+tool,0,count,11,[&](int){
                    m_parameterPreviews.clear();
                    ok &= benchCheck(bool(parameterPreviewsImpl(requests,false)==serialReference),"parameterPreviewsImpl(requests,false)==serialReference",__LINE__);
                });
                for(bool cold:{true,false}){
                    m_parameterPreviews.clear();
                    measure((cold?"parameter_previews_cold/":"parameter_previews_warm/")+tool,0,count,11,[&](int){
                        if(cold)m_parameterPreviews.clear();
                        auto results=parameterPreviews(requests);
                        ok &= benchCheck(bool(results.size()==count),"results.size()==count",__LINE__);
                        for(const auto &result:results)ok &= benchCheck(bool(!result.toMap().value("source").toString().isEmpty()),"!result.toMap().value(\"source\").toString().isEmpty()",__LINE__);
                    });
                }
            }
        }
        m_parameterPreviews.clear();
        m_reuseTiles=false;
        // Preserve the exhaustive decoder reference for the existing
        // raster benchmarks; compare numeric transport separately below.
        m_numericScene=false;reload(true);
        // Compare the same live gesture across full and compact transport.
        // Prepare the preceding samples outside the measured tail update.
        for(const auto &tool:QStringList{"phenix.ink.pen","phenix.ink.pencil","phenix.ink.highlighter"}){
            for(int count:{256,1024,4096}){
                QJsonArray prefix,tail;
                for(int i=0;i<count;++i){
                    auto s=sample({20+i*.6,120+10*std::sin(i*.06)},.2+.65*(.5+.5*std::sin(i*.019)),i*4);
                    if(i<count-16)prefix.append(s);else tail.append(s);
                }
                const auto prefixWire=json(prefix),tailWire=json(tail);
                const auto toolWire=tool.toUtf8();
                QJsonObject expected,actual;
                qint64 fullBytes=0,compactBytes=0;
                auto packet=[&](bool compact,const QByteArray &samples,size_t start,qint64 &bytes){
                    auto *raw=compact?canvas_preview_delta(toolWire.constData(),samples.constData(),m_epoch,start):canvas_preview(toolWire.constData(),samples.constData(),m_epoch,start);
                    bytes=raw?qint64(qstrlen(raw)):0;
                    return object(raw);
                };
                for(bool compact:{false,true}){
                    std::vector<double> times;
                    for(int n=0;n<=15;++n){
                        ++m_epoch;qint64 initialBytes=0;
                        auto initial=packet(compact,prefixWire,0,initialBytes);
                        if(!initial.contains("groups"))return false;
                        QElapsedTimer timer;timer.start();
                        qint64 bytes=0;
                        auto final=packet(compact,tailWire,size_t(count-16),bytes);
                        if(!expandPreview(final,initial))return false;
                        const double ms=timer.nsecsElapsed()/1e6;
                        if(n>0)times.push_back(ms);
                        if(compact){actual=final;compactBytes=bytes;}
                        else{expected=final;fullBytes=bytes;}
                    }
                    std::sort(times.begin(),times.end());
                    const auto at=[&](double q){return times[std::min(times.size()-1,size_t(std::ceil(q*times.size())-1))];};
                    const auto name=QString("preview_wire_%1/%2").arg(compact?"compact":"full",tool);
                    report<<name<<'\t'<<0<<'\t'<<count<<'\t'<<times.size()<<'\t'<<at(.5)<<'\t'<<at(.95)<<'\t'<<times.back()<<'\n';
                    report.flush();
                    std::fprintf(stderr,"bench %s objects=0 samples=%d p50=%.4fms p95=%.4fms max=%.4fms\n",qPrintable(name),count,at(.5),at(.95),times.back());
                }
                if(expected!=actual)return smokeFailure("preview wire","reconstructed scene differs");
                std::fprintf(stderr,"preview wire %s samples=%d full=%lld bytes compact=%lld bytes\n",qPrintable(tool),count,(long long)fullBytes,(long long)compactBytes);
            }
        }
        // Compare both input encodings with identical sample records and
        // the same compact output. Include serialization in the JSON path.
        for(int count:{256,1024,4096}){
            QJsonArray samples;
            std::vector<CanvasPointerSample> typed;
            typed.reserve(count);
            for(int i=0;i<count;++i){
                auto s=sample({20+i*.625,120+(i%17)*.125},.25+(i%9)/16.,i*4);
                if(i%2==0)s["tilt"]=QJsonObject{{"inclination",.375},{"azimuth",-.75}};
                samples.append(s);typed.push_back(typedSample(s));
            }
            const auto tool=QByteArray("phenix.ink.pen");
            QJsonObject jsonResult,typedResult;
            measure("pointer_json_preview",0,count,15,[&](int){
                jsonResult=object(canvas_preview_delta(tool.constData(),json(samples).constData(),++m_epoch,0));
            });
            measure("pointer_typed_preview",0,count,15,[&](int){
                typedResult=object(canvas_preview_samples(tool.constData(),typed.data(),typed.size(),++m_epoch,0));
            });
            ok &= benchCheck(bool(jsonResult.contains("groups")&&jsonResult==typedResult),"jsonResult.contains(\"groups\")&&jsonResult==typedResult",__LINE__);
        }
        // Identical typed input on both paths: only output transport and
        // decoding differ. Verify the incremental result by rendering it.
        for(const auto &tool:QStringList{"phenix.ink.pen","phenix.ink.pencil","phenix.ink.highlighter"}){
            const auto toolWire=tool.toUtf8();
            for(int count:{256,1024}){
                std::vector<CanvasPointerSample> samples;
                for(int i=0;i<count;++i)samples.push_back(pointerSample({20+i*.625,120+(i%17)*.125},.25+(i%9)/16.,i*4));
                const size_t prefix=samples.size()-16;
                std::vector<PreparedGroup> reference;
                measure("preview_geometry_json/"+tool,0,count,11,[&](int){
                    const auto initial=object(canvas_preview_samples(toolWire.constData(),samples.data(),prefix,++m_epoch,0));
                    auto next=object(canvas_preview_samples(toolWire.constData(),samples.data()+prefix,16,m_epoch,prefix));
                    const auto wire=next;
                    if(!expandPreview(next,initial)){ok=false;return;}
                    const auto old=initial.value("groups").toArray(),groups=next.value("groups").toArray(),patches=wire.value("groups").toArray();
                    std::vector<PreparedGroup> prior;
                    for(const auto &group:old)prior.push_back(prepareGroup(group.toObject(),nullptr,{},true));
                    reference.clear();
                    for(qsizetype i=0;i<groups.size();++i)reference.push_back(prepareGroup(groups.at(i).toObject(),size_t(i)<prior.size()?&prior[size_t(i)]:nullptr,patches.at(i).toObject(),true));
                });
                measure("preview_geometry_numeric/"+tool,0,count,11,[&](int){
                    using Packet=std::unique_ptr<CanvasGeometryPacket,decltype(&canvas_geometry_free)>;
                    ++m_epoch;
                    for(size_t start:{size_t(0),prefix}){
                        Packet packet(canvas_preview_geometry(toolWire.constData(),samples.data()+start,start?16:prefix,m_epoch,start),canvas_geometry_free);
                        if(!packet){ok=false;return;}
                        const auto *meta=canvas_geometry_metadata(packet.get());
                        const auto next=QJsonDocument::fromJson(QByteArray::fromRawData(meta,qsizetype(std::strlen(meta)))).object();
                        if(!prepareTypedPreview(next,canvas_geometry_data(packet.get()),canvas_geometry_count(packet.get()),start!=0)){ok=false;return;}
                    }
                });
                auto renderPrepared=[&](const std::vector<PreparedGroup> &groups){
                    QImage result(640,480,QImage::Format_ARGB32_Premultiplied);result.fill(Qt::white);
                    QPainter painter(&result);painter.setRenderHint(QPainter::Antialiasing);
                    for(const auto &group:groups)drawPreparedGroup(&painter,group);
                    painter.end();return result;
                };
                ok &= benchCheck(bool(!reference.empty()&&reference.size()==m_preparedPreview.size()&&renderPrepared(reference)==renderPrepared(m_preparedPreview)),"!reference.empty()&&reference.size()==m_preparedPreview.size()&&renderPrepared(reference)==renderPrepared(m_preparedPreview)",__LINE__);
                m_preparedPreview.clear();
            }
        }
        // Media LOD is a rendering-adapter capability, not an import-tool
        // feature. Exercise it with an ordinary image primitive's footprint.
        QImage media(2048,2048,QImage::Format_ARGB32_Premultiplied);
        for(int y=0;y<media.height();++y){
            auto *line=reinterpret_cast<QRgb *>(media.scanLine(y));
            for(int x=0;x<media.width();++x)line[x]=qRgb(x/8,y/8,(x+y)/16);
        }
        canvas_media::Cache mediaCache;
        const QRectF mediaRect(0,0,128,128);
        const auto loader=[&](){return media;};
        QImage mediaFull(192,192,QImage::Format_ARGB32_Premultiplied),mediaLod(mediaFull.size(),mediaFull.format());
        auto mediaFrame=[&](QImage &target,bool adaptive){
            target.fill(Qt::white);QPainter p(&target);
            p.setRenderHint(QPainter::SmoothPixmapTransform);
            p.translate(20,20);
            p.drawImage(mediaRect,mediaCache.get(1,mediaRect,p.deviceTransform(),loader,adaptive));
        };
        measure("media_minify_full",1,0,31,[&](int){mediaFrame(mediaFull,false);});
        measure("media_minify_lod",1,0,31,[&](int){mediaFrame(mediaLod,true);});
        int maxError=0;
        for(int y=0;y<mediaFull.height();++y)for(int x=0;x<mediaFull.width();++x){
            const auto a=mediaFull.pixelColor(x,y),b=mediaLod.pixelColor(x,y);
            maxError=std::max({maxError,std::abs(a.red()-b.red()),std::abs(a.green()-b.green()),std::abs(a.blue()-b.blue())});
        }
        // Unlike geometry-preserving optimizations, minification is a
        // filtered approximation. Enforce a color-error bound on a smooth
        // fixture and explicitly test the chosen level and memory ceiling.
        const auto selected=mediaCache.get(1,mediaRect,QTransform(),loader);
        ok &= benchCheck(bool(maxError<=3&&selected.size()==QSize(256,256)),"maxError<=3&&selected.size()==QSize(256,256)",__LINE__);
        ok &= benchCheck(bool(canvas_media::levelFor(media.size(),mediaRect,QTransform::fromScale(16.,1.))==0),"canvas_media::levelFor(media.size(),mediaRect,QTransform::fromScale(16.,1.))==0",__LINE__);
        QTransform rotated;rotated.rotate(35.);
        ok &= benchCheck(bool(canvas_media::levelFor(media.size(),mediaRect,rotated)==3),"canvas_media::levelFor(media.size(),mediaRect,rotated)==3",__LINE__);
        ok &= benchCheck(bool(mediaCache.retainedBytes()<=48ll*1024*1024),"mediaCache.retainedBytes()<=48ll*1024*1024",__LINE__);
        canvas_media::Cache tiny(128*1024);
        for(int n=0;n<4;++n)ok &= benchCheck(bool(!tiny.get(n,mediaRect,QTransform(),loader).isNull()),"!tiny.get(n,mediaRect,QTransform(),loader).isNull()",__LINE__);
        ok &= benchCheck(bool(tiny.retainedBytes()<=128*1024),"tiny.retainedBytes()<=128*1024",__LINE__);
        std::fprintf(stderr,"media LOD source=2048x2048 selected=%dx%d max_channel_error=%d retained_bytes=%lld\n",selected.width(),selected.height(),maxError,(long long)mediaCache.retainedBytes());
        // Exercise encoded-media LOD independently of the import tools.
        // Compare a cold reduced decode with full-size decode and verify
        // repeated frames do not fetch compressed asset bytes again.
        QByteArray encoded;
        QBuffer encoder(&encoded);encoder.open(QIODevice::WriteOnly);
        if(!media.save(&encoder,"JPEG",95))return false;
        encoder.close();
        canvas_media::Cache decoded;
        int loads=0;
        auto loadBytes=[&](){++loads;return encoded;};
        QImage coldFull,coldLod;
        measure("media_decode_full",1,0,15,[&](int){
            decoded.clear();coldFull=decoded.getEncoded(42,mediaRect,QTransform(),loadBytes,false);
        });
        measure("media_decode_lod",1,0,15,[&](int){
            decoded.clear();coldLod=decoded.getEncoded(42,mediaRect,QTransform(),loadBytes,true);
        });
        const int priorLoads=loads;
        measure("media_decode_lod_cached",1,0,31,[&](int){
            coldLod=decoded.getEncoded(42,mediaRect,QTransform(),loadBytes,true);
        });
        ok &= benchCheck(bool(loads==priorLoads&&coldFull.size()==QSize(2048,2048)&&coldLod.size()==QSize(256,256)),"loads==priorLoads&&coldFull.size()==QSize(2048,2048)&&coldLod.size()==QSize(256,256)",__LINE__);
        ok &= benchCheck(bool(decoded.retainedBytes()<=48ll*1024*1024),"decoded.retainedBytes()<=48ll*1024*1024",__LINE__);
        const auto scaled=coldFull.scaled(coldLod.size(),Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
        int decodeError=0;
        for(int y=0;y<scaled.height();++y)for(int x=0;x<scaled.width();++x){
            const auto a=scaled.pixelColor(x,y),b=coldLod.pixelColor(x,y);
            decodeError=std::max({decodeError,std::abs(a.red()-b.red()),std::abs(a.green()-b.green()),std::abs(a.blue()-b.blue())});
        }
        ok &= benchCheck(bool(decodeError<=12),"decodeError<=12",__LINE__);
        std::fprintf(stderr,"encoded media LOD max_channel_error=%d retained_bytes=%lld\n",decodeError,(long long)decoded.retainedBytes());
        InputAdapter reference,optimized;
        if(!reference.configure(InputAdapter::defaults())||!optimized.configure(InputAdapter::defaults()))return false;
        // Repeat unchanged physical input states at pen sampling rates; compare
        // to the original full serialization/router path on identical frames.
        QJsonObject baseline,fast;
        measure("route_uncached_batch_1000",0,1000,21,[&](int){for(int i=0;i<1000;++i)baseline=reference.route("phenix.ink.pen",true,false);});
        measure("route_cached_batch_1000",0,1000,21,[&](int){for(int i=0;i<1000;++i)fast=optimized.route("phenix.ink.pen",true);});
        ok &= benchCheck(bool(baseline==fast),"baseline==fast",__LINE__);
        // A thin varying-alpha path crossing tiles. Full-tile reference and
        // tight-tile raster must be bit-identical, not merely look similar.
        QJsonArray ribbon;
        for(int i=0;i<1024;++i){
            const double x=20+i*1.8,y=280+35*std::sin(i*.025);
            ribbon.append(x);ribbon.append(y-2.5);ribbon.append(x);ribbon.append(y+2.5);
            ribbon.append(.1+.85*(.5+.5*std::sin(i*.019)));
        }
        QImage oldRibbon(1920,1080,QImage::Format_ARGB32_Premultiplied),newRibbon(oldRibbon.size(),oldRibbon.format());
        auto raster=[&](QImage &image,bool tight){image.fill(Qt::white);QPainter p(&image);canvas_ribbon::paint(p,ribbon,Qt::black,tight);};
        raster(oldRibbon,false);raster(newRibbon,true);
        ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
        measure("ribbon_full_tiles",0,1024,21,[&](int){raster(oldRibbon,false);});
        measure("ribbon_tight_tiles",0,1024,21,[&](int){raster(newRibbon,true);});
        ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
        newRibbon.save(artifactDir+"/benchmark-ribbon.png");
        // Identical painter clip in both paths; the optimized renderer also
        // knows that clip while constructing and evaluating its triangles.
        const QRegion damage=QRegion(QRect(350,220,64,160)).united(QRect(1400,220,32,160));
        auto rasterDamage=[&](QImage &image,bool localized){
            image.fill(Qt::white);QPainter p(&image);p.setClipRegion(damage);
            canvas_ribbon::paint(p,ribbon,Qt::black,true,localized?&damage:nullptr);
        };
        measure("ribbon_dirty_full",0,1024,21,[&](int){rasterDamage(oldRibbon,false);});
        measure("ribbon_dirty_culled",0,1024,21,[&](int){rasterDamage(newRibbon,true);});
        ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
        // Dirty repaint must work for a transformed, fractional-position ribbon.
        QImage dirtyReference(400,240,QImage::Format_ARGB32_Premultiplied),dirtyActual(dirtyReference.size(),dirtyReference.format());
        const QRegion patch(QRect(21,30,100,70));
        for(bool optimized:{false,true}){
            auto &target=optimized?dirtyActual:dirtyReference;
            target.fill(Qt::white);
            QPainter p(&target);p.setClipRegion(patch);p.translate(-14.25,-35.5);p.scale(.65,.65);
            canvas_ribbon::paint(p,ribbon,Qt::black,true,optimized?&patch:nullptr);
        }
        ok &= benchCheck(bool(dirtyReference==dirtyActual),"dirtyReference==dirtyActual",__LINE__);
        const auto preparedRibbon=canvas_ribbon::prepare(ribbon);
        auto retainedDamage=[&](QImage &image,bool chunks){
            image.fill(Qt::white);QPainter p(&image);p.setClipRegion(damage);
            canvas_ribbon::paint(p,preparedRibbon,Qt::black,true,&damage,chunks);
        };
        measure("ribbon_dirty_prepared_exhaustive",0,1024,21,[&](int){retainedDamage(oldRibbon,false);});
        measure("ribbon_dirty_prepared_chunks",0,1024,21,[&](int){retainedDamage(newRibbon,true);});
        ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
        // The bounding hierarchy must not skip reflected or rotated
        // geometry, including the fractional clip used above.
        for(bool chunks:{false,true}){
            auto &target=chunks?dirtyActual:dirtyReference;
            target.fill(Qt::white);QPainter p(&target);p.setClipRegion(patch);
            p.translate(200.25,120.5);p.rotate(23);p.scale(-.65,.65);
            canvas_ribbon::paint(p,preparedRibbon,Qt::black,true,&patch,chunks);
        }
        ok &= benchCheck(bool(dirtyReference==dirtyActual),"dirtyReference==dirtyActual",__LINE__);
        // A wide ribbon activates the independent tile scheduler. The
        // optimized and serial paths must produce exactly the same pixels.
        QJsonArray wide;
        for(int i=0;i<1024;++i){
            const double x=20+i*1.8,y=350+50*std::sin(i*.025);
            wide.append(x);wide.append(y-42);wide.append(x);wide.append(y+42);
            wide.append(.1+.8*(.5+.5*std::sin(i*.019)));
        }
        const auto wideGeometry=canvas_ribbon::prepare(wide);
        auto wideFrame=[&](QImage &target,bool parallel){
            target.fill(Qt::white);QPainter painter(&target);
            canvas_ribbon::paint(painter,wideGeometry,Qt::black,true,nullptr,true,parallel);
        };
        measure("ribbon_wide_serial",0,1024,21,[&](int){wideFrame(oldRibbon,false);});
        measure("ribbon_wide_parallel",0,1024,21,[&](int){wideFrame(newRibbon,true);});
        ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
        // Retained live ribbon tiles must be pixel-identical to a fresh
        // raster even when the tail folds back over the retained prefix.
        auto liveRibbon=[&](int n,int changed){
            std::vector<double> values;values.reserve(size_t(n)*5);
            for(int i=0;i<n;++i){
                const double x=i<changed?20+i*1.5:20+changed*1.5-(i-changed)*2.5;
                const double y=280+30*std::sin(i*.025);
                values.insert(values.end(),{x,y-12.,x,y+12.,.25+.6*(.5+.5*std::sin(i*.019))});
            }
            return values;
        };
        const auto oldValues=liveRibbon(1008,1008);
        const auto nextValues=liveRibbon(1024,1008);
        auto prepareLive=[](const std::vector<double> &values,const canvas_ribbon::Geometry *prior,size_t keep,bool retain){
            return canvas_ribbon::prepareSequence(values.size(),[&](size_t i){return values[i];},prior,keep,retain);
        };
        auto drawLive=[](QImage &image,const canvas_ribbon::Geometry &g,const QColor &color=Qt::black){
            image.fill(Qt::white);QPainter p(&image);canvas_ribbon::paint(p,g,color);
        };
        auto livePrior=prepareLive(oldValues,nullptr,0,true);
        drawLive(oldRibbon,livePrior);
        size_t reused=0;
        measure("live_ribbon_full_raster",0,1024,21,[&](int){
            const auto full=prepareLive(nextValues,nullptr,0,false);drawLive(oldRibbon,full);
        });
        measure("live_ribbon_retained_tiles",0,1024,21,[&](int){
            const auto updated=prepareLive(nextValues,&livePrior,1008,true);
            const auto before=updated.raster->hits;
            drawLive(newRibbon,updated);
            reused=updated.raster->hits-before;
        });
        ok &= benchCheck(bool(oldRibbon==newRibbon&&reused>0),"oldRibbon==newRibbon&&reused>0",__LINE__);
        // Replacement, truncation, and color changes cannot retain stale
        // coverage. The repeated color frame may reuse its own tiles.
        auto liveNext=prepareLive(nextValues,&livePrior,1008,true);
        drawLive(newRibbon,liveNext);
        for(const auto &values:{liveRibbon(1024,600),liveRibbon(900,600),liveRibbon(1100,600)}){
            auto updated=prepareLive(values,&liveNext,600,true);
            const auto full=prepareLive(values,nullptr,0,false);
            drawLive(oldRibbon,full);drawLive(newRibbon,updated);ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
            drawLive(oldRibbon,full,Qt::red);drawLive(newRibbon,updated,Qt::red);ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
            liveNext=std::move(updated);
        }
        ok &= benchCheck(bool(liveNext.raster->bytes()<=canvas_ribbon::RasterCache::budget),"liveNext.raster->bytes()<=canvas_ribbon::RasterCache::budget",__LINE__);
        // Compare conservative point spans with an exhaustive draw under
        // translation, reflection, rotation and pressure-independent opacity.
        QJsonArray pointWire;
        for(int i=0;i<32768;++i){pointWire.append(i*.25);pointWire.append(120.+20.*std::sin(i*.025));}
        auto pointPrimitive=preparePrimitive(QJsonObject{
            {"points",pointWire},{"stroke",QJsonObject{{"color",QJsonArray{30,50,80}},{"width",2.5},{"opacity",.5}}}});
        auto pointFrame=[&](QImage &image,bool cull){
            image.fill(Qt::white);QPainter p(&image);p.setRenderHint(QPainter::Antialiasing);
            p.translate(1000.25,150.5);p.rotate(13);p.scale(-1.2,.8);
            const auto before=m_cull;m_cull=cull;
            paintPrepared(&p,pointPrimitive);m_cull=before;
        };
        measure("point_batch_exhaustive",0,32768,21,[&](int){pointFrame(oldRibbon,false);});
        measure("point_batch_visible_span",0,32768,21,[&](int){pointFrame(newRibbon,true);});
        ok &= benchCheck(bool(oldRibbon==newRibbon),"oldRibbon==newRibbon",__LINE__);
        // Real plugin strokes distributed over a large notebook; a viewport
        // contains both visible and off-screen objects. Commit, preview and
        // paint are timed independently, with cold and retained raster.
        QImage image(1920,1080,QImage::Format_ARGB32_Premultiplied);
        auto frame=[&](){image.fill(QColor("#faf9f4"));QPainter painter(&image);paint(&painter);};
        setTool("phenix.ink.pen");
        int seeded=0;
        for(int count:{100,1000,4000}){
            for(;seeded<count;++seeded){
                const double x=20+(seeded%24)*75,y=20+(seeded/24)*22;
                QJsonArray samples;
                for(int i=0;i<16;++i)samples.append(sample({x+i*3.,y+3*std::sin(i*.5)},.3+.6*i/15.,i*4));
                if(!canvas_commit(m_tool.toUtf8().constData(),json(samples).constData()))return false;
            }
            reload();
            if(m_order.size()!=count)return false;
            m_cull=false;
            measure("cold_paint_unculled_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
            const QImage reference=image.copy();
            m_cull=true;m_prepare=false;
            measure("cold_paint_decode_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
            ok &= benchCheck(bool(reference==image),"reference==image",__LINE__);
            m_prepare=true;
            measure("cold_paint_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
            ok &= benchCheck(bool(reference==image),"reference==image",__LINE__);
            frame();
            measure("warm_paint_1080p",count,0,31,[&](int){frame();});
            // Fresh previews of a pressure-sensitive pen, measuring exact
            // end-to-end JSON/brush tessellation and then raster separately.
            for(int length:{32,256,1024}){
                measure("ink_preview",count,length,11,[&](int){
                    begin(sample({30,120},.2,0));
                    for(int i=1;i<length;++i)append(sample({30+i*.8,120+10*std::sin(i*.05)},.2+.7*i/length,i*4));
                    preview();
                });
                if(!m_preview.contains("groups"))return false;
                measure("ink_preview_paint_1080p",count,length,21,[&](int){frame();});
                cancel();
            }
            // Full resynchronization exercises committed geometry transport,
            // preparation and ownership for identical retained documents.
            m_numericScene=false;
            measure("scene_reload_json_geometry",count,0,11,[&](int){reload(true);});
            frame();const QImage jsonFrame=image.copy();
            m_numericScene=true;
            measure("scene_reload_numeric_geometry",count,0,11,[&](int){reload(true);});
            frame();ok &= benchCheck(bool(jsonFrame==image),"jsonFrame==image",__LINE__);
            // Remaining legacy comparison rows require the JSON reference.
            m_numericScene=false;reload(true);
            m_compactScene=false;
            measure("scene_reload_full_metadata",count,0,31,[&](int){reload();});
            m_compactScene=true;
            measure("scene_reload_unchanged",count,0,31,[&](int){reload();});
            // Navigation through the actual plugin transaction, not only
            // the lightweight native viewport adapter.
            const auto startView=m_view;
            const QJsonArray panSamples{sample({30,40},1,0),sample({46,64},1,8)};
            const auto panWire=json(panSamples);
            measure("pan_tool_commit",count,2,31,[&](int){
                ok &= benchCheck(bool(canvas_commit("phenix.navigation.pan",panWire.constData())),"canvas_commit(\"phenix.navigation.pan\",panWire.constData())",__LINE__);
            });
            ok &= benchCheck(bool(canvas_view(json(startView).constData())),"canvas_view(json(startView).constData())",__LINE__);reload();
            // Append a real stroke and undo it outside the timed segment.
            // Keep document size stable between measured transactions.
            QJsonArray commitSamples;
            for(int i=0;i<64;++i)commitSamples.append(sample({60+i*.8,160+4*std::sin(i*.1)},.3+.6*i/63.,i*4));
            const auto wire=json(commitSamples);
            measure("commit_and_undo_64",count,64,31,[&](int){
                ok &= benchCheck(bool(canvas_commit(m_tool.toUtf8().constData(),wire.constData())),"canvas_commit(m_tool.toUtf8().constData(),wire.constData())",__LINE__);
                ok &= benchCheck(bool(canvas_undo()),"canvas_undo()",__LINE__);
            });
            reload();
            if(m_order.size()!=count)return false;
            // Paired append + undo + scene synchronization + paint. The
            // reference invalidates the whole raster at undo; the optimized
            // path restores only dirty tiles from the committed change.
            const auto repairs=m_committedRepairs;
            for(bool localized:{false,true}){
                m_repairCommitted=localized;frame();
                measure(localized?"local_edit_dirty_tiles":"local_edit_full_redraw",count,64,21,[&](int){
                    ok &= benchCheck(bool(canvas_commit(m_tool.toUtf8().constData(),wire.constData())),"canvas_commit(m_tool.toUtf8().constData(),wire.constData())",__LINE__);
                    reload();frame();
                    ok &= benchCheck(bool(canvas_undo()),"canvas_undo()",__LINE__);reload();frame();
                });
                if(!localized)m_referenceEdit=image.copy();
                else ok &= benchCheck(bool(m_referenceEdit==image),"m_referenceEdit==image",__LINE__);
            }
            ok &= benchCheck(bool(m_committedRepairs>repairs),"m_committedRepairs>repairs",__LINE__);
            m_referenceEdit={};
        }
        // Final image is a concrete visual fixture, not a screenshot of a
        // simulated FPS counter. These timings exclude the GPU/compositor.
        frame();ok &= benchCheck(bool(image.save(artifactDir+"/benchmark-notebook.png")),"image.save(artifactDir+\"/benchmark-notebook.png\")",__LINE__);
        // A mixed page, using actual contributed tools rather than synthetic
        // render primitives. Include active brush types, geometry and guides.
        if(!open(QUrl::fromLocalFile(path+"-mixed")))return false;
        const QStringList mix={"phenix.ink.pen","phenix.ink.pencil","phenix.ink.fineline","phenix.ink.highlighter","phenix.geometry.line-tool","phenix.geometry.rectangle-tool","phenix.geometry.ellipse-tool","phenix.geometry.oval-tool","phenix.geometry.construct.line"};
        int mixed=0;
        for(int count:{120,600}){
            for(;mixed<count;++mixed){
                const auto tool=mix.at(mixed%mix.size());
                const double x=30+(mixed%12)*150,y=30+(mixed/12)*105;
                QJsonArray samples;
                const int length=tool.startsWith("phenix.ink.")?32:2;
                for(int j=0;j<length;++j){
                    const double t=double(j)/(length-1);
                    samples.append(sample({x+80*t,y+55*t+std::sin(t*6)*3},.25+.65*t,j*4));
                }
                if(!canvas_commit(tool.toUtf8().constData(),json(samples).constData()))return false;
            }
            setTool("phenix.ink.pen");reload();
            // The workload count denotes tool invocations. A guide may
            // materialize several independent defining points, and a
            // painted quick shape may own an additional reference.
            qsizetype painted=0,definitions=0;
            for(const auto &id:m_order){
                const auto group=m_preparedGroups.constFind(key(id));
                if(group==m_preparedGroups.cend())return smokeFailure("mixed benchmark","missing prepared group");
                if(!group->primitives.empty()||group->contact)++painted;
                else ++definitions;
            }
            qsizetype expectedPainted=0;
            for(int i=0;i<count;++i)if(mix.at(i%mix.size())!="phenix.geometry.construct.line")++expectedPainted;
            std::fprintf(stderr,"mixed fixture invocations=%d stored=%lld painted=%lld definitions=%lld\n",count,
                static_cast<long long>(m_order.size()),static_cast<long long>(painted),static_cast<long long>(definitions));
            if(!benchCheck(painted==expectedPainted&&definitions>=count-expectedPainted,
                "mixed fixture preserves painted and guide workload",__LINE__))return false;
            m_cull=false;
            measure("mixed_cold_unculled_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
            const QImage full=image.copy();
            m_cull=true;m_prepare=false;
            measure("mixed_cold_decode_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
            ok &= benchCheck(bool(full==image),"full==image",__LINE__);
            m_prepare=true;
            measure("mixed_cold_culled_1080p",count,0,21,[&](int){m_cache={};m_cachedCount=0;frame();});
            ok &= benchCheck(bool(full==image),"full==image",__LINE__);
            measure("mixed_cached_1080p",count,0,31,[&](int){frame();});
            for(const auto &tool:QStringList{"phenix.ink.pen","phenix.ink.pencil","phenix.ink.highlighter","phenix.geometry.rectangle-tool","phenix.selection.select","phenix.ink.eraser"}){
                setTool(tool);
                measure("mixed_preview/"+tool,count,64,21,[&](int){
                    begin(sample({35,35},.2,0));
                    for(int j=1;j<64;++j)append(sample({35+j*1.5,35+j*.9},.2+.7*j/63.,j*4));
                    preview();
                    ok &= benchCheck(bool(m_preview.contains("groups")),"m_preview.contains(\"groups\")",__LINE__);
                });
                const bool editing=!m_preview.value("hidden_objects").toArray().isEmpty()||!m_preview.value("object_transforms").toObject().isEmpty();
                if(editing){
                    m_damagePreview=false;
                    measure("mixed_edit_full_paint/"+tool,count,64,21,[&](int){frame();});
                    const auto fullEdit=image.copy();
                    m_damagePreview=true;
                    const auto reuses=m_damageReuses;
                    measure("mixed_preview_paint/"+tool,count,64,21,[&](int){frame();});
                    if(m_damageReuses>reuses)ok &= benchCheck(bool(fullEdit==image),"fullEdit==image",__LINE__);
                }else measure("mixed_preview_paint/"+tool,count,64,21,[&](int){frame();});
                cancel();
            }
            setTool("phenix.ink.pen");
            const auto base=m_view;
            auto panFrame=[&](int i){
                ok &= benchCheck(bool(navigate(base,{0,0},{double(i*16),-double(i*24)},1.)),"navigate(base,{0,0},{double(i*16),-double(i*24)},1.)",__LINE__);
                frame();
            };
            m_reuseViews=false;m_viewCache.clear();
            m_reusePan=false;
            measure("mixed_pan_full_redraw_1080p",count,0,31,panFrame);
            const auto referencePan=image.copy();
            // Validate the entire sequence, not only its final frame.
            std::vector<QImage> panReferences;
            for(int i=0;i<31;++i){panFrame(i);panReferences.push_back(image.copy());}
            m_reusePan=true;
            ok &= benchCheck(bool(navigate(base,{0,0},{0,0},1.)),"navigate(base,{0,0},{0,0},1.)",__LINE__);frame();
            const auto panReuses=m_panReuses;
            measure("mixed_pan_and_paint_1080p",count,0,31,panFrame);
            ok &= benchCheck(bool(m_panReuses>panReuses),"m_panReuses>panReuses",__LINE__);
            ok &= benchCheck(bool(referencePan==image),"referencePan==image",__LINE__);
            for(int i=0;i<31;++i){
                panFrame(i);
                if(image!=panReferences[size_t(i)]){
                    std::fprintf(stderr,"pan pixel mismatch objects=%d frame=%d\n",count,i);
                    image.save(artifactDir+"/pan-actual.png");
                    panReferences[size_t(i)].save(artifactDir+"/pan-reference.png");
                    ok=false;break;
                }
            }
            ok &= benchCheck(bool(navigate(base,{0,0},{0,0},1.)),"navigate(base,{0,0},{0,0},1.)",__LINE__);
            // Alternating exact zoom views: use identical anchor/scale and
            // compare the retained view with a fresh raster at every scale.
            auto zoomFrame=[&](int i){
                ok &= benchCheck(bool(navigate(base,{640,360},{640,360},i%2==0?1.25:0.8)),"navigate(base,{640,360},{640,360},i%2==0?1.25:0.8)",__LINE__);
                frame();
            };
            m_reuseViews=false;m_viewCache.clear();
            measure("mixed_zoom_revisit_full",count,0,21,zoomFrame);
            const auto zoomReference=image.copy();
            m_reuseViews=true;
            const auto reuse=m_viewReuses;
            measure("mixed_zoom_revisit_cached",count,0,21,zoomFrame);
            ok &= benchCheck(bool(m_viewReuses>reuse&&zoomReference==image),"m_viewReuses>reuse&&zoomReference==image",__LINE__);
            ok &= benchCheck(bool(navigate(base,{0,0},{0,0},1.)),"navigate(base,{0,0},{0,0},1.)",__LINE__);frame();
            // Return to nearby, but not identical, views after leaving the
            // viewport entirely. Exact-view caching cannot explain reuse.
            m_reuseViews=false;m_viewCache.clear();
            auto revisit=[&](int i){
                const int phase=(i+4)%4;
                const QPointF offsets[]={{0,0},{-2050,0},{24,0},{-2082,0}};
                ok &= benchCheck(bool(navigate(base,{0,0},offsets[phase],1.)),"navigate(base,{0,0},offsets[phase],1.)",__LINE__);frame();
            };
            std::vector<QImage> expected;
            m_reuseTiles=false;
            for(int i=0;i<4;++i){revisit(i);expected.push_back(image.copy());}
            measure("mixed_region_revisit_full",count,0,21,revisit);
            m_worldTiles.clear();m_tileAnchorValid=false;m_reuseTiles=true;
            const auto tileReuses=m_worldTileReuses;
            measure("mixed_region_revisit_tiles",count,0,21,revisit);
            for(int i=0;i<4;++i){revisit(i);ok &= benchCheck(bool(expected[size_t(i)]==image),"expected[size_t(i)]==image",__LINE__);}
            ok &= benchCheck(bool(m_worldTileReuses>tileReuses),"m_worldTileReuses>tileReuses",__LINE__);
            ok &= benchCheck(bool(m_worldTiles.bytes()<=8u*1024u*1024u),"m_worldTiles.bytes()<=8u*1024u*1024u",__LINE__);
            // Cache a view, leave it, edit its offscreen contents and return.
            // Both old and new pixels must agree with a full redraw, while
            // the unaffected tiles are still retained.
            revisit(0);revisit(1);
            const auto invalidations=m_worldTileInvalidations;
            const auto beforeBytes=m_worldTiles.bytes();
            // Input is in viewport coordinates; map the old visible
            // interior into the current, deliberately distant viewport.
            const QJsonArray offscreenStroke{sample({300-2050.,300},.6,0),sample({330-2050.,307},.8,8)};
            const auto offscreenWire=json(offscreenStroke);
            ok &= benchCheck(bool(canvas_commit("phenix.ink.pen",offscreenWire.constData())),"canvas_commit(\"phenix.ink.pen\",offscreenWire.constData())",__LINE__);
            reload();
            ok &= benchCheck(bool(m_worldTileInvalidations>invalidations&&m_worldTiles.bytes()>0&&m_worldTiles.bytes()<beforeBytes),"m_worldTileInvalidations>invalidations&&m_worldTiles.bytes()>0&&m_worldTiles.bytes()<beforeBytes",__LINE__);
            revisit(2);const auto edited=image.copy();
            m_reuseTiles=false;m_cache={};m_cachedCount=0;frame();
            ok &= benchCheck(bool(edited==image),"edited==image",__LINE__);
            m_reuseTiles=true;revisit(1);
            const auto undoInvalidations=m_worldTileInvalidations;
            ok &= benchCheck(bool(canvas_undo()),"canvas_undo()",__LINE__);reload();revisit(2);
            ok &= benchCheck(bool(expected[2]==image),"expected[2]==image",__LINE__);
            ok &= benchCheck(bool(m_worldTileInvalidations>undoInvalidations),"m_worldTileInvalidations>undoInvalidations",__LINE__);
            m_reuseTiles=false;m_worldTiles.clear();m_tileAnchorValid=false;
            m_reuseViews=true;ok &= benchCheck(bool(navigate(base,{0,0},{0,0},1.)),"navigate(base,{0,0},{0,0},1.)",__LINE__);frame();
        }
        m_reuseTiles=true;
        frame();ok &= benchCheck(bool(image.save(artifactDir+"/benchmark-mixed.png")),"image.save(artifactDir+\"/benchmark-mixed.png\")",__LINE__);
        return ok;
    }
    bool renderChecks(const QString &artifactDir) {
        const QColor paper("#faf9f4");
        QImage ink(160, 120, QImage::Format_ARGB32_Premultiplied);
        ink.fill(paper);
        {
            QPainter p(&ink);
            paint(&p);
        }
        int changedPixels = 0;
        for (int y=0; y<ink.height(); ++y)
            for (int x=0; x<ink.width(); ++x)
                if (ink.pixelColor(x,y) != paper) ++changedPixels;
        QImage repeat(ink.size(),ink.format());
        repeat.fill(paper);
        {
            QPainter p(&repeat);
            paint(&p);
        }
        m_numericScene=false;reload(true);
        m_prepare=false;m_cache={};m_cachedCount=0;
        QImage decoded(ink.size(),ink.format());decoded.fill(paper);
        {QPainter p(&decoded);paint(&p);}
        m_numericScene=true;reload(true);
        m_prepare=true;m_cache={};m_cachedCount=0;
        repeat.fill(paper);{QPainter p(&repeat);paint(&p);}
        if (repeat!=ink || decoded!=ink || m_cachedCount!=m_order.size()) {
            qWarning("Committed raster cache differs on repeat paint");
            return false;
        }
        if (changedPixels < 10 || ink.pixelColor(159,119) != paper) {
            qWarning("Committed ink is missing or outside expected bounds");
            return false;
        }
        // Exercise the native coverage compositor independently of the
        // document transport, including different colors and opacities.
        {
            auto marker=[](const QColor &c,double x1,double y1,double x2,double y2){
                QJsonObject d{{"stroke",QJsonObject{{"color",QJsonArray{c.red(),c.green(),c.blue()}},{"width",16.},{"opacity",c.alphaF()}}},
                    {"commands",QJsonArray{QJsonArray{"M",x1,y1},QJsonArray{"L",x2,y2}}}};
                return preparePrimitive(d);
            };
            auto yellow=QColor(244,207,45,82);
            auto horizontal=marker(yellow,20,50,130,50);
            auto vertical=marker(yellow,70,20,70,90);
            QImage coverage(160,120,QImage::Format_ARGB32_Premultiplied);coverage.fill(paper);
            {
                QPainter p(&coverage);p.setRenderHint(QPainter::Antialiasing);
                std::vector<CoverageColor> colors;
                if(!collectCoverage(horizontal,QTransform(),colors)||!collectCoverage(vertical,QTransform(),colors))return false;
                paintCoverage(&p,colors);
            }
            if(coverage.pixelColor(40,50)==paper||coverage.pixelColor(40,50)!=coverage.pixelColor(70,50))return false;
            auto blue=marker(QColor(65,155,230,82),70,20,70,90);
            coverage.fill(paper);
            {
                QPainter p(&coverage);p.setRenderHint(QPainter::Antialiasing);
                std::vector<CoverageColor> colors;
                if(!collectCoverage(horizontal,QTransform(),colors)||!collectCoverage(blue,QTransform(),colors)||!collectCoverage(horizontal,QTransform(),colors))return false;
                if(colors.size()!=2)return false;
                paintCoverage(&p,colors);
            }
            if(coverage.pixelColor(40,50)==coverage.pixelColor(70,50)||coverage.pixelColor(70,35)==coverage.pixelColor(70,50))return false;
            if(!artifactDir.isEmpty()&&(!QDir().mkpath(artifactDir)||!coverage.save(artifactDir+"/highlighter-coverage.png")))return false;
            // Keep overlapping strokes (including different opacities)
            // together, while distant content never enters their union.
            const auto strong=marker(QColor(244,207,45,150),70,20,70,90);
            auto fixture=[&](bool remote){
                QImage image(160,120,QImage::Format_ARGB32_Premultiplied);image.fill(paper);
                QPainter p(&image);p.setRenderHint(QPainter::Antialiasing);
                std::vector<CoverageColor> colors;
                collectCoverage(horizontal,QTransform(),colors);
                if(remote)for(int j=0;j<320;++j)
                    collectCoverage(horizontal,QTransform::fromTranslate(4096.+j*200.,4096.+(j%7)*300.),colors);
                collectCoverage(strong,QTransform(),colors);
                collectCoverage(vertical,QTransform(),colors);
                const auto groups=coverageComponents(colors.front().shapes,p.deviceTransform());
                if(groups.size()!=(remote?321u:1u))return QImage{};
                paintCoverage(&p,colors);p.end();return image;
            };
            // The cache identity is insensitive to translation and to
            // scale changes preserving the exact partition. Different
            // membership or committed content must never reuse a plan.
            std::vector<CoverageColor> cacheColors;
            collectCoverage(horizontal,QTransform(),cacheColors,"committed-1");
            collectCoverage(vertical,QTransform(),cacheColors,"committed-2");
            const auto partitions=coveragePartitions(cacheColors,QTransform());
            const auto scaled=coveragePartitions(cacheColors,QTransform::fromScale(2.,2.));
            if(partitions.size()!=1||partitions[0].size()!=1||scaled!=partitions)return false;
            const auto planKey=coverageComponentKey(cacheColors[0],partitions[0][0]);
            CoveragePlanCache cache;
            const auto plan=std::make_shared<const CoverageFills>(prepareCoverage(cacheColors,partitions));
            cache.put(planKey,plan);
            // An unrelated dynamic component cannot invalidate this plan.
            collectCoverage(horizontal,QTransform::fromTranslate(4096.,4096.),cacheColors);
            const auto expanded=coveragePartitions(cacheColors,QTransform());
            if(expanded[0].size()!=2||coverageComponentKey(cacheColors[0],expanded[0][0])!=planKey||
                !coverageComponentKey(cacheColors[0],expanded[0][1]).isEmpty()||cache.get(planKey)!=plan)return false;
            cacheColors[0].shapes[0].identity="committed-3";
            if(cache.get(coverageComponentKey(cacheColors[0],expanded[0][0])))return false;
            if(coverageComponentKey(cacheColors[0],{1,0})==coverageComponentKey(cacheColors[0],{0,1}))return false;
            // A remote first occurrence of a color must not change its
            // stacking relative to other visible colors. Filter only after
            // globally ordered components have been constructed.
            std::vector<CoverageColor> ordered;
            collectCoverage(horizontal,QTransform::fromTranslate(4096.,4096.),ordered);
            collectCoverage(blue,QTransform(),ordered);
            collectCoverage(horizontal,QTransform(),ordered);
            if(ordered.size()!=2)return false;
            const auto orderedPartitions=coveragePartitions(ordered,QTransform());
            const QTransform identity;
            const auto full=prepareCoverage(ordered,orderedPartitions);
            const auto culled=prepareCoverage(ordered,orderedPartitions,&identity,QRectF(0,0,180,120));
            auto coverageImage=[&](const CoverageFills &fills){
                QImage result(180,120,QImage::Format_ARGB32_Premultiplied);result.fill(Qt::white);
                QPainter painter(&result);painter.setRenderHint(QPainter::Antialiasing);paintCoverageFills(&painter,fills);painter.end();return result;
            };
            if(culled.size()>=full.size()||coverageImage(culled)!=coverageImage(full))return false;
            std::vector<CoverageColor> incorrectlyReordered;
            collectCoverage(blue,QTransform(),incorrectlyReordered);
            collectCoverage(horizontal,QTransform(),incorrectlyReordered);
            if(coverageImage(prepareCoverage(incorrectlyReordered,identity))==coverageImage(full))return false;
            // Compare against the old sequential union on a dense
            // overlapping rectilinear fixture with holes and two alphas.
            CoverageColor dense{yellow.rgb(),{}};
            for(int j=0;j<192;++j){
                QPainterPath path;
                path.addRect(QRectF(8+(j%24)*5,8+(j/24)*9,12,12));
                if(j%7==0)path.addRect(QRectF(11+(j%24)*5,11+(j/24)*9,3,3));
                dense.shapes.push_back({j%5==0?150:82,path,{}});
            }
            std::vector<size_t> indices;
            for(size_t j=0;j<dense.shapes.size();++j)indices.push_back(j);
            QElapsedTimer unionClock;unionClock.start();
            QMap<int,QPainterPath> sequential;
            for(const auto &shape:dense.shapes)addCoveragePath(sequential[shape.alpha],shape.path);
            QPainterPath stronger;
            CoverageFills reference;
            for(auto it=sequential.constEnd();it!=sequential.constBegin();){
                --it;
                QColor color=QColor::fromRgb(dense.rgb);color.setAlpha(it.key());
                reference.emplace_back(color,stronger.isEmpty()?it.value():it.value().subtracted(stronger));
                addCoveragePath(stronger,it.value());
            }
            const double sequentialMs=unionClock.nsecsElapsed()/1e6;
            unionClock.restart();
            const auto balanced=prepareCoverageComponent(dense,indices);
            const double balancedMs=unionClock.nsecsElapsed()/1e6;
            const auto referenceImage=coverageImage(reference),balancedImage=coverageImage(balanced);
            size_t different=0;int maximum=0;
            for(int y=0;y<referenceImage.height();++y)for(int x=0;x<referenceImage.width();++x){
                const auto a=referenceImage.pixelColor(x,y),b=balancedImage.pixelColor(x,y);
                const int error=std::max({std::abs(a.red()-b.red()),std::abs(a.green()-b.green()),std::abs(a.blue()-b.blue()),std::abs(a.alpha()-b.alpha())});
                if(error){++different;maximum=std::max(maximum,error);}
            }
            std::fprintf(stderr,"dense coverage union sequential_ms=%.4f balanced_ms=%.4f differing_pixels=%zu max_channel_error=%d\n",
                sequentialMs,balancedMs,different,maximum);
            if(!artifactDir.isEmpty()){
                if(!referenceImage.save(artifactDir+"/coverage-union-sequential.png")||
                   !balancedImage.save(artifactDir+"/coverage-union-balanced.png"))return false;
            }
            if(different)return false;
            // Retain intermediate immutable results across a local edit.
            // Compare cached execution with the identical uncached tree,
            // not a different union order. Remove two neighboring shapes
            // from the tail, then insert an uncached live shape.
            for(size_t i=0;i<dense.shapes.size();++i)dense.shapes[i].identity="dense-"+QString::number(qulonglong(i));
            CoverageUnionCache subtrees;
            const auto cold=prepareCoverageComponent(dense,indices,&subtrees);
            if(coverageImage(cold)!=balancedImage||!subtrees.builds)return false;
            indices.pop_back();indices.pop_back();
            const auto buildsBefore=subtrees.builds,hitsBefore=subtrees.hits;
            const auto edited=prepareCoverageComponent(dense,indices,&subtrees);
            if(coverageImage(edited)!=coverageImage(prepareCoverageComponent(dense,indices))||
               subtrees.hits==hitsBefore||subtrees.builds-buildsBefore>=indices.size()/2)return false;
            dense.shapes.back().identity.clear();
            indices.push_back(dense.shapes.size()-1);
            const auto live=prepareCoverageComponent(dense,indices,&subtrees);
            if(coverageImage(live)!=coverageImage(prepareCoverageComponent(dense,indices)))return false;
            std::fprintf(stderr,"coverage subtree reuse after edit: hits=%zu builds=%zu exact parity PASS\n",
                subtrees.hits-hitsBefore,subtrees.builds-buildsBefore);
            // Directly verify disjoint odd-even holes are retained, even
            // if both members arrived from a plugin as ordinary paths.
            QPainterPath holed;holed.addRect(QRectF(10,10,30,30));holed.addRect(QRectF(20,20,10,10));
            QPainterPath remoteHole=QTransform::fromTranslate(60,0).map(holed);
            addCoveragePath(holed,remoteHole);
            if(holed.contains(QPointF(25,25))||holed.contains(QPointF(85,25))||
               !holed.contains(QPointF(15,15))||!holed.contains(QPointF(75,15)))return false;
            const auto local=fixture(false),remote=fixture(true);
            if(local.isNull()||remote!=local||local.pixelColor(70,50)!=local.pixelColor(70,35)||
               local.pixelColor(70,50)==local.pixelColor(40,50))return false;
        }
        // Render a synthetic wire scene independently of plugin state. The
        // transform and fill-rule tests protect the Android/Qt adapter contract.
        const auto fixture = QJsonDocument::fromJson(R"json({
          "transform":[1,0,0,1,10,10],
          "paths":[
            {"fill":[30,100,180],"commands":[["M",10,10],["L",70,10],["L",70,55],["L",10,55],["Z"],["M",25,20],["L",55,20],["L",55,45],["L",25,45],["Z"]]},
            {"fill":null,"stroke":{"color":[180,30,70],"width":8,"opacity":0.5},"commands":[["M",90,20],["L",150,20],["C",165,20,165,50,180,50]]},
            {"fill":null,"stroke":{"color":[10,100,60],"width":8,"opacity":1},"points":[105,55,125,55]},
            {"color":[30,30,30],"ribbon":[10,80,10,100,0.2,60,80,60,100,0.6,110,80,110,100,1]},
            {"color":[20,120,160],"ribbon":[10,125,10,140,0.5,60,120,60,145,0.5,110,125,110,140,0.5]},
            {"label":"Guide","position":[165,95],"size":14,"color":[20,20,20]}
          ]
        })json").object();
        QImage image(220,175,QImage::Format_ARGB32_Premultiplied);
        image.fill(Qt::white);
        {
            QPainter p(&image);
            p.setRenderHint(QPainter::Antialiasing);
            drawGroup(&p,fixture);
        }
        auto check = [&](bool ok, const char *reason) {
            if (!ok) qWarning("Render contract: %s", reason);
            return ok;
        };
        bool ok = true;
        // A short reversal used to cancel the winding contour at the end
        // of handwritten strokes. Both opaque and translucent folds must
        // cover the retraced centerline, without double compositing.
        QImage folds(220,100,QImage::Format_ARGB32_Premultiplied);folds.fill(Qt::white);
        for(int i=0;i<2;++i){
            const double y=10.+i*45.,a=i==0?1.:.5;
            auto folded=preparePrimitive(QJsonObject{{"color",QJsonArray{0,0,0}},
                {"ribbon",QJsonArray{10,y,10,y+20,a,100,y,100,y+20,a,30,y,30,y+20,a}}});
            ok &= check(folded.ribbon.uniformAlpha()&&!folded.ribbon.contourSafe(),"fold detection");
            QPainter p(&folds);paintPrepared(&p,folded);
            p.end();
            const auto expected=i==0?0:127;
            ok &= check(std::abs(folds.pixelColor(70,int(y)+10).red()-expected)<=1,"retraced ink retains coverage once");
        }
        if(!artifactDir.isEmpty()){QDir().mkpath(artifactDir);ok &= folds.save(artifactDir+"/ribbon-folds.png");}
        ok &= check(image.pixelColor(50,40) == QColor(30,100,180),"nonzero fill or object transform");
        ok &= check(image.pixelColor(5,5) == QColor(Qt::white),"unexpected outside drawing");
        const auto half = image.pixelColor(130,30);
        ok &= check(half.red()>200 && half.green()>120 && half.green()<170 && half.blue()>140 && half.blue()<190,"stroke opacity");
        ok &= check(image.pixelColor(115,65) == QColor(10,100,60),"compact point batch");
        const int low=image.pixelColor(30,100).red(), mid=image.pixelColor(70,100).red(), high=image.pixelColor(110,100).red();
        ok &= check(low>mid && mid>high && high<90,"ribbon opacity progression");
        const auto uniform=image.pixelColor(60,143);
        ok &= check(uniform.red()>125 && uniform.red()<150 && uniform.blue()>195 && uniform.blue()<220,"uniform ribbon alpha");
        // A folded ribbon must not darken at shared or repeated triangles.
        // The slope crosses tile boundaries and has fractional outer edges.
        QImage seams(300,100,QImage::Format_ARGB32_Premultiplied);
        seams.fill(Qt::white);
        {
            QPainter p(&seams);
            const QJsonArray folded{10,20.5,10,40.5,0.5,
                145,20.5,145,40.5,0.5, 280,20.5,280,40.5,0.75,
                145,20.5,145,40.5,0.5, 10,20.5,10,40.5,0.5};
            canvas_ribbon::paint(p,folded,Qt::black);
        }
        for (int x=15;x<140;++x)
            ok &= check(std::abs(seams.pixelColor(x,30).red()-127)<=1,"triangle/tile seam or double blend");
        ok &= check(seams.pixelColor(75,20).red()>180 && seams.pixelColor(75,20).red()<205,"fractional edge coverage");
        ok &= check(seams.pixelColor(75,19)==QColor(Qt::white),"outside ribbon coverage");
        ok &= check(seams.pixelColor(260,30).red()<90,"variable opacity after tile boundary");
        // The physical-pixel path must respect device pixel ratio and world transform.
        QImage hidpi(200,100,QImage::Format_ARGB32_Premultiplied);
        hidpi.setDevicePixelRatio(2);
        hidpi.fill(Qt::white);
        {
            QPainter p(&hidpi);
            p.translate(5,5);
            canvas_ribbon::paint(p,QJsonArray{10,10,10,20,0.5,40,10,40,20,0.8},Qt::black);
        }
        ok &= check(hidpi.pixelColor(60,40).red()<110,"HiDPI transform");
        ok &= check(hidpi.pixelColor(10,10)==QColor(Qt::white),"HiDPI outside");
        // Exact pixel equivalence of incremental preparation, including
        // replacement tails, truncation, style changes and opacity transitions.
        auto preparedImage=[&](const PreparedGroup &group){
            QImage result(320,180,QImage::Format_ARGB32_Premultiplied);result.fill(Qt::white);
            QPainter p(&result);p.setRenderHint(QPainter::Antialiasing);
            drawPreparedGroup(&p,group);p.end();return result;
        };
        auto sequences=[](int count,bool variable){
            QJsonArray commands,points,ribbon;
            commands.append(QJsonArray{"M",10,20});
            for(int i=0;i<count;++i){
                const double x=10.+i*1.5,y=60.+std::sin(i*.12)*8.;
                if(i%3==0)commands.append(QJsonArray{"C",x-1,y-1,x-.5,y+.5,x,y});
                else commands.append(QJsonArray{"L",x,y});
                points.append(x);points.append(y+35.);
                ribbon.append(x);ribbon.append(y+65.);ribbon.append(x);ribbon.append(y+75.);
                ribbon.append(variable?0.2+0.6*(i%7)/6.:0.5);
            }
            return QJsonObject{{"transform",QJsonArray{1,0,0,1,0,0}},{"paths",QJsonArray{
                QJsonObject{{"commands",commands},{"stroke",QJsonObject{{"color",QJsonArray{60,30,90}},{"width",2},{"opacity",.7}}}},
                QJsonObject{{"points",points},{"stroke",QJsonObject{{"color",QJsonArray{10,80,70}},{"width",2},{"opacity",.6}}}},
                QJsonObject{{"ribbon",ribbon},{"color",QJsonArray{30,30,30}}}
            }}};
        };
        auto previous=sequences(128,false);
        auto prepared=prepareGroup(previous,nullptr,{},true);
        for(const int count:{160,96,192,192}){
            auto next=sequences(count,true);
            auto wire=next;
            const auto oldPaths=previous.value("paths").toArray();
            auto paths=wire.value("paths").toArray();
            for(qsizetype i=0;i<paths.size();++i){
                auto path=paths.at(i).toObject();
                const QString field=i==0?"commands":i==1?"points":"ribbon";
                const auto old=oldPaths.at(i).toObject().value(field).toArray(),now=path.value(field).toArray();
                const qsizetype stride=i==0?1:i==1?2:5;
                qsizetype keep=0;
                while(keep+stride<=std::min(old.size(),now.size())){
                    bool same=true;for(qsizetype j=0;j<stride;++j)same&=old.at(keep+j)==now.at(keep+j);
                    if(!same)break;keep+=stride;
                }
                QJsonArray tail;for(auto j=keep;j<now.size();++j)tail.append(now.at(j));
                path.remove(field);
                path.insert("sequence_patch",QJsonObject{{"field",field},{"base_len",qint64(old.size())},{"keep",qint64(keep)},{"tail",tail}});
                paths.replace(i,path);
            }
            wire.insert("paths",paths);
            auto retained=prepareGroup(next,&prepared,wire,true);
            if(next==previous){
                const auto oldView=canvas_render_geometry_view(prepared.primitives[0].geometry.get());
                const auto newView=canvas_render_geometry_view(retained.primitives[0].geometry.get());
                ok &= check(oldView.values==newView.values&&retained.primitives[0].pathReady,
                    "unchanged path shares Rust geometry and native path");
                size_t oldCount=0,newCount=0;
                const auto *oldSections=prepared.primitives[2].ribbon.sections(oldCount);
                const auto *newSections=retained.primitives[2].ribbon.sections(newCount);
                ok &= check(oldCount==newCount&&oldSections==newSections,"unchanged ribbon shares Rust sections");
            }
            ok &= check(preparedImage(retained)==preparedImage(prepareGroup(next)),"incremental prepared geometry pixel equivalence");
            prepared=std::move(retained);previous=next;
        }
        // Recolor an unchanged uniform ribbon without rebuilding its
        // contour or changing its winding/overlap semantics.
        auto uniformGroup=prepareGroup(sequences(128,false),nullptr,{},true);
        preparedImage(uniformGroup);
        const auto &uniformGeometry=uniformGroup.primitives[2].ribbon;
        auto uniformReuse=canvas_ribbon::prepareTail(nullptr,0,&uniformGeometry,uniformGeometry.count(),true);
        ok &= check(uniformGeometry.nativeContour&&uniformReuse.nativeContour==uniformGeometry.nativeContour,
            "unchanged uniform ribbon retains native contour");
        uniformGroup.primitives[2].ribbon=std::move(uniformReuse);
        uniformGroup.primitives[2].ribbonColor=Qt::red;
        auto uniformReference=prepareGroup(sequences(128,false));
        uniformReference.primitives[2].ribbonColor=Qt::red;
        ok &= check(preparedImage(uniformGroup)==preparedImage(uniformReference),"recolored retained contour pixel equivalence");
        // Exercise cache invalidation, append-only reuse and undo using
        // actual plugin gestures, not just synthetic wire primitives.
        begin(sample({90,30},0.7,3));
        append(sample({120,35},0.7,4));
        finish();
        QImage appended(ink.size(),ink.format()); appended.fill(paper);
        { QPainter p(&appended); paint(&p); }
        ok &= check(m_cachedCount==2 && appended!=ink,"append cache update");
        // Small viewport means the 128px tile may cover most of the frame;
        // the reference remains exact even when the full fallback is chosen.
        undo();
        QImage undone(ink.size(),ink.format()); undone.fill(paper);
        { QPainter p(&undone); paint(&p); }
        ok &= check(m_cachedCount==1 && undone==ink,"undo invalidates cache");
        const auto originalView=m_view;
        m_reuseViews=false;m_viewCache.clear();m_reuseTiles=false;m_worldTiles.clear();m_tileAnchorValid=false;
        const auto panCount=m_panReuses;
        for(const QPointF delta:QList<QPointF>{{23,-11},{-17,19},{-8,-5},{0,0}}){
            ok &= navigate(originalView,{0,0},delta,1.);
            QImage shifted(ink.size(),ink.format());shifted.fill(paper);
            {QPainter p(&shifted);paint(&p);}
            m_reusePan=false;m_cache={};m_cachedCount=0;
            QImage full(ink.size(),ink.format());full.fill(paper);
            {QPainter p(&full);paint(&p);}
            m_reusePan=true;
            ok &= check(shifted==full,"integer pan strip repaint equals full redraw");
        }
        ok &= check(m_panReuses>panCount,"integer pan reused raster");
        const auto fractionalCount=m_panReuses;
        ok &= navigate(originalView,{0,0},{0.25,0.5},1.);
        repeat.fill(paper);{QPainter p(&repeat);paint(&p);}
        ok &= check(m_panReuses==fractionalCount,"fractional pan redraws");
        ok &= navigate(originalView,{0,0},{0,0},1.);
        m_reuseViews=true;m_viewCache.clear();m_reuseTiles=true;
        auto renderView=[&](double factor){
            ok &= navigate(originalView,{80,60},{80,60},factor);
            QImage result(ink.size(),ink.format());result.fill(paper);
            {QPainter p(&result);paint(&p);}return result;
        };
        const auto zoomA=renderView(1.25),zoomB=renderView(.8);
        const auto savedViews=m_viewReuses;
        ok &= check(renderView(1.25)==zoomA&&renderView(.8)==zoomB&&m_viewReuses>savedViews,"exact zoom view reuse");
        ok &= navigate(originalView,{0,0},{0,0},1.);
        if (!artifactDir.isEmpty()) {
            ok &= QDir().mkpath(artifactDir);
            ok &= seams.save(artifactDir+"/ribbon-seams.png");
            ok &= hidpi.save(artifactDir+"/ribbon-hidpi.png");
            ok &= ink.save(artifactDir+"/committed-ink.png");
            ok &= image.save(artifactDir+"/render-primitives.png");
        }
        return ok;
    }
    void paint(QPainter *p) override {
        p->save();
        p->setRenderHint(QPainter::Antialiasing);
        p->setRenderHint(QPainter::SmoothPixmapTransform);
        const auto previewView = m_preview.value("view").toObject();
        p->setWorldTransform(viewTransform(previewView.isEmpty() ? m_view : previewView), true);
        QSet<QString> hidden;
        for (const auto &id : m_preview.value("hidden_objects").toArray()) hidden.insert(key(id));
        const auto transforms = m_preview.value("object_transforms").toObject();
        // The preview protocol already identifies hidden and transformed
        // objects. Combine their bounds with the retained raster automatically.
        const bool stable = hidden.isEmpty() && transforms.isEmpty();
        const bool unionPreview=coveragePreview();
        const bool contactPreview=std::any_of(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return bool(g.contact);});
        const bool replacements=std::any_of(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return !g.replacement.isEmpty();});
        // A contact-only suffix on the last visible layer, with no union
        // coverage or edits, has exactly the committed append order.
        const bool appendContact=contactPreview&&stable&&!unionPreview&&!replacements&&!m_uniformCoverage&&
            !m_layerOrder.isEmpty()&&std::all_of(m_preparedPreview.begin(),m_preparedPreview.end(),[&](const auto &g){
                return !g.contact||g.layer==key(m_layerOrder.last());
            });
        if(unionPreview||replacements||contactPreview){
            // Match the committed renderer's transparent intermediate.
            // Drawing translucent fragments directly onto opaque paper
            // changes integer source-over rounding.
            const QSize size(p->device()->width(),p->device()->height());
            QImage intermediate(size,QImage::Format_ARGB32_Premultiplied);
            if(!intermediate.isNull()){
                intermediate.fill(Qt::transparent);
                QPainter backing(&intermediate);
                backing.setRenderHint(QPainter::Antialiasing);
                backing.setRenderHint(QPainter::SmoothPixmapTransform);
                backing.setWorldTransform(p->deviceTransform());
                if(appendContact&&drawCached(&backing)){
                    for(const auto &g:m_preparedPreview)if(g.contact)drawPreparedGroup(&backing,g);
                    ++m_cpuContactSceneReuses;
                }else drawCoverageScene(&backing,hidden,transforms,nullptr,true);
                backing.end();
                blitDevice(p,intermediate,QPoint(0,0));
            }else drawCoverageScene(p,hidden,transforms,nullptr,true);
        }
        else if (!(stable?drawCached(p):drawEdited(p,hidden,transforms))) {
            if(m_uniformCoverage)drawCoverageScene(p,hidden,transforms);
            else if(stable)drawOrderedCommitted(p);
            else{
            for (const auto &id : m_order) {
                const auto k = key(id);
                if (!hidden.contains(k)) drawCommitted(p,k,transforms.value(k).toArray());
            }
            }
        }
        if(!m_preview.value("replace_overlay").toBool()){
            if(m_numericScene||m_prepare){for(const auto &g:m_preparedOverlay)drawPreparedGroup(p,g);}
            else{for(const auto &g:m_overlay)drawGroup(p,g.toObject());}
        }
        for(const auto &g:m_preparedPreview){
            if(!g.replacement.isEmpty()||g.contact)continue; // contact already composed within its layer
            if(!unionPreview||!g.coverageCount)drawPreparedGroup(p,g);
            else{
                p->save();p->setWorldTransform(g.transform,true);
                for(size_t i=g.coverageCount;i<g.primitives.size();++i)paintPrepared(p,g.primitives[i]);
                p->restore();
            }
        }
        if (!m_drawing) for (const auto &g : m_hover.value("groups").toArray()) drawGroup(p, g.toObject());
        p->restore();
    }
signals:
    void toolsChanged();
    void toolChanged();
    void interactionChanged();
    void toolSettingsChanged();
    void parameterPreviewsReady(const QVariantList &results,bool valid);
    void errorChanged();
    void fingerDrawChanged();
    void bindingsChanged();
    void viewScaleChanged();
    void viewRotationChanged();
    void rotationEnabledChanged();
    void graphitePathChanged();
protected:
    QSGNode *updatePaintNode(QSGNode *old,UpdatePaintNodeData *data) override{
        if(!m_hybrid)return QQuickPaintedItem::updatePaintNode(old,data);
        return updateHybridScene(old);
    }
    void geometryChange(const QRectF &now,const QRectF &old) override {
        QQuickPaintedItem::geometryChange(now,old);
        if(now.size()!=old.size()&&m_open)QTimer::singleShot(0,this,[this]{reload();});
    }
    void inputPrecision(double factor){
        if(m_precision==factor||!m_open)return;
        if(canvas_input_precision(factor)){m_precision=factor;reload();}
    }
    void mousePressEvent(QMouseEvent *e) override {
        if (!m_open || m_drawing || m_navigating || e->source()!=Qt::MouseEventNotSynthesized) { e->ignore(); return; }
        inputPrecision(1.);
        forceActiveFocus();
        m_input.mouse(e);
        const auto route=routeInput();
        const auto hold=route.value("hold").toArray();
        const QString button=mouseSignal(e->button());
        if (e->button()!=Qt::LeftButton && !hold.contains(button)) { if(e->button()==Qt::RightButton && showContext(e->position()))e->accept();else e->ignore(); return; }
        m_mouseButton=e->button();
        m_pointerDeviceId=e->pointingDevice()->systemId();
        begin(pointerSample(e->position(),1,e->timestamp()),route.value("tool").toString(m_tool),route.value("hold_input").toObject());
        e->accept();
    }
    void mouseMoveEvent(QMouseEvent *e) override {
        if (e->source()!=Qt::MouseEventNotSynthesized || m_navigating || (m_drawing && (m_tablet || m_touchDrawing || e->pointingDevice()->systemId()!=m_pointerDeviceId))) { e->ignore(); return; }
        m_input.mouse(e); routeInput();
        if (m_drawing && !m_tablet && !m_touchDrawing && m_mouseButton!=Qt::NoButton) { append(pointerSample(e->position(), 1, e->timestamp())); e->accept(); }
        else e->ignore();
    }
    void mouseReleaseEvent(QMouseEvent *e) override {
        if (e->source()!=Qt::MouseEventNotSynthesized || m_navigating || (m_drawing && (m_tablet || m_touchDrawing || e->pointingDevice()->systemId()!=m_pointerDeviceId))) { e->ignore(); return; }
        m_input.mouse(e); routeInput();
        if (m_drawing && !m_tablet && !m_touchDrawing && m_mouseButton!=Qt::NoButton && e->button()==m_mouseButton) { append(pointerSample(e->position(),1,e->timestamp())); finish(); e->accept(); }
        else e->ignore();
    }
    void mouseUngrabEvent() override { if (m_mouseButton!=Qt::NoButton) cancel(); }
    void hoverMoveEvent(QHoverEvent *e) override {
        if(m_drawing || m_navigating) return;
        inputPrecision(1.);
        m_penHoverValid=false;
        m_input.mouseHover(e->modifiers());
        hover(e->position(),routeInput().value("tool").toString(m_tool));
    }
    void keyPressEvent(QKeyEvent *e) override {
        if (!m_open) { e->ignore(); return; }
        if(e->key()==Qt::Key_E&&e->modifiers()==Qt::NoModifier&&m_penHoverValid&&!m_drawing&&!m_navigating){
            if(e->isAutoRepeat()||requestRadial(m_penHoverPosition)){e->accept();return;}
        }
        const auto signal=e->isAutoRepeat()?InputAdapter::signalForKey(e->key()):m_input.keyboard(e,true);
        const auto route=routeInput();
        e->setAccepted(route.value("consumed_signals").toArray().contains(QJsonValue(signal)));
    }
    void keyReleaseEvent(QKeyEvent *e) override {
        if (!e->isAutoRepeat()) m_input.keyboard(e,false);
        routeInput(); e->ignore();
    }
    void focusOutEvent(QFocusEvent *e) override {
        cancel(); m_input.reset(); QQuickPaintedItem::focusOutEvent(e);
    }
    void hoverLeaveEvent(QHoverEvent *) override {
        m_penHoverValid=false;
        canvas_damage::FrameDamage damage;transientDamage(damage,m_hover);
        m_hover={};presentDamage(damage);
    }
    void touchEvent(QTouchEvent *e) override {
        e->accept();
        QList<QPointF> points;
        QPointF release;
        QJsonArray contacts;
        for(const auto &point:e->points()){
            const bool released=point.state()==QEventPoint::State::Released;
            if(!released) points.append(point.position());
            else release=point.position();
            contacts.append(QJsonObject{{"id",point.id()},{"x",point.position().x()},{"y",point.position().y()},{"released",released}});
        }
        handleTouch(e->type(),points,release,e->timestamp(),e->modifiers(),contacts);
    }
    // The Qt event adapter owns contact extraction; the same normalized
    // frame can be replayed without requiring a physical touchscreen.
    void handleTouch(QEvent::Type phase,const QList<QPointF> &points,QPointF release,
                     quint64 timestamp,Qt::KeyboardModifiers modifiers,const QJsonArray &nativeContacts={}) {
        const bool terminal=phase==QEvent::TouchEnd || phase==QEvent::TouchCancel;
        m_touchContacts=!terminal;
        if(phase==QEvent::TouchBegin)m_touchBlocked=false;
        // A contact sequence ignored while another device owns the canvas
        // must stay ignored until every finger has lifted.
        if(m_tablet || (m_drawing && !m_touchDrawing))m_touchBlocked=true;
        if(m_touchBlocked || !m_open){
            m_input.touchTap(3,timestamp,{});
            if(terminal)m_touchBlocked=false;
            return;
        }
        // Real events retain Qt's stable contact IDs, including releases.
        // Synthetic single-contact/navigation smoke frames use index IDs.
        QJsonArray contacts=nativeContacts;
        if(contacts.isEmpty()){
            for(int i=0;i<points.size();++i)
                contacts.append(QJsonObject{{"id",i},{"x",points[i].x()},{"y",points[i].y()},{"released",false}});
            if(phase==QEvent::TouchEnd)
                contacts.append(QJsonObject{{"id",0},{"x",release.x()},{"y",release.y()},{"released",true}});
        }
        const int tap=m_input.touchTap(phase==QEvent::TouchBegin?0:phase==QEvent::TouchEnd?2:phase==QEvent::TouchCancel?3:1,timestamp,contacts);
        if(terminal || points.size()>1)m_hold.stop();
        if(tap>=2 && phase==QEvent::TouchEnd){
            if(m_touchDrawing)cancel();
            m_navigating=false;m_navCount=0;
            m_input.touchCommand(tap,modifiers);routeInput();
            m_input.touch(modifiers);routeInput(); // pulse release
            return;
        }
        if(points.size()==1 && QLineF(points.first(),m_holdOrigin).length()>8){m_holdMoved=true;m_hold.stop();}
        if (phase==QEvent::TouchCancel) { if(m_touchDrawing)cancel();m_navigating=false;m_navCount=0;return; }
        if (m_drawing && !m_touchDrawing) return;
        if (m_touchDrawing) {
            if (phase==QEvent::TouchEnd && points.isEmpty()) {append(pointerSample(release,1,timestamp));finish();return;}
            if (points.size()!=1) cancel();
            else {append(pointerSample(points.first(),1,timestamp));return;}
        }
        if (phase==QEvent::TouchBegin && points.size()==1) {
            inputPrecision(1.5);
            forceActiveFocus();m_input.touch(modifiers);
            const auto route=routeInput();
            const auto tool=route.value("tool").toString(m_tool);
            m_holdOrigin=points.first();m_holdMoved=false;
            m_hold.start();
            if(fingerGesture(tool,points.first())){
                m_touchDrawing=true;
                begin(pointerSample(points.first(),1,timestamp),tool,route.value("hold_input").toObject());
                return;
            }
        }
        if(points.isEmpty()||points.size()>2){m_navigating=false;m_navCount=0;return;}
        const int count=int(points.size());
        const QPointF center=count==1?points.first():(points[0]+points[1])/2;
        const double span=count==1?1.:QLineF(points[0],points[1]).length();
        // Sort by stable contact identity, never by event list order.
        QList<qint64> ids;
        QPointF first,second;
        if(count==2){
            for(const auto &value:contacts){
                const auto c=value.toObject();
                if(c.value("released").toBool())continue;
                const auto id=c.value("id").toInteger();
                const QPointF at(c.value("x").toDouble(),c.value("y").toDouble());
                if(ids.isEmpty()){ids.append(id);first=at;}
                else if(id<ids.first()){ids.prepend(id);second=first;first=at;}
                else{ids.append(id);second=at;}
            }
            if(ids.size()!=2||ids[0]==ids[1]||span<1.){m_navCount=0;return;}
        }
        const double angle=count==2?std::atan2(second.y()-first.y(),second.x()-first.x()):0.;
        if(!m_navigating||m_navCount!=count||m_navIds!=ids){
            m_navigating=true;m_navCount=count;m_navCenter=center;m_navSpan=span;m_navBase=m_view;
            m_navIds=ids;m_navAngle=angle;m_navRotationAcquired=false;
            return;
        }
        // The small angular dead zone prevents incidental twist while
        // pinching. After acquisition, angle is continuous to the anchor.
        constexpr double pi=3.14159265358979323846;
        double rotation=count==2&&m_rotationEnabled?std::remainder(angle-m_navAngle,2.*pi):0.;
        if(std::abs(rotation)>=5.*pi/180.)m_navRotationAcquired=true;
        if(!m_navRotationAcquired)rotation=0.;
        // Small stationary movements must not pan/zoom before a tap
        // resolves. Once disqualified, use the original navigation anchor.
        if(tap!=1)navigate(m_navBase,m_navCenter,center,span/m_navSpan,true,rotation);
    }
    void touchUngrabEvent() override { if (m_touchDrawing) cancel(); m_input.touchTap(3,0,{});m_navigating = false; m_touchContacts=false; m_touchBlocked=false; }
    bool navigate(const QJsonObject &base,QPointF from,QPointF to,double factor,bool interactive=false,double rotation=0.){
        const auto previousView=viewTransform(m_view);
        m_prefetchIdle.stop();m_prefetchRequested=false;
        if(!canvas_navigate(json(base).constData(),from.x(),from.y(),to.x(),to.y(),factor,rotation))return false;
        reload();
        if(interactive&&m_hybrid){
            m_rasterInteractive=true;
            const auto nextView=viewTransform(m_view);
            const bool linearChanged=!canvas_detail::sameCameraLinear(previousView,nextView);
            if(!linearChanged){
                const QPointF delta(nextView.dx()-previousView.dx(),nextView.dy()-previousView.dy());
                if(!delta.isNull())m_prefetchDelta=delta;
            }else m_prefetchDelta={};
            m_zoomPreview=m_zoomPreview||linearChanged;
            m_zoomSettle.start();
        }else{
            m_rasterInteractive=false;m_zoomPreview=false;m_zoomSettle.stop();m_prefetchDelta={};
        }
        // Coalesce pan/zoom updates rather than writing on every input event.
        if(!m_viewPreference.isEmpty())m_save.start();
        return true;
    }
    void wheelEvent(QWheelEvent *e) override {
        if (m_drawing || m_navigating || !m_open) { e->ignore(); return; }
        const auto pixels=e->pixelDelta();
        const auto pivot=e->position();
        if(!pixels.isNull() && !(e->modifiers()&Qt::ControlModifier))
            navigate(m_view,pivot,pivot+QPointF(pixels),1.,true);
        else {
            const double delta=pixels.isNull()?e->angleDelta().y():pixels.y()*3.;
            navigate(m_view,pivot,pivot,std::pow(1.0015,delta),true);
        }
        e->accept();
    }
    bool handleNativeGesture(Qt::NativeGestureType kind,QPointF pivot,double value,QPointF delta) {
        if(!m_open||m_drawing||m_navigating)return false;
        if(kind==Qt::BeginNativeGesture||kind==Qt::EndNativeGesture)return true;
        if(kind==Qt::ZoomNativeGesture)return navigate(m_view,pivot,pivot,1+value,true);
        if(kind==Qt::PanNativeGesture)return navigate(m_view,pivot,pivot+delta,1.,true);
        if(kind==Qt::RotateNativeGesture)return !m_rotationEnabled||navigate(m_view,pivot,pivot,1.,true,value*3.14159265358979323846/180.);
        return false;
    }
    bool eventFilter(QObject *watched, QEvent *event) override {
        if (watched != m_window.data()) return false;
        // A barrel-only hover activation owns its release, including while
        // the popup temporarily disables the drawing surface.
        if(event->type()==QEvent::TabletPress||event->type()==QEvent::TabletMove||event->type()==QEvent::TabletRelease){
            auto *tablet=static_cast<QTabletEvent*>(event);
            if(m_radialButtonLatched&&!(tablet->buttons()&Qt::LeftButton)){
                if(!(tablet->buttons()&Qt::RightButton))m_radialButtonLatched=false;
                tablet->accept();return true;
            }
        }
        if (!isEnabled()) { if (m_drawing) cancel(); return false; }
        if (event->type() == QEvent::WindowDeactivate) { cancel(); m_input.reset(); m_uiTabletDevice.reset(); m_radialButtonLatched=false;m_penHoverValid=false;return false; }
        if(event->type()==QEvent::NativeGesture) {
            auto *e=static_cast<QNativeGestureEvent *>(event);
            const auto pos=mapFromScene(e->position());
            if(!m_open||m_drawing||!contains(pos)||overInputExclusion(e->position()))return false;
            if(handleNativeGesture(e->gestureType(),pos,e->value(),e->delta())){
                e->accept();return true;
            }
            return false;
        }
        if (event->type() != QEvent::TabletPress && event->type() != QEvent::TabletMove && event->type() != QEvent::TabletRelease) return false;
        auto *e = static_cast<QTabletEvent *>(event);
        const QPointF pos = mapFromScene(e->position());
        const auto device=e->pointingDevice()->systemId();
        const bool tip=bool(e->buttons()&Qt::LeftButton);
        if(!m_drawing&&!m_navigating&&!m_tablet&&!tip&&e->pressure()<=0.
           &&e->pointingDevice()->pointerType()==QPointingDevice::PointerType::Pen
           &&contains(pos)&&!overInputExclusion(e->position())){
            m_penHoverPosition=pos;m_penHoverValid=true;
            if((e->buttons()&Qt::RightButton)&&requestRadial(pos)){
                m_radialButtonLatched=true;e->accept();return true;
            }
        }
        // Ownership is latched at contact-down. Let Qt deliver or synthesize
        // the entire UI tablet sequence, even across a newly opened rail or
        // outside the original chrome bounds. Never reinterpret it as ink.
        if(event->type()==QEvent::TabletPress && !m_tablet &&
            overInputExclusion(e->position())){
            m_uiTabletDevice=device;
            return false;
        }
        if(m_uiTabletDevice && *m_uiTabletDevice==device){
            if(event->type()==QEvent::TabletRelease)m_uiTabletDevice.reset();
            return false;
        }
        if (!m_open || (!m_tablet && (!contains(pos)||overInputExclusion(e->position())))) return false;
        if(m_drawing && !m_touchDrawing && (!m_tablet || e->pointingDevice()->systemId()!=m_pointerDeviceId)){
            e->accept();return true;
        }
        auto s=pointerSample(pos,e->pressure(),e->timestamp());
        canvas_detail::tabletTilt(*e,s);
        if (event->type() == QEvent::TabletPress) {
            m_penHoverValid=false;
            if (m_touchContacts)m_touchBlocked=true;
            if (m_touchDrawing) cancel();
            if (m_drawing) {e->accept();return true;}
            inputPrecision(1.);
            forceActiveFocus(); m_input.pen(e);
            const auto route=routeInput();
            m_navigating = false;
            m_tablet = true;
            m_pointerDeviceId=e->pointingDevice()->systemId();
            begin(s,route.value("tool").toString(m_tool),route.value("hold_input").toObject());
        } else if (m_tablet && m_drawing) {
            m_input.pen(e); routeInput();
            if(m_drawing) {
                // A zero-pressure release is no longer a contact sample. It
                // may carry a hover position outside the last ink point.
                if(event->type()!=QEvent::TabletRelease||s.pressure>0.)append(s);
                if (event->type() == QEvent::TabletRelease) finish();
            }
        } else if (event->type() == QEvent::TabletMove && !m_drawing && !m_navigating) { inputPrecision(1.); m_input.pen(e); hover(pos,routeInput().value("tool").toString(m_tool),&s); }
        else return false;
        e->accept();
        return true;
    }
private:
    bool overInputExclusion(QPointF scene) const {
        const auto hit=[scene](const QPointer<QQuickItem> &item){
            return item&&item->isVisible()&&item->contains(item->mapFromScene(scene));
        };
        return hit(m_inputExclusion)||hit(m_secondaryInputExclusion)||hit(m_auxiliaryInputExclusion);
    }
    bool smokeFailure(const char *stage,const QString &detail) { std::fprintf(stderr,"Canvas smoke failed: %s %s\n",stage,qPrintable(detail)); return false; }
    static QString mouseSignal(Qt::MouseButton button) {
        switch(button) {
            case Qt::LeftButton:return "mouse.left"; case Qt::MiddleButton:return "mouse.middle";
            case Qt::RightButton:return "mouse.right"; case Qt::BackButton:return "mouse.back";
            case Qt::ForwardButton:return "mouse.forward"; default:return {};
        }
    }
    bool installBindings(const QJsonArray &profile) {
        for(const auto &value:profile){
            const auto b=value.toObject();
            if(b.value("mode").toString()!="action"&&!isGesture(b.value("target").toString()))
                return fail("Input binding refers to an unavailable gesture");
        }
        if(!m_input.configure(profile)) return fail("Invalid or duplicate input binding");
        m_profile=profile; emit bindingsChanged(); return true;
    }
    QJsonObject routeInput() {
        const auto result=m_input.route(m_tool,m_drawing||m_navigating);
        for(const auto &value:result.value("effects").toArray()){
            const auto effect=value.toObject(); const auto target=effect.value("target").toString();
            if(effect.value("kind").toString()=="select") { if(isGesture(target)) setTool(target); continue; }
            if(target=="app.undo") undo();
            else if(target=="app.redo") redo();
            else if(target=="app.save") save();
            else if(target=="app.confirm"||target=="app.cancel") {
                const bool canceling=target=="app.cancel";
                if(m_drawing||m_navigating) { if(canceling) cancel(); }
                else {
                    const auto input=m_interaction.value(canceling?"cancel":"confirm");
                    if(input.isValid()&&!input.isNull()) action(m_tool,input);
                    else if(canceling && effect.value("input").isObject()) {
                        const auto fallback=effect.value("input").toObject();
                        if(fallback.contains("target")) action(fallback.value("target").toString(),fallback.value("input").toVariant());
                    }
                }
            } else action(target,effect.value("input").toVariant());
        }
        return result;
    }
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
        if(width()>0.&&height()>0.)canvas_screen_extent(width(),height());
        using Packet=std::unique_ptr<CanvasGeometryPacket,decltype(&canvas_geometry_free)>;
        // Reference mode is reserved for the comparison fixtures. Normal
        // operation retains native geometry, not a second JSON vertex copy.
        const bool typed=m_numericScene;
        Packet packet(typed?canvas_scene_geometry(m_tool.toUtf8().constData(),reset,m_compactScene):nullptr,canvas_geometry_free);
        QJsonObject scene;
        if(typed){
            if(packet){
                const auto *meta=canvas_geometry_metadata(packet.get());
                if(meta)scene=QJsonDocument::fromJson(QByteArray::fromRawData(meta,qsizetype(std::strlen(meta)))).object();
            }
        }else scene=object(m_compactScene?canvas_scene_delta(m_tool.toUtf8().constData(),reset):canvas_scene_update(m_tool.toUtf8().constData(),reset));
        // Validate every group before mutating frontend state. A failed
        // delta must be recovered from the authoritative Rust snapshot.
        const auto groups=scene.value("groups").toArray();
        std::vector<PreparedGroup> incoming;
        incoming.reserve(size_t(groups.size()));
        bool valid=scene.value("groups").isArray();
        if(valid)for(const auto &value:groups){
            PreparedGroup prepared;
            if(typed){
                if(!prepareTypedGroup(value.toObject(),nullptr,canvas_geometry_data(packet.get()),canvas_geometry_count(packet.get()),prepared,false)){valid=false;break;}
            }else prepared=prepareGroup(value.toObject());
            incoming.push_back(std::move(prepared));
        }
        if(!valid){
            if(!reset){reload(true);return;}
            fail("Scene update failed");return;
        }
        const auto nextOrder = scene.contains("order")?scene.value("order").toArray():m_order;
        // Saved raster views are only valid for the same committed scene.
        // Overlay/settings/viewport updates never invalidate them.
        bool sceneChanged=reset||nextOrder!=m_order;
        for(const auto &value:scene.value("groups").toArray()){
            if(!value.toObject().value("object").isNull()){sceneChanged=true;break;}
        }
        if(sceneChanged){m_viewCache.clear();++m_hybridSerial;}
        // Append-only scene deltas can extend the existing raster. Any
        // reordering, deletion or change to an existing object invalidates it.
        bool appendOnly = !reset && nextOrder.size() >= m_order.size();
        // On unchanged order there is no prefix scan. Existing-group
        // membership is already represented by the retained group map.
        if(appendOnly && nextOrder!=m_order) {
            for(qsizetype i=0;i<m_order.size();++i) {
                if(m_order.at(i)!=nextOrder.at(i)){appendOnly=false;break;}
            }
        }
        if(appendOnly) for(const auto &value:scene.value("groups").toArray()) {
            const auto id=value.toObject().value("object");
            if(!id.isNull() && m_preparedGroups.contains(key(id))) {appendOnly=false;break;}
        }
        // Derive damage from the old and new retained scene. A relative
        // stacking change of surviving objects is deliberately conservative.
        // An append-only update still uses the cheaper append painter.
        // Coverage paths participate in a layer-wide union, but an
        // ordinary pen edit on a highlighted page does not change that
        // union. Only invalidate all tiles when coverage itself changes.
        bool coverageChange=false;
        if(sceneChanged){
            const QSet<QString> nextIds=[&]{QSet<QString> result;for(const auto &id:nextOrder)result.insert(key(id));return result;}();
            for(const auto &id:m_order){
                const auto k=key(id);const auto old=m_preparedGroups.constFind(k);
                if(old!=m_preparedGroups.cend()&&old->coverageCount&&!nextIds.contains(k)){coverageChange=true;break;}
            }
            for(qsizetype i=0;!coverageChange&&i<groups.size();++i){
                const auto id=groups.at(i).toObject().value("object");
                if(id.isNull())continue;
                const auto old=m_preparedGroups.constFind(key(id));
                coverageChange=incoming[size_t(i)].coverageCount||(old!=m_preparedGroups.cend()&&old->coverageCount);
            }
            // Even a plain appended mark belongs underneath the layer's
            // highlighter union, so the simple append painter is unsafe.
            if(m_uniformCoverage||coverageChange)appendOnly=false;
        }
        bool repair=!coverageChange&&!appendOnly&&!reset&&m_repairCommitted&&!m_cache.isNull()&&m_cachedCount==m_order.size();
        QRegion damage;
        QSet<QString> changedIds;
        // Classify once for both the active viewport and offscreen tiles.
        // Relative stacking changes conservatively invalidate all retained
        // pixels; insertion, deletion and replacement share local bounds.
        bool preserveTiles=!coverageChange&&sceneChanged&&!reset&&m_tileAnchorValid&&m_worldTiles.bytes()>0;
        std::vector<canvas_tiles::Damage> tileDamage;
        QSet<QString> newIds;
        if(repair||preserveTiles){
            QSet<QString> oldIds;
            for(const auto &v:m_order)oldIds.insert(key(v));
            for(const auto &v:nextOrder)newIds.insert(key(v));
            QJsonArray oldCommon,newCommon;
            for(const auto &v:m_order)if(newIds.contains(key(v)))oldCommon.append(v);else changedIds.insert(key(v));
            for(const auto &v:nextOrder)if(oldIds.contains(key(v)))newCommon.append(v);else changedIds.insert(key(v));
            const bool orderStable=oldCommon==newCommon;
            repair=repair&&orderStable;preserveTiles=preserveTiles&&orderStable;
            for(const auto &value:scene.value("groups").toArray()){
                const auto id=value.toObject().value("object");
                if(!id.isNull())changedIds.insert(key(id));
            }
            for(const auto &id:changedIds){
                if(!oldIds.contains(id))continue;
                if(repair&&!addCommittedDamage(id,damage))repair=false;
                if(preserveTiles&&!addTileDamage(id,tileDamage))preserveTiles=false;
            }
        }
        if (!appendOnly&&!repair) {
            m_cache={}; m_cachedCount=0;
        }
        if (reset) {m_groups.clear();m_preparedGroups.clear();}
        const auto previousOrder=m_order;
        m_order = nextOrder;
        if(scene.contains("layer_order"))m_layerOrder=scene.value("layer_order").toArray();
        const auto liveIds=scene.contains("live_ids")?scene.value("live_ids").toArray():m_liveIds;
        if(reset || liveIds!=m_liveIds){
            QSet<QString> live;
            for(const auto &id:liveIds)live.insert(key(id));
            for(auto it=m_preparedGroups.begin();it!=m_preparedGroups.end();){
                if(!live.contains(it.key())){m_groups.remove(it.key());it=m_preparedGroups.erase(it);}else ++it;
            }
            m_liveIds=liveIds;
        }
        m_overlay={};m_preparedOverlay.clear();
        for(qsizetype i=0;i<groups.size();++i){
            const auto group=groups.at(i).toObject();
            if(group.value("object").isNull()){
                if(!typed)m_overlay.append(group);
                m_preparedOverlay.push_back(std::move(incoming[size_t(i)]));
            }else{
                const auto id=key(group.value("object"));
                if(!typed)m_groups.insert(id,group);
                else m_groups.remove(id);
                incoming[size_t(i)].generation=++m_hybridGroupGeneration;
                m_preparedGroups.insert(id,std::move(incoming[size_t(i)]));
            }
        }
        if(sceneChanged){
            m_uniformCoverage=coverageDocument();
            // The GUI thread owns index mutation. Qt's scene sync runs
            // while that thread is blocked, so the renderer sees one snapshot.
            updateSceneBounds(previousOrder,groups,reset);
        }
        if(repair||preserveTiles){
            for(const auto &id:changedIds){
                if(!newIds.contains(id))continue;
                if(repair&&!addCommittedDamage(id,damage))repair=false;
                if(preserveTiles&&!addTileDamage(id,tileDamage))preserveTiles=false;
            }
        }
        if(sceneChanged){
            if(preserveTiles)m_worldTileInvalidations+=m_worldTiles.invalidate(tileDamage);
            else{m_worldTiles.clear();m_tileAnchorValid=false;}
        }
        if(repair){
            const auto area=damage.boundingRect();
            if(qint64(area.width())*area.height()>qint64(m_cache.width())*m_cache.height()/2)repair=false;
            if(repair){
                repaintCommittedDamage(damage);
                m_cachedCount=m_order.size();
                ++m_committedRepairs;
            }else{m_cache={};m_cachedCount=0;}
        }
        const double oldScale=viewScale(),oldRotation=viewRotation();
        m_view = scene.value("view").toObject();
        if(viewScale()!=oldScale)emit viewScaleChanged();
        if(viewRotation()!=oldRotation)emit viewRotationChanged();
        const auto interaction=scene.value("interaction").toObject().toVariantMap();
        if(interaction!=m_interaction){m_interaction=interaction;emit interactionChanged();}
        const auto requested = scene.value("requested_tool").toString();
        if (!requested.isEmpty() && isGesture(requested) && requested != m_tool) { m_tool = requested; emit toolChanged(); }
        m_hover = {};
        update();
    }
    void begin(const QJsonObject &s,const QString &resolved={}){begin(typedSample(s),resolved);}
    void begin(const CanvasPointerSample &s,const QString &resolved={},const QJsonObject &invocation={}){
        const auto tool=isGesture(resolved)?resolved:m_tool;
        if (tool.isEmpty()) return;
        const auto wire=invocation.isEmpty()?QByteArray("null"):json(invocation);
        if(!canvas_gesture_invocation(tool.toUtf8().constData(),wire.constData())){
            fail("Invalid gesture invocation");return;
        }
        m_gestureInvocation=invocation;
        m_zoomPreview=false;m_rasterInteractive=false;m_zoomSettle.stop();
        m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
        m_gestureTool = tool;
        m_drawing = true;
        m_samples.clear();
        m_preview = {};m_preparedPreview.clear();
        // The hover disappears when a gesture starts, even before the
        // first preview arrives. Include its old pixels in the update.
        canvas_damage::FrameDamage damage;transientDamage(damage,m_hover);
        m_hover = {};presentDamage(damage);
        ++m_epoch;
        m_sent = 0;
        append(s);
    }
    void append(const QJsonObject &s){append(typedSample(s));}
    void append(const CanvasPointerSample &s){
        // Retain every delivered sample; never silently truncate a gesture.
        m_samples.push_back(s);
        if (!m_frame.isActive()) m_frame.start();
    }
    // Reconstruct the ordinary scene before rendering. Sequence patches
    // are an opaque transport detail, not a second graphics representation.
    static bool expandPreview(QJsonObject &packet,const QJsonObject &prior){
        if(!packet.contains("groups"))return false;
        auto groups=packet.value("groups").toArray();
        const auto oldGroups=prior.value("groups").toArray();
        for(qsizetype gi=0;gi<groups.size();++gi){
            auto group=groups.at(gi).toObject();
            auto paths=group.value("paths").toArray();
            const auto oldPaths=gi<oldGroups.size()?oldGroups.at(gi).toObject().value("paths").toArray():QJsonArray{};
            for(qsizetype pi=0;pi<paths.size();++pi){
                auto path=paths.at(pi).toObject();
                if(!path.contains("sequence_patch"))continue;
                if(pi>=oldPaths.size())return false;
                const auto patch=path.take("sequence_patch").toObject();
                const auto field=patch.value("field").toString();
                if(field!="commands"&&field!="ribbon"&&field!="points")return false;
                auto values=oldPaths.at(pi).toObject().value(field).toArray();
                const auto base=patch.value("base_len").toInteger(-1),keep=patch.value("keep").toInteger(-1);
                if(base!=values.size()||keep<0||keep>base||!patch.value("tail").isArray())return false;
                while(values.size()>keep)values.removeLast();
                for(const auto &v:patch.value("tail").toArray())values.append(v);
                path.insert(field,values);paths.replace(pi,path);
            }
            group.insert("paths",paths);groups.replace(gi,group);
        }
        packet.insert("groups",groups);return true;
    }
    // QQuickPaintedItem accepts logical dirty rectangles on every Qt
    // backend. The existing renderer remains the coverage authority.
    void transientDamage(canvas_damage::FrameDamage &damage,const QJsonObject &packet)const{
        const auto view=packet.value("view").toObject();
        if((!view.isEmpty()&&view!=m_view)||packet.value("replace_overlay").toBool()
            ||!packet.value("hidden_objects").toArray().isEmpty()||!packet.value("object_transforms").toObject().isEmpty()){
            damage.invalidate();return;
        }
        for(const auto &value:packet.value("groups").toArray()){
            const auto group=value.toObject();
            // Analytic contacts carry no portable paths. Their cumulative
            // bounds cover both the retained prefix and the mutable tail.
            // Include the old AND new packet in the same damage protocol.
            if(group.value("paths").toArray().isEmpty()&&!group.contains("contacts"))continue;
            const auto bounds=group.value("bounds").toArray();
            if(bounds.size()!=4){damage.invalidate();return;}
            const auto transform=canvas_detail::decodeTransform(group.value("transform").toArray())*viewTransform(m_view);
            if(!transform.isAffine()){damage.invalidate();return;}
            const auto mapped=transform.mapRect(QRectF(QPointF(bounds.at(0).toDouble(),bounds.at(1).toDouble()),QPointF(bounds.at(2).toDouble(),bounds.at(3).toDouble())));
            damage.add({mapped.left(),mapped.top(),mapped.right(),mapped.bottom()});
        }
    }
    void presentDamage(const canvas_damage::FrameDamage &damage){
        if(m_hybrid||!m_partialFrames){update();return;}
        const auto rect=damage.pixels(width(),height());
        if(rect.full){update();return;}
        if(rect.width>0&&rect.height>0){
            ++m_partialFrameUpdates;
            m_partialFramePixels+=quint64(rect.width)*quint64(rect.height);
            update(QRect(rect.x,rect.y,rect.width,rect.height));
        }
    }
    static QString nativeGestureError(const QString &stage,const QString &fallback){
        auto *raw=canvas_take_error();
        if(!raw)return stage+": "+fallback;
        const auto detail=QString::fromUtf8(raw);
        canvas_free_string(raw);
        return stage+": "+detail;
    }
    void preview() {
        if (!m_drawing || (m_sent==m_samples.size() && m_preview.contains("groups"))) return;
        canvas_damage::FrameDamage damage;
        transientDamage(damage,m_preview);
        const size_t start=size_t(m_sent),count=m_samples.size()-start;
        const auto *tail=count?m_samples.data()+start:nullptr;
        using Packet=std::unique_ptr<CanvasGeometryPacket,decltype(&canvas_geometry_free)>;
        Packet packet(canvas_preview_geometry(m_gestureTool.toUtf8().constData(),tail,count,m_epoch,start),canvas_geometry_free);
        QJsonObject next;
        if(packet){
            const auto *meta=canvas_geometry_metadata(packet.get());
            if(meta)next=QJsonDocument::fromJson(QByteArray::fromRawData(meta,qsizetype(std::strlen(meta)))).object();
        }
        if(!packet||!prepareTypedPreview(next,canvas_geometry_data(packet.get()),canvas_geometry_count(packet.get()),m_sent!=0)){
            // The previous prepared packet is immutable until a complete
            // replacement succeeds. Keep it visible and retry from zero.
            m_sent=0;
            fail(nativeGestureError("Preview failed",packet?"invalid native geometry packet":"no native preview packet"));
        }else{
            m_preview=next;m_sent=m_samples.size();
            if(m_gestureTool=="phenix.ink.pencil"){
                const bool shader=std::any_of(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return g.contact&&!g.contact->meshes.empty();});
                updateGraphitePath(shader?(m_hybrid?"GPU contact shader — automatic accumulation":"CPU analytic contact tiles"):"Portable brush evaluation");
            }
        }
        transientDamage(damage,m_preview);
        presentDamage(damage);
    }
    QHash<QString,QVariantMap> m_pendingParameters;
    void finish() {
        m_frame.stop();
        const auto pending=std::exchange(m_pendingParameters,{});
        const bool ok=canvas_commit_samples(m_gestureTool.toUtf8().constData(),m_samples.data(),m_samples.size());
        const auto error=ok?QString():nativeGestureError("Gesture failed","native commit returned false");
        cancel();
        if (ok) changed(); else fail(error);
        for(auto tool=pending.cbegin();tool!=pending.cend();++tool)
            for(auto parameter=tool.value().cbegin();parameter!=tool.value().cend();++parameter)
                setParameter(tool.key(),parameter.key(),parameter.value());
    }
    void cancel() {
        if(m_open)canvas_gesture_invocation(nullptr,nullptr);
        m_gestureInvocation={};
        m_pendingParameters.clear();
        m_frame.stop(); m_hold.stop(); m_navCount=0; m_drawing = false; m_tablet = false; m_navigating = false; m_touchDrawing = false; m_mouseButton=Qt::NoButton;
        m_samples.clear(); m_preview = {};m_preparedPreview.clear();m_cpuContactPrefixTiles.clear(); m_hover = {}; update();
    }
    void hover(QPointF pos,const QString &resolved={},const CanvasPointerSample *sample=nullptr) {
        if (m_open && !m_drawing && !m_tool.isEmpty()) {
            const auto tool=isGesture(resolved)?resolved:m_tool;
            canvas_damage::FrameDamage damage;
            transientDamage(damage,m_hover);
            m_hover = object(sample?canvas_hover_sample(tool.toUtf8().constData(),sample):canvas_hover(tool.toUtf8().constData(),pos.x(),pos.y()));
            transientDamage(damage,m_hover);
            presentDamage(damage);
        }
    }
    // A pure integer device-pixel translation can preserve the committed
    // coverage field exactly. Scroll in-place, then paint only exposed strips
    // in original object order. Fractional translation/zoom falls back to a
    // full redraw; no resampling or stale scaled pixels.
    // Keep fixed-size physical-pixel tiles in the retained viewport raster.
    // Both old and new extents enter the same dirty region; unknown bounds
    // force a full redraw rather than risking missing pixels.
    bool committedBounds(const QString &id,const QTransform &device,QRectF &b)const{
        const auto it=m_preparedGroups.constFind(id);
        if(it==m_preparedGroups.cend()||!it->hasBounds||!device.isAffine()||!it->transform.isAffine())return false;
        b=(it->transform*device).mapRect(it->bounds).adjusted(-2,-2,2,2);
        return std::isfinite(b.left())&&std::isfinite(b.top())&&std::isfinite(b.right())&&std::isfinite(b.bottom());
    }
    bool addTileDamage(const QString &id,std::vector<canvas_tiles::Damage> &damage)const{
        QRectF b;
        if(!committedBounds(id,m_tileAnchor,b))return false;
        damage.push_back({b.left(),b.top(),b.right(),b.bottom()});
        return true;
    }
    bool addCommittedDamage(const QString &id,QRegion &damage)const{
        QRectF b;
        if(!committedBounds(id,m_cacheTransform,b))return false;
        const QRect viewport(QPoint(0,0),m_cache.size());
        const auto clipped=b.intersected(QRectF(viewport)).toAlignedRect().intersected(viewport);
        if(clipped.isEmpty())return true;
        constexpr int tile=128;
        const int left=clipped.left()/tile*tile,top=clipped.top()/tile*tile;
        const int right=(clipped.right()/tile+1)*tile,bottom=(clipped.bottom()/tile+1)*tile;
        damage+=QRect(left,top,right-left,bottom-top).intersected(viewport);
        return true;
    }
    void repaintCommittedDamage(const QRegion &damage){
        if(damage.isEmpty())return;
        QPainter backing(&m_cache);
        backing.setClipRegion(damage);
        backing.setCompositionMode(QPainter::CompositionMode_Source);
        backing.fillRect(damage.boundingRect(),Qt::transparent);
        backing.setCompositionMode(QPainter::CompositionMode_SourceOver);
        backing.setRenderHint(QPainter::Antialiasing);
        backing.setRenderHint(QPainter::SmoothPixmapTransform);
        backing.setWorldTransform(m_cacheTransform);
        if(m_uniformCoverage)drawCoverageScene(&backing,{}, {},&damage);
        else drawOrderedCommitted(&backing,&damage);
    }
    bool shiftRaster(const QTransform &next,QRegion &dirty) {
        if(!m_reusePan||m_cache.isNull()||m_cachedCount!=m_order.size()||
            m_cacheTransform.m11()!=next.m11()||m_cacheTransform.m12()!=next.m12()||
            m_cacheTransform.m21()!=next.m21()||m_cacheTransform.m22()!=next.m22()||
            !m_cacheTransform.isAffine()||!next.isAffine())return false;
        const double x=next.dx()-m_cacheTransform.dx(),y=next.dy()-m_cacheTransform.dy();
        const int w=m_cache.width(),h=m_cache.height();
        if(!std::isfinite(x)||!std::isfinite(y)||std::abs(x)>=w||std::abs(y)>=h||
            x!=std::round(x)||y!=std::round(y))return false;
        const int dx=int(x),dy=int(y);
        if(!dx&&!dy)return false;
        const int left=std::max(0,dx),right=std::min(w,w+dx);
        auto *bits=m_cache.bits();
        const qsizetype stride=m_cache.bytesPerLine();
        for(int n=0;n<h;++n){
            const int row=dy>0?h-1-n:n,source=row-dy;
            auto *dest=bits+qsizetype(row)*stride;
            if(source<0||source>=h){std::memset(dest,0,size_t(w)*4);continue;}
            std::memmove(dest+size_t(left)*4,bits+qsizetype(source)*stride+size_t(left-dx)*4,size_t(right-left)*4);
            if(left)std::memset(dest,0,size_t(left)*4);
            if(right<w)std::memset(dest+size_t(right)*4,0,size_t(w-right)*4);
        }
        const QRect viewport(0,0,w,h);
        const QRect retained=viewport.intersected(viewport.translated(dx,dy));
        dirty=QRegion(viewport).subtracted(QRegion(retained));
        // Qt's antialiased path rasterizer clips against its device extent.
        // A stroke cut by the former viewport can differ from an unclipped
        // stroke after translation. Repaint the complete bounds of objects
        // intersecting either viewport boundary. Merely painting the new
        // strips leaves a seam in retained pixels.
        const auto oldViewport=viewport.translated(dx,dy);
        QElapsedTimer traversalClock;if(m_measureFrameStages&&!m_hybrid)traversalClock.start();
        const auto candidates=sceneCandidates(next,QRectF(viewport),4.,m_reuseTiles);
        const auto query=canvas_ordered_query_view(candidates.get());
        const auto count=candidates?query.count:size_t(m_order.size());
        quint64 visited=0;
        for(size_t i=0;i<count;++i){
            ++visited;
            const auto slot=candidates?qsizetype(query.indices[i]):qsizetype(i);
            QRectF bounds;
            if(!committedBounds(key(m_order.at(slot)),next,bounds)){
                dirty=QRegion(viewport);break;
            }
            const QRect extent=bounds.toAlignedRect();
            if(!extent.intersects(viewport))continue;
            if((extent.intersects(oldViewport)&&!oldViewport.contains(extent))||!viewport.contains(extent))
                dirty+=extent.intersected(viewport);
        }
        recordCpuTraversal(visited,traversalClock);
        // Clear all expanded damage, including retained pixels, before
        // recompositing translucent marks.
        for(const QRect &rect:dirty){
            for(int row=rect.top();row<=rect.bottom();++row)
                std::memset(bits+qsizetype(row)*stride+qsizetype(rect.left())*4,0,size_t(rect.width())*4);
        }
        m_cacheTransform=next;
        ++m_panReuses;
        return true;
    }
    // A single physical-pixel compositing convention for retained and
    // damaged regions, independent of the caller's viewport transform.
    static bool blitDevice(QPainter *p,const QImage &image,QPoint at,const QRegion *clip=nullptr){
        p->save();p->resetTransform();
        bool invertible=false;
        const auto inverse=p->deviceTransform().inverted(&invertible);
        if(!invertible){p->restore();return false;}
        p->setWorldTransform(inverse);
        if(clip)p->setClipRegion(*clip,Qt::IntersectClip);
        p->setRenderHint(QPainter::SmoothPixmapTransform,false);
        p->drawImage(at,image);p->restore();return true;
    }
    bool drawEdited(QPainter *p,const QSet<QString> &hidden,const QJsonObject &transforms){
        const QRect viewport(0,0,p->device()->width(),p->device()->height());
        if(viewport.isEmpty()||qint64(viewport.width())*viewport.height()>16000000)return false;
        const auto device=p->deviceTransform();
        QRegion damage;
        bool localized=m_damagePreview;
        auto add=[&](const QString &id,const QJsonArray &replacement={}){
            const auto it=m_preparedGroups.constFind(id);
            if(it==m_preparedGroups.cend()||!it->hasBounds){localized=false;return;}
            const auto transform=replacement.isEmpty()?it->transform:canvas_detail::decodeTransform(replacement);
            const auto bounds=(transform*device).mapRect(it->bounds).adjusted(-2,-2,2,2);
            if(!std::isfinite(bounds.left())||!std::isfinite(bounds.top())||!std::isfinite(bounds.right())||!std::isfinite(bounds.bottom())){localized=false;return;}
            const auto clipped=bounds.intersected(QRectF(viewport));
            if(!clipped.isEmpty())damage+=clipped.toAlignedRect().intersected(viewport);
        };
        if(localized){
            for(const auto &id:hidden)add(id);
            for(auto it=transforms.begin();it!=transforms.end();++it){
                add(it.key());if(!hidden.contains(it.key()))add(it.key(),it.value().toArray());
            }
        }
        if(localized && damage.isEmpty())return drawCached(p);
        auto box=damage.boundingRect();
        if(!localized||qint64(box.width())*box.height()>qint64(viewport.width())*viewport.height()/2){
            localized=false;damage=QRegion(viewport);box=viewport;
        }
        QImage patch(box.size(),QImage::Format_ARGB32_Premultiplied);
        if(patch.isNull())return false;
        patch.fill(Qt::transparent);
        const auto localDamage=damage.translated(-box.topLeft());
        {
            QPainter backing(&patch);
            backing.setRenderHint(QPainter::Antialiasing);
            backing.setRenderHint(QPainter::SmoothPixmapTransform);
            backing.setClipRegion(localDamage);
            backing.setWorldTransform(device*QTransform::fromTranslate(-box.x(),-box.y()));
            if(m_uniformCoverage)drawCoverageScene(&backing,hidden,transforms,&localDamage);
            else drawOrderedEdited(&backing,hidden,transforms,&localDamage);
        }
        if(localized){
            const auto outside=QRegion(viewport).subtracted(damage);
            if(!drawCached(p,&outside))return false;
            ++m_damageReuses;
        }
        return blitDevice(p,patch,box.topLeft(),&damage);
    }
    // Complete device-pixel tiles are retained on an affine lattice.
    // Fractional translation and linear-transform changes cannot reuse
    // these exact pixels. The ordinary viewport cache remains independent.
    bool tileOffset(const QTransform &t,canvas_tiles::Coord &x,canvas_tiles::Coord &y)const{
        if(!m_tileAnchorValid||!t.isAffine()||!m_tileAnchor.isAffine()||
            t.m11()!=m_tileAnchor.m11()||t.m12()!=m_tileAnchor.m12()||
            t.m21()!=m_tileAnchor.m21()||t.m22()!=m_tileAnchor.m22())return false;
        const double dx=t.dx()-m_tileAnchor.dx(),dy=t.dy()-m_tileAnchor.dy();
        if(!std::isfinite(dx)||!std::isfinite(dy)||std::abs(dx)>1e9||std::abs(dy)>1e9||
            dx!=std::round(dx)||dy!=std::round(dy))return false;
        x=canvas_tiles::Coord(dx);y=canvas_tiles::Coord(dy);return true;
    }
    void retainDepartingTiles(const QSize &nextSize,const QTransform &next){
        if(!m_reuseTiles||m_cache.isNull()||m_cachedCount!=m_order.size())return;
        if(!m_tileAnchorValid){m_tileAnchor=m_cacheTransform;m_tileAnchorValid=true;}
        canvas_tiles::Coord ox,oy,nx,ny;
        if(!tileOffset(m_cacheTransform,ox,oy)||!tileOffset(next,nx,ny)){
            m_worldTiles.clear();m_tileAnchor=next;m_tileAnchorValid=true;return;
        }
        constexpr int side=int(canvas_tiles::side);
        for(const auto &tile:canvas_tiles::completeTiles(ox,oy,m_cache.width(),m_cache.height())){
            if(canvas_tiles::contained(tile.key,nx,ny,nextSize.width(),nextSize.height()))continue;
            m_worldTiles.acquire(tile.key,{},[&]()->std::optional<std::pair<QImage,size_t>>{
                auto pixels=m_cache.copy(tile.x,tile.y,side,side);
                if(pixels.isNull())return std::nullopt;
                const auto bytes=size_t(pixels.sizeInBytes());
                return std::make_pair(std::move(pixels),bytes);
            });
        }
    }
    void restoreWorldTiles(QRegion &dirty){
        if(!m_reuseTiles||dirty.isEmpty()||!m_worldTiles.bytes())return;
        canvas_tiles::Coord tx,ty;
        if(!tileOffset(m_cacheTransform,tx,ty))return;
        constexpr int side=int(canvas_tiles::side);
        QPainter backing(&m_cache);
        backing.setCompositionMode(QPainter::CompositionMode_Source);
        for(const auto &tile:canvas_tiles::completeTiles(tx,ty,m_cache.width(),m_cache.height())){
            const QRect rect(tile.x,tile.y,side,side);
            if(!dirty.intersects(rect))continue;
            const auto *pixels=m_worldTiles.get(tile.key);
            if(!pixels)continue;
            backing.setClipRegion(dirty.intersected(rect));
            backing.drawImage(rect.topLeft(),*pixels);
            dirty=dirty.subtracted(rect);++m_worldTileReuses;
        }
    }
    // Exact-transform views are another resource in the same bounded
    // cache infrastructure. View identity is independent of tile policy.
    static std::string viewCacheScope(const QSize &size,const QTransform &t){
        QStringList parts{QString::number(size.width()),QString::number(size.height())};
        for(double v:{t.m11(),t.m12(),t.m13(),t.m21(),t.m22(),t.m23(),t.m31(),t.m32(),t.m33()})
            parts.append(QString::number(v,'g',17));
        return parts.join('/').toStdString();
    }
    void retainView(){
        if(!m_reuseViews||m_cache.isNull()||m_cachedCount!=m_order.size())return;
        m_viewCache.put({0,0},m_cache,size_t(m_cache.sizeInBytes()),viewCacheScope(m_cache.size(),m_cacheTransform));
    }
    bool restoreView(const QSize &size,const QTransform &transform){
        if(!m_reuseViews||m_cache.isNull())return false;
        const auto scope=viewCacheScope(size,transform);
        const auto *value=m_viewCache.get({0,0},scope);
        if(!value)return false;
        auto restored=*value;
        m_viewCache.remove({0,0},scope);
        retainView();
        m_cache=std::move(restored);m_cacheTransform=transform;m_cachedCount=m_order.size();
        ++m_viewReuses;
        return true;
    }
    bool drawCached(QPainter *p,const QRegion *clip=nullptr) {
        const QSize size(p->device()->width(),p->device()->height());
        if (size.isEmpty() || qint64(size.width())*size.height()>16000000) return false;
        const auto transform=p->deviceTransform();
        QRegion dirty;
        if(!m_cache.isNull()&&(m_cache.size()!=size||m_cacheTransform!=transform)){
            if(!restoreView(size,transform))retainDepartingTiles(size,transform);
        }
        if(m_cache.size()==size && m_cacheTransform!=transform && shiftRaster(transform,dirty)){
            restoreWorldTiles(dirty);
            QPainter backing(&m_cache);
            backing.setRenderHint(QPainter::Antialiasing);
            backing.setRenderHint(QPainter::SmoothPixmapTransform);
            backing.setClipRegion(dirty);
            backing.setWorldTransform(transform);
            if(m_uniformCoverage)drawCoverageScene(&backing,{}, {},&dirty);
            else drawOrderedCommitted(&backing,&dirty);
        }
        if (m_cache.size()!=size || m_cacheTransform!=transform || m_cachedCount>m_order.size()) {
            retainView();
            m_cache=QImage(size,QImage::Format_ARGB32_Premultiplied);
            if (m_cache.isNull()) return false;
            m_cache.fill(Qt::transparent);
            m_cacheTransform=transform;
            m_cachedCount=0;
            QRegion missing(QRect(QPoint(0,0),size));
            const auto before=missing;
            restoreWorldTiles(missing);
            if(missing!=before){
                QPainter backing(&m_cache);
                backing.setRenderHint(QPainter::Antialiasing);
                backing.setRenderHint(QPainter::SmoothPixmapTransform);
                backing.setClipRegion(missing);backing.setWorldTransform(transform);
                if(m_uniformCoverage)drawCoverageScene(&backing,{}, {},&missing);
                else drawOrderedCommitted(&backing,&missing);
                m_cachedCount=m_order.size();
            }
        }
        if (m_cachedCount<m_order.size()) {
            QPainter backing(&m_cache);
            backing.setRenderHint(QPainter::Antialiasing);
            backing.setRenderHint(QPainter::SmoothPixmapTransform);
            backing.setWorldTransform(transform);
            if(m_uniformCoverage)drawCoverageScene(&backing);
            else drawOrderedCommitted(&backing,nullptr,m_cachedCount);
            m_cachedCount=m_order.size();
        }
        return blitDevice(p,m_cache,QPoint(0,0),clip);
    }
    struct PreparedPrimitive {
        enum class Kind { Dynamic, Path, Points, Ribbon } kind=Kind::Dynamic;
        std::shared_ptr<CanvasRenderGeometry> geometry;
        QString sequenceField;
        bool live=false;
        // These native caches are lazy presentation artifacts, not scene data.
        mutable QPainterPath path,checkpoint;
        mutable size_t checkpointCount=0;
        mutable bool pathReady=false;
        mutable QPolygonF points;
        mutable size_t pointStart=0;
        mutable bool pointsReady=false;
        QPen pen{Qt::NoPen};
        QBrush brush{Qt::NoBrush};
        QJsonObject dynamic;
        canvas_ribbon::Geometry ribbon;
        QColor ribbonColor;
    };
    struct PreparedGroup {
        QTransform transform;
        QRectF bounds;
        bool hasBounds=false;
        QString layer;
        QString replacement;
        quint64 generation=0;
        size_t coverageCount=0;
        std::vector<PreparedPrimitive> primitives;
        std::shared_ptr<const TexturedContactNode::Chunks> contact;
        // Committed contact bounds include the native mesh footprint as
        // well as the provider's semantic bounds. They are local-space,
        // immutable for this prepared group, and independent of the view.
        QRectF committedContactBounds;
    };
    CanvasDamageRect sceneSlotBounds(qsizetype slot)const{
        const auto unknown=[](){return CanvasDamageRect{std::numeric_limits<double>::quiet_NaN(),0.,0.,0.};};
        const auto g=m_preparedGroups.constFind(key(m_order.at(slot)));
        if(g==m_preparedGroups.cend()||!g->hasBounds||!g->transform.isAffine()||g->coverageCount||(m_hybrid&&g->contact))return unknown();
        // GPU contact runs need unconditional boundaries. The CPU paints
        // contacts in place, so their known support can be queried directly.
        if(m_hybrid&&slot>0){
            const auto prior=m_preparedGroups.constFind(key(m_order.at(slot-1)));
            if(prior!=m_preparedGroups.cend()&&prior->contact)return unknown();
        }
        const auto b=g->transform.mapRect(g->contact?g->bounds.united(g->committedContactBounds):g->bounds);
        return {b.left(),b.top(),b.right(),b.bottom()};
    }
    void rebuildSceneBounds(){
        m_sceneSlots.clear();
        std::vector<CanvasDamageRect> bounds;bounds.reserve(size_t(m_order.size()));
        for(qsizetype i=0;i<m_order.size();++i){
            m_sceneSlots.insert(key(m_order.at(i)),i);bounds.push_back(sceneSlotBounds(i));
        }
        m_sceneBounds.reset(canvas_ordered_bounds_new(bounds.data(),bounds.size()));
    }
    void updateSceneBounds(const QJsonArray &old,const QJsonArray &groups,bool reset){
        if(reset||!m_sceneBounds){rebuildSceneBounds();return;}
        const auto common=std::min(old.size(),m_order.size());
        if(old!=m_order)for(qsizetype i=0;i<common;++i){
            if(old.at(i)!=m_order.at(i)){rebuildSceneBounds();return;}
        }
        QSet<qsizetype> changed;
        for(qsizetype i=common;i<old.size();++i){
            m_sceneSlots.remove(key(old.at(i)));canvas_ordered_bounds_remove(m_sceneBounds.get(),size_t(i));
        }
        for(qsizetype i=common;i<m_order.size();++i){
            m_sceneSlots.insert(key(m_order.at(i)),i);changed.insert(i);
        }
        for(const auto &value:groups){
            const auto id=value.toObject().value("object");
            if(id.isNull())continue;
            const auto slot=m_sceneSlots.constFind(key(id));
            if(slot==m_sceneSlots.cend())continue;
            changed.insert(slot.value());
            if(slot.value()+1<m_order.size())changed.insert(slot.value()+1);
        }
        for(auto slot:changed)canvas_ordered_bounds_set(m_sceneBounds.get(),size_t(slot),sceneSlotBounds(slot));
        if(canvas_ordered_bounds_should_rebuild(m_sceneBounds.get()))rebuildSceneBounds();
    }
    using SceneQuery=std::unique_ptr<CanvasOrderedQuery,decltype(&canvas_ordered_query_free)>;
    // A replacement may enter from outside the committed viewport, or
    // change the contact/raster boundary. Retain every changed slot and
    // its immediate successor. Consecutive hidden slots automatically
    // retain the first surviving successor as well.
    std::vector<size_t> previewSceneSlots(const QSet<QString> &hidden,const QJsonObject &transforms)const{
        std::vector<size_t> required;
        auto add=[&](const QString &id){
            const auto it=m_sceneSlots.constFind(id);
            if(it==m_sceneSlots.cend())return;
            const auto slot=it.value();
            required.push_back(size_t(slot));
            if(slot+1<m_order.size())required.push_back(size_t(slot+1));
        };
        for(const auto &id:hidden)add(id);
        for(auto it=transforms.begin();it!=transforms.end();++it)add(it.key());
        return required;
    }
    SceneQuery sceneCandidates(const QTransform &device,const QRectF &extent,double padding,bool permitted,const std::vector<size_t> &required={})const{
        SceneQuery result(nullptr,canvas_ordered_query_free);
        if(!permitted||!m_cull||!m_sceneBounds||!device.isAffine())return result;
        bool invertible=false;
        const auto inverse=device.inverted(&invertible);
        if(!invertible||!std::isfinite(padding)||padding<0.)return result;
        // The inverse of all four corners encloses a rotated device region.
        const auto b=inverse.mapRect(extent.adjusted(-padding,-padding,padding,padding));
        result.reset(canvas_ordered_bounds_query(m_sceneBounds.get(),{b.left(),b.top(),b.right(),b.bottom()},required.data(),required.size()));
        return result;
    }
    SceneQuery cpuCandidates(QPainter *p,const QRegion *dirty=nullptr,bool permitted=true,const std::vector<size_t> &required={})const{
        QRect extent(0,0,p->device()->width(),p->device()->height());
        if(dirty)extent=extent.intersected(dirty->boundingRect());
        // Retain exhaustive traversal for the existing direct-paint
        // benchmark path and reference mode. Unknown bounds are candidates.
        return sceneCandidates(p->deviceTransform(),QRectF(extent),4.,permitted&&m_reuseTiles,required);
    }
    void recordCpuTraversal(quint64 visited,const QElapsedTimer &clock){
        if(!m_measureFrameStages||m_hybrid)return;
        m_sceneVisited.fetch_add(visited,std::memory_order_relaxed);
        m_sceneTraversalNs.fetch_add(quint64(clock.nsecsElapsed()),std::memory_order_relaxed);
    }
    void drawOrderedEdited(QPainter *p,const QSet<QString> &hidden,const QJsonObject &transforms,const QRegion *dirty=nullptr){
        QElapsedTimer clock;if(m_measureFrameStages&&!m_hybrid)clock.start();
        const auto candidates=cpuCandidates(p,dirty,true,previewSceneSlots(hidden,transforms));
        const auto query=canvas_ordered_query_view(candidates.get());
        const auto count=candidates?query.count:size_t(m_order.size());
        for(size_t i=0;i<count;++i){
            const auto slot=candidates?qsizetype(query.indices[i]):qsizetype(i);
            const auto k=key(m_order.at(slot));
            if(!hidden.contains(k))drawCommitted(p,k,transforms.value(k).toArray(),dirty);
        }
        recordCpuTraversal(quint64(count),clock);
    }
    void drawOrderedCommitted(QPainter *p,const QRegion *dirty=nullptr,qsizetype first=0){
        QElapsedTimer clock;if(m_measureFrameStages&&!m_hybrid)clock.start();
        // Small append suffixes are already bounded and need no query.
        const auto candidates=cpuCandidates(p,dirty,first==0||m_order.size()-first>128);
        const auto query=canvas_ordered_query_view(candidates.get());
        const auto count=candidates?query.count:size_t(m_order.size()-first);
        quint64 visited=0;
        for(size_t i=0;i<count;++i){
            const auto slot=candidates?qsizetype(query.indices[i]):first+qsizetype(i);
            if(slot<first)continue;
            ++visited;drawCommitted(p,key(m_order.at(slot)),{},dirty);
        }
        recordCpuTraversal(visited,clock);
    }
    static void prepareStyle(PreparedPrimitive &out,const QJsonObject &d){
        const auto stroke=d.value("stroke").toObject();
        if(!stroke.isEmpty())out.pen=QPen(color(stroke.value("color").toArray(),stroke.value("opacity").toDouble(1)),stroke.value("width").toDouble(),Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin);
        if(d.value("fill").isArray())out.brush=QBrush(color(d.value("fill").toArray()));
    }
    static PreparedPrimitive retainGeometry(const QJsonObject &d,const QString &field,const PreparedPrimitive *prior,size_t keep,const double *tail,size_t count,bool live){
        PreparedPrimitive out;
        out.live=live;
        out.sequenceField=field;
        out.kind=field=="points"?PreparedPrimitive::Kind::Points:PreparedPrimitive::Kind::Path;
        prepareStyle(out,d);
        const auto kind=field=="points"?CANVAS_GEOMETRY_POINTS:CANVAS_GEOMETRY_COMMANDS;
        out.geometry=std::shared_ptr<CanvasRenderGeometry>(
            canvas_render_geometry_prepare(kind,prior?prior->geometry.get():nullptr,keep,tail,count),canvas_render_geometry_free);
        if(!out.geometry)return out;
        if(prior&&prior->kind==out.kind){
            if(out.kind==PreparedPrimitive::Kind::Path&&prior->checkpointCount<=keep){
                out.checkpoint=prior->checkpoint;out.checkpointCount=prior->checkpointCount;
                // Exact empty-tail patches can retain the complete native
                // path. Style is prepared separately, so recoloring is safe.
                if(count==0&&keep==canvas_render_geometry_view(prior->geometry.get()).count/7){
                    out.path=prior->path;out.pathReady=prior->pathReady;
                }
            }else if(out.kind==PreparedPrimitive::Kind::Points&&prior->pointsReady&&prior->pointStart<=keep&&size_t(prior->points.size())<=keep-prior->pointStart){
                out.points=prior->points;out.pointStart=prior->pointStart;out.pointsReady=true;
            }
        }
        return out;
    }
    static PreparedPrimitive preparePrimitive(const QJsonObject &d,const PreparedPrimitive *prior=nullptr,const QJsonObject &patch={},bool live=false) {
        PreparedPrimitive out;
        if(d.contains("label")||d.contains("image")){out.dynamic=d;return out;}
        if(d.contains("ribbon")){
            const auto a=d.value("ribbon").toArray();
            const auto keep=patch.value("field").toString()=="ribbon"?patch.value("keep").toInteger(0):0;
            out.ribbon=canvas_ribbon::prepareSequence(size_t(a.size()),[&](size_t i){return a.at(qsizetype(i)).toDouble();},prior?&prior->ribbon:nullptr,keep>=0&&keep%5==0?size_t(keep/5):0,live);
            out.kind=PreparedPrimitive::Kind::Ribbon;
            out.ribbonColor=color(d.value("color").toArray());
            return out;
        }
        // The JSON reference and typed transport share one retained model.
        const bool points=d.contains("points");
        const QString field=points?"points":"commands";
        const auto a=d.value(field).toArray();
        const size_t stride=points?2:7;
        const size_t length=points?size_t(a.size())/2:size_t(a.size());
        const auto prefix=patch.value("field").toString()==field?patch.value("keep").toInteger(0):0;
        size_t keep=prefix>=0?(points?size_t(prefix)/2:size_t(prefix)):0;
        if(!prior||prior->sequenceField!=field||keep>length||keep>canvas_render_geometry_view(prior->geometry.get()).count/stride)keep=0;
        std::vector<double> tail;tail.reserve((length-keep)*stride);
        if(points){
            for(size_t i=keep*2;i<length*2;++i)tail.push_back(a.at(qsizetype(i)).toDouble());
        }else{
            for(size_t i=keep;i<length;++i){
                const auto c=a.at(qsizetype(i)).toArray();
                const auto op=c.at(0).toString();
                const double code=op=="M"?0.:op=="L"?1.:op=="C"?2.:op=="Z"?3.:-1.;
                tail.push_back(code);
                for(qsizetype j=1;j<7;++j)tail.push_back(j<c.size()?c.at(j).toDouble():0.);
            }
        }
        return retainGeometry(d,field,prior,keep,tail.data(),tail.size(),live);
    }
    static PreparedGroup prepareGroup(const QJsonObject &g,const PreparedGroup *prior=nullptr,const QJsonObject &wire={},bool live=false){
        PreparedGroup group;
        group.transform=canvas_detail::decodeTransform(g.value("transform").toArray());
        group.layer=key(g.value("layer"));
        group.coverageCount=size_t(std::max<qint64>(0,g.value("coverage_count").toInteger()));
        const auto b=g.value("bounds").toArray();
        if(b.size()==4){
            group.hasBounds=true;
            group.bounds=QRectF(QPointF(b[0].toDouble(),b[1].toDouble()),QPointF(b[2].toDouble(),b[3].toDouble()));
        }
        const auto paths=g.value("paths").toArray();
        group.primitives.reserve(paths.size());
        const auto patches=wire.value("paths").toArray();
        for(qsizetype i=0;i<paths.size();++i){
            const auto *old=prior&&size_t(i)<prior->primitives.size()?&prior->primitives[size_t(i)]:nullptr;
            const auto patch=i<patches.size()?patches.at(i).toObject().value("sequence_patch").toObject():QJsonObject{};
            group.primitives.push_back(preparePrimitive(paths.at(i).toObject(),old,patch,live));
        }
        return group;
    }
    // Resolve a borrowed numeric span and its retained prefix before the
    // Rust packet is released. Native rendering never parses per-vertex JSON.
    static bool prepareTypedGroup(const QJsonObject &wire,const PreparedGroup *prior,const double *data,size_t size,PreparedGroup &out,bool live=true){
        out.transform=canvas_detail::decodeTransform(wire.value("transform").toArray());
        out.layer=key(wire.value("layer"));
        if(!wire.value("replacement").isUndefined()&&!wire.value("replacement").isNull())out.replacement=key(wire.value("replacement"));
        out.coverageCount=size_t(std::max<qint64>(0,wire.value("coverage_count").toInteger()));
        const auto b=wire.value("bounds").toArray();
        if(b.size()==4){out.hasBounds=true;out.bounds=QRectF(QPointF(b[0].toDouble(),b[1].toDouble()),QPointF(b[2].toDouble(),b[3].toDouble()));}
        if(wire.contains("contacts")){
            const auto span=wire.value("contacts").toObject();
            const auto offset=span.value("offset").toInteger(-1),count=span.value("count").toInteger(-1);
            constexpr size_t stride=20,chunk=128;
            if(offset<0||count<0||uint64_t(offset)>size||uint64_t(count)>size-size_t(offset)||size_t(count)%stride||(count&&!data))return false;
            auto chunks=std::make_shared<TexturedContactNode::Chunks>();
            static std::atomic<uint64_t> nextContactIdentity{1};
            chunks->streamIdentity=nextContactIdentity.fetch_add(1,std::memory_order_relaxed);
            chunks->live=live;
            const auto patch=wire.value("contact_patch").toObject();
            size_t keep=0;
            if(!patch.isEmpty()){
                const auto prefix=patch.value("keep").toInteger(-1),base=patch.value("base").toInteger(-1);
                if(!live||!prior||!prior->contact||prefix<0||base<0||prefix>base||size_t(base)!=prior->contact->contacts||size_t(prefix)%chunk)return false;
                keep=size_t(prefix);
                if(keep/chunk>prior->contact->meshes.size())return false;
                chunks->predecessor=prior->contact;
                chunks->retainedPrefix=keep/chunk;
                chunks->streamIdentity=prior->contact->streamIdentity;
            }
            if(size_t(count)/stride>std::numeric_limits<size_t>::max()-keep)return false;
            chunks->contacts=keep+size_t(count)/stride;
            if(!patch.isEmpty()&&keep==prior->contact->contacts&&count==0){
                // Identical complete geometry: keep the same scene identity.
                out.contact=prior->contact;
            }else{
                chunks->meshes.reserve(chunks->contacts/chunk+(chunks->contacts%chunk!=0));
                if(!patch.isEmpty()){
                    chunks->meshes.assign(prior->contact->meshes.begin(),prior->contact->meshes.begin()+keep/chunk);
                    chunks->chunkIdentities.assign(prior->contact->chunkIdentities.begin(),prior->contact->chunkIdentities.begin()+keep/chunk);
                    chunks->meshBounds.assign(prior->contact->meshBounds.begin(),prior->contact->meshBounds.begin()+keep/chunk);
                }
                for(size_t i=0;i<size_t(count);i+=chunk*stride){
                    const auto n=std::min(chunk*stride,size_t(count)-i);
                    auto *handle=canvas_contact_chunk(data+size_t(offset)+i,n);
                    if(!handle)return false;
                    // Own the immutable native allocation directly. Retained
                    // previews share it with the render thread; there is no
                    // intermediate QVector allocation or vertex/index copy.
                    std::shared_ptr<const TexturedContactNode::Mesh> mesh(handle,canvas_contact_chunk_free);
                    chunks->meshBounds.push_back(TexturedContactNode::Chunks::bounds(canvas_contact_chunk_view(mesh.get())));
                    chunks->meshes.push_back(std::move(mesh));
                    chunks->chunkIdentities.push_back(nextContactIdentity.fetch_add(1,std::memory_order_relaxed));
                }
                out.contact=std::move(chunks);
            }
            // Only committed groups participate in document tile runs.
            // Do not add a prefix scan to the growing live stroke path.
            if(!live){
                out.committedContactBounds=out.bounds;
                for(const auto &b:out.contact->meshBounds)if(b)out.committedContactBounds=out.committedContactBounds.united(*b);
            }
        }
        const auto paths=wire.value("paths").toArray();
        out.primitives.reserve(paths.size());
        for(qsizetype i=0;i<paths.size();++i){
            auto path=paths.at(i).toObject();
            const auto *old=prior&&size_t(i)<prior->primitives.size()?&prior->primitives[size_t(i)]:nullptr;
            if(path.contains("label")||path.contains("image")){out.primitives.push_back(preparePrimitive(path));continue;}
            const auto patch=path.value("sequence_patch").toObject();
            QString field;
            QJsonObject span;
            size_t keep=0;
            if(!patch.isEmpty()){
                field=patch.value("field").toString();
                span=patch.value("tail").toObject();
            }else{
                for(const auto &name:QStringList{"commands","points","ribbon"})if(path.contains(name)){field=name;span=path.value(name).toObject();break;}
            }
            if(field!="commands"&&field!="points"&&field!="ribbon")return false;
            const size_t unit=field=="commands"?7:1;
            const size_t stride=field=="commands"?7:field=="points"?2:5;
            if(!patch.isEmpty()){
                const auto base=patch.value("base_len").toInteger(-1),prefix=patch.value("keep").toInteger(-1);
                if(!live||!old||old->sequenceField!=field||base<0||prefix<0||prefix>base||uint64_t(base)>std::numeric_limits<size_t>::max()/unit)return false;
                const size_t previousLength=field=="ribbon"?old->ribbon.count()*5:canvas_render_geometry_view(old->geometry.get()).count;
                if(size_t(base)*unit!=previousLength)return false;
                keep=size_t(prefix)*unit;
                if(keep%stride)return false;
            }
            const auto offset=span.value("offset").toInteger(-1),count=span.value("count").toInteger(-1);
            if(offset<0||count<0||uint64_t(offset)>size||uint64_t(count)>size-size_t(offset)||size_t(count)%stride||size_t(count)>std::numeric_limits<size_t>::max()-keep)return false;
            if(count&&!data)return false;
            // A committed group has no retained sequence patch. Prepare
            // Qt geometry directly from the Rust-owned span; only a live
            // preview keeps coordinates for reconstructing later patches.
            const auto *tail=count?data+size_t(offset):nullptr;
            if(field=="ribbon"){
                // Rust already retains the canonical sections. Do not
                // reconstruct and keep another complete wire sequence.
                PreparedPrimitive prepared;
                prepared.kind=PreparedPrimitive::Kind::Ribbon;
                prepared.ribbonColor=color(path.value("color").toArray());
                prepared.ribbon=canvas_ribbon::prepareTail(tail,size_t(count),old?&old->ribbon:nullptr,keep/5,live);
                if(!prepared.ribbon.retained)return false;
                if(live)prepared.sequenceField=field;
                out.primitives.push_back(std::move(prepared));
                continue;
            }
            auto prepared=retainGeometry(path,field,old,keep/stride,tail,size_t(count),live);
            if(!prepared.geometry)return false;
            out.primitives.push_back(std::move(prepared));
        }
        return true;
    }
    bool prepareTypedPreview(const QJsonObject &next,const double *data,size_t size,bool reuse){
        if(!next.value("groups").isArray())return false;
        std::vector<PreparedGroup> prepared;
        const auto groups=next.value("groups").toArray();
        prepared.reserve(groups.size());
        for(qsizetype i=0;i<groups.size();++i){
            const auto wire=groups.at(i).toObject();
            const PreparedGroup *prior=nullptr;
            if(reuse){
                if(wire.contains("contacts")){
                    const auto source=wire.contains("replacement")?key(wire.value("replacement")):QString();
                    const auto match=std::find_if(m_preparedPreview.begin(),m_preparedPreview.end(),[&](const auto &g){return g.contact&&g.replacement==source;});
                    if(match!=m_preparedPreview.end())prior=&*match;
                }else if(size_t(i)<m_preparedPreview.size()&&!m_preparedPreview[size_t(i)].contact)prior=&m_preparedPreview[size_t(i)];
            }
            PreparedGroup group;
            if(!prepareTypedGroup(wire,prior,data,size,group))return false;
            prepared.push_back(std::move(group));
        }
        m_preparedPreview=std::move(prepared);
        return true;
    }
    bool groupVisible(QPainter *p,const QTransform &transform,bool hasBounds,const QRectF &bounds,const QRegion *dirty=nullptr)const{
        if(!m_cull||!hasBounds)return true;
        const auto device=(transform*p->deviceTransform()).mapRect(bounds).adjusted(-2,-2,2,2);
        const auto clipped=device.intersected(QRectF(0,0,p->device()->width(),p->device()->height()));
        return !clipped.isEmpty() && (!dirty||dirty->intersects(clipped.toAlignedRect()));
    }
    static void paintPoints(QPainter *p,const PreparedPrimitive &d,const QRegion *dirty,bool cull){
        const auto view=canvas_render_geometry_view(d.geometry.get());
        CanvasPointSpan span{0,view.count/2};
        if(cull&&p->deviceTransform().isAffine()){
            bool invertible=false;
            const auto inverse=p->deviceTransform().inverted(&invertible);
            if(invertible){
                auto extent=QRect(0,0,p->device()->width(),p->device()->height());
                if(dirty)extent=extent.intersected(dirty->boundingRect());
                if(extent.isEmpty())return;
                const double pad=d.pen.isCosmetic()?0.:std::max(0.,d.pen.widthF()/2.);
                const auto query=inverse.mapRect(QRectF(extent).adjusted(-2,-2,2,2)).adjusted(-pad,-pad,pad,pad);
                span=canvas_render_visible_points(d.geometry.get(),{query.left(),query.top(),query.right(),query.bottom()});
            }
        }
        if(!span.count)return;
        // Materialize only the visible span and reuse it on repeated paints.
        if(!d.pointsReady||d.pointStart!=span.start||size_t(d.points.size())!=span.count){
            d.points.clear();d.points.reserve(qsizetype(span.count));
            for(size_t i=span.start;i<span.start+span.count;++i)
                d.points.append(QPointF(view.values[i*2],view.values[i*2+1]));
            d.pointStart=span.start;d.pointsReady=true;
        }
        p->drawPoints(d.points);
    }
    static const QPainterPath &preparedPath(const PreparedPrimitive &d){
        if(!d.pathReady){
            const auto view=canvas_render_geometry_view(d.geometry.get());
            const size_t length=view.count/7;
            const size_t stable=d.live&&length>32?length-32:0;
            size_t start=0;
            d.path=QPainterPath();d.path.setFillRule(Qt::WindingFill);
            if(d.checkpointCount&&d.checkpointCount<=stable){d.path=d.checkpoint;start=d.checkpointCount;}
            auto append=[&](size_t i){
                const auto *v=view.values+i*7;
                if(v[0]==0.)d.path.moveTo(v[1],v[2]);
                else if(v[0]==1.)d.path.lineTo(v[1],v[2]);
                else if(v[0]==2.)d.path.cubicTo(v[1],v[2],v[3],v[4],v[5],v[6]);
                else if(v[0]==3.)d.path.closeSubpath();
            };
            for(size_t i=start;i<stable;++i)append(i);
            if(stable){d.checkpoint=d.path;d.checkpointCount=stable;}
            for(size_t i=stable;i<length;++i)append(i);
            d.pathReady=true;
        }
        return d.path;
    }
    static void paintPath(QPainter *p,const PreparedPrimitive &d){p->drawPath(preparedPath(d));}
    static QByteArray liveAsset(qint64 id){
        const auto size=canvas_asset_len(uint64_t(id));
        if(!size||size>128*1024*1024)return {};
        QByteArray bytes(qsizetype(size),Qt::Uninitialized);
        if(!canvas_asset_copy(uint64_t(id),reinterpret_cast<uint8_t *>(bytes.data()),size))return {};
        return bytes;
    }
    template<class LoadAsset>
    static void paintPreparedWith(QPainter *p,const PreparedPrimitive &d,const QRegion *dirty,bool cull,
                                  canvas_media::Cache &images,LoadAsset load,bool parallel=true){
        p->save();
        p->setPen(d.pen);p->setBrush(d.brush);
        switch(d.kind){
        case PreparedPrimitive::Kind::Path:paintPath(p,d);break;
        case PreparedPrimitive::Kind::Points:paintPoints(p,d,dirty,cull);break;
        case PreparedPrimitive::Kind::Dynamic:paintDynamic(p,d.dynamic,dirty,images,load);break;
        case PreparedPrimitive::Kind::Ribbon:
            if(d.ribbon.uniformAlpha()&&d.ribbon.contourSafe())canvas_ribbon::paintUniform(*p,d.ribbon,d.ribbonColor);
            else canvas_ribbon::paint(*p,d.ribbon,d.ribbonColor,true,dirty,true,parallel);
            break;
        }
        p->restore();
    }
    void paintPrepared(QPainter *p,const PreparedPrimitive &d,const QRegion *dirty=nullptr){
        paintPreparedWith(p,d,dirty,m_cull,m_images,liveAsset);
    }
    using CpuContactPixel=float[4];
    struct CpuContactTile{
        std::unique_ptr<CpuContactPixel[]> pixels;
        explicit CpuContactTile(size_t count):pixels(new CpuContactPixel[count]{}){}
    };
    using CpuContactResource=std::shared_ptr<const CpuContactTile>;
    // Rasterize only visible physical tiles. Retain pigment in float
    // through all chunks of one object, then composite once into the
    // existing QPainter scene. Cache admission/damage stay in its owner.
    bool paintContact(QPainter *p,const PreparedGroup &g,const QRegion *dirty){
        return paintContactWith(p,g,dirty,this);
    }
    static bool paintContactWith(QPainter *p,const PreparedGroup &g,const QRegion *dirty,CanvasItem *owner,
                                 const std::atomic_bool *cancel=nullptr){
        if(!g.contact||!p->device())return false;
        const auto device=p->deviceTransform();
        bool invertible=false;
        const auto inverse=device.inverted(&invertible);
        if(!device.isAffine()||!invertible)return false;
        const QRect viewport(0,0,p->device()->width(),p->device()->height());
        if(viewport.isEmpty())return true;
        QRectF extent=QRectF(viewport);
        if(g.hasBounds)extent=extent.intersected(device.mapRect(g.bounds).adjusted(-2,-2,2,2));
        if(dirty)extent=extent.intersected(QRectF(dirty->boundingRect()));
        if(extent.isEmpty())return true;
        if(!std::isfinite(extent.left())||!std::isfinite(extent.top())||
           !std::isfinite(extent.right())||!std::isfinite(extent.bottom()))return false;
        const QRect area=extent.toAlignedRect().intersected(viewport);
        constexpr int side=128;
        using Pixel=CpuContactPixel;
        std::unique_ptr<Pixel[]> pixels(new Pixel[side*side]{});
        const auto byte=[](float v){return qBound(0,qRound(v*255.f),255);};
        for(int y=area.top()/side*side;y<=area.bottom();y+=side){
            for(int x=area.left()/side*side;x<=area.right();x+=side){
                if(cancel&&cancel->load(std::memory_order_relaxed))return false;
                const QRect tile=QRect(x,y,side,side).intersected(viewport);
                if(dirty&&!dirty->intersects(tile))continue;
                const size_t n=size_t(tile.width())*size_t(tile.height());
                std::memset(pixels.get(),0,n*sizeof(Pixel));
                const auto origin=inverse.map(QPointF(tile.topLeft()));
                const CanvasRenderAffine paper{inverse.m11(),inverse.m12(),inverse.m21(),inverse.m22(),origin.x(),origin.y()};
                const auto visible=[&](size_t i){
                    return i>=g.contact->meshBounds.size()||!g.contact->meshBounds[i]||
                        device.mapRect(*g.contact->meshBounds[i]).adjusted(-2,-2,2,2).intersects(QRectF(tile));
                };
                const auto shade=[&](size_t i,Pixel *target){
                    return canvas_contact_chunk_paint_tile(g.contact->meshes[i].get(),paper,
                        size_t(tile.width()),size_t(tile.height()),target,n);
                };
                const size_t count=g.contact->meshes.size();
                size_t first=0;
                // The last chunk is mutable. Cache only the stable prefix
                // using the shared core's ordered composition policy.
                if(g.contact->live&&owner&&!owner->m_contactReferenceReplay&&count>1&&g.contact->chunkIdentities.size()==count){
                    const size_t stable=count-1;
                    std::vector<CanvasCompositionMember> identities;
                    std::vector<size_t> indices;
                    for(size_t i=0;i<stable;++i)if(visible(i)){
                        identities.push_back({g.contact->chunkIdentities[i],0});indices.push_back(i);
                    }
                    if(!indices.empty()){
                        QString scope=QString::number(qulonglong(g.contact->streamIdentity))+":"+QString::number(tile.width())+":"+QString::number(tile.height());
                        for(double v:{paper.xx,paper.xy,paper.yx,paper.yy,paper.tx,paper.ty})scope+=":"+QString::number(v,'g',17);
                        uint8_t kind=255;
                        auto resource=owner->m_cpuContactPrefixTiles.compose({tile.x(),tile.y()},scope.toStdString(),identities,true,
                            [&](const CpuContactResource *base,size_t start,size_t length)
                                ->std::optional<std::pair<CpuContactResource,size_t>>{
                                if(start>indices.size()||length>indices.size()-start)return std::nullopt;
                                auto next=std::make_shared<CpuContactTile>(n);
                                if(base&&*base)std::memcpy(next->pixels.get(),(*base)->pixels.get(),n*sizeof(Pixel));
                                for(size_t j=start;j<start+length;++j){
                                    if(!shade(indices[j],next->pixels.get()))return std::nullopt;
                                    ++owner->m_cpuContactStableDraws;
                                }
                                return std::make_pair(CpuContactResource(next),sizeof(CpuContactTile)+n*sizeof(Pixel));
                            },&kind);
                        if(resource&&*resource){
                            std::memcpy(pixels.get(),(*resource)->pixels.get(),n*sizeof(Pixel));
                            if(kind==0)++owner->m_cpuContactPrefixReuses;
                            first=stable;
                        }
                    }else first=stable;
                }
                for(size_t i=first;i<count;++i)if(visible(i)){
                    if((cancel&&cancel->load(std::memory_order_relaxed))||!shade(i,pixels.get()))return false;
                }
                QImage image(tile.size(),QImage::Format_ARGB32_Premultiplied);
                if(image.isNull())return false;
                for(int row=0;row<tile.height();++row){
                    auto *out=reinterpret_cast<QRgb*>(image.scanLine(row));
                    for(int col=0;col<tile.width();++col){
                        const auto &v=pixels[size_t(row)*size_t(tile.width())+size_t(col)];
                        out[col]=qRgba(byte(v[0]),byte(v[1]),byte(v[2]),byte(v[3]));
                    }
                }
                if(!blitDevice(p,image,tile.topLeft(),dirty))return false;
            }
        }
        return true;
    }
    void drawPreparedGroup(QPainter *p,const PreparedGroup &g,const QJsonArray &replacement={},const QRegion *dirty=nullptr){
        const auto transform=replacement.isEmpty()?g.transform:canvas_detail::decodeTransform(replacement);
        if(!groupVisible(p,transform,g.hasBounds,g.bounds,dirty))return;
        p->save();p->setWorldTransform(transform,true);
        if(g.contact&&!paintContact(p,g,dirty))qWarning("CPU contact tile paint failed");
        for(const auto &d:g.primitives)paintPrepared(p,d,dirty);
        p->restore();
    }
    void drawGroup(QPainter *p,const QJsonObject &g,const QJsonArray &replacement={},const QRegion *dirty=nullptr){
        // Transient groups and the uncached benchmark reference share the
        // same decoder. Cull before parsing expensive offscreen geometry.
        const auto transform=canvas_detail::decodeTransform(replacement.isEmpty()?g.value("transform").toArray():replacement);
        const auto b=g.value("bounds").toArray();
        if(b.size()==4&&!groupVisible(p,transform,true,QRectF(QPointF(b[0].toDouble(),b[1].toDouble()),QPointF(b[2].toDouble(),b[3].toDouble())),dirty))return;
        drawPreparedGroup(p,prepareGroup(g),replacement,dirty);
    }
    // Coverage is a rendering policy, not a brush identity. Combine shapes
    // in document space, by color and opacity, before drawing each color.
    // Normal content retains its order; annotation coverage is composited
    // above ordinary content of the same layer.
    struct CoverageShape { int alpha; QPainterPath path; QString identity; };
    struct CoverageColor {
        QRgb rgb;
        std::vector<CoverageShape> shapes;
    };
    static void addCoveragePath(QPainterPath &combined,const QPainterPath &shape){
        if(shape.isEmpty())return;
        if(combined.isEmpty())combined=shape;
        else if(combined.boundingRect().intersects(shape.boundingRect())||combined.fillRule()!=shape.fillRule())
            combined=combined.united(shape);
        else{
            // Disjoint paths with the same fill rule may be appended
            // without a boolean operation. Do not silently convert
            // odd-even holes into filled contours on a disjoint append.
            combined.addPath(shape);
        }
    }
    bool collectCoverage(const PreparedPrimitive &d,const QTransform &transform,std::vector<CoverageColor> &colors,const QString &identity={}){
        if(d.pen.style()==Qt::NoPen||d.brush.style()!=Qt::NoBrush)return false;
        QPainterPath shape;
        if(d.kind==PreparedPrimitive::Kind::Path){
            QPainterPathStroker stroker;
            stroker.setWidth(d.pen.widthF());stroker.setCapStyle(d.pen.capStyle());stroker.setJoinStyle(d.pen.joinStyle());
            shape=stroker.createStroke(preparedPath(d));
        }else if(d.kind==PreparedPrimitive::Kind::Points){
            const auto view=canvas_render_geometry_view(d.geometry.get());
            const double radius=d.pen.widthF()/2.;
            for(size_t i=0;i+1<view.count;i+=2){
                QPainterPath dot;dot.addEllipse(QPointF(view.values[i],view.values[i+1]),radius,radius);
                addCoveragePath(shape,dot);
            }
        }else return false;
        const auto color=d.pen.color();
        const auto rgb=color.rgb();
        auto found=std::find_if(colors.begin(),colors.end(),[&](const auto &entry){return entry.rgb==rgb;});
        if(found==colors.end()){colors.push_back({rgb,{}});found=std::prev(colors.end());}
        found->shapes.push_back({color.alpha(),transform.map(shape),identity});
        return true;
    }
    // Partition a color's coverage into independent physical-pixel
    // support components before doing expensive vector boolean operations.
    // Components separated by a two-pixel margin cannot share AA pixels.
    // Keep input order inside each component and color order globally.
    // Partitioning is independent of clip/damage and integer tile offsets.
    static std::vector<std::vector<size_t>> coverageComponents(const std::vector<CoverageShape> &shapes,const QTransform &device){
        const size_t n=shapes.size();
        if(!n)return {};
        std::vector<size_t> parent(n),order(n);
        std::vector<QRectF> bounds(n);
        bool valid=device.isAffine();
        for(size_t i=0;i<n;++i){
            parent[i]=order[i]=i;
            bounds[i]=device.mapRect(shapes[i].path.controlPointRect()).adjusted(-2.,-2.,2.,2.);
            const auto &b=bounds[i];
            valid=valid&&std::isfinite(b.left())&&std::isfinite(b.right())&&std::isfinite(b.top())&&std::isfinite(b.bottom());
        }
        if(!valid)return {std::move(order)};
        const auto root=[&](size_t i){
            while(parent[i]!=i){parent[i]=parent[parent[i]];i=parent[i];}
            return i;
        };
        std::stable_sort(order.begin(),order.end(),[&](size_t a,size_t b){return bounds[a].left()<bounds[b].left();});
        std::vector<size_t> active;
        for(auto i:order){
            const auto &b=bounds[i];
            active.erase(std::remove_if(active.begin(),active.end(),[&](size_t j){return bounds[j].right()<b.left();}),active.end());
            for(auto j:active){
                const auto &a=bounds[j];
                if(a.bottom()<b.top()||b.bottom()<a.top())continue;
                const auto x=root(i),y=root(j);
                if(x!=y)parent[std::max(x,y)]=std::min(x,y);
            }
            active.push_back(i);
        }
        std::vector<std::vector<size_t>> components;
        std::vector<size_t> componentOf(n,n);
        // Original encounter order, not spatial sort order.
        for(size_t i=0;i<n;++i){
            const auto r=root(i);
            if(componentOf[r]==n){componentOf[r]=components.size();components.emplace_back();}
            components[componentOf[r]].push_back(i);
        }
        return components;
    }
    using CoverageFills=std::vector<std::pair<QColor,QPainterPath>>;
    static QTransform coverageDevice(const QTransform &device){
        // Translation changes neither AA-support overlap nor the vector
        // union itself. Normalize it so neighboring tiles share a plan.
        if(!device.isAffine())return device;
        return QTransform(device.m11(),device.m12(),device.m21(),device.m22(),0.,0.);
    }
    using CoveragePartitions=std::vector<std::vector<std::vector<size_t>>>;
    static CoveragePartitions coveragePartitions(const std::vector<CoverageColor> &colors,const QTransform &device){
        CoveragePartitions result;result.reserve(colors.size());
        for(const auto &entry:colors)result.push_back(coverageComponents(entry.shapes,coverageDevice(device)));
        return result;
    }
    static QString coverageComponentKey(const CoverageColor &entry,const std::vector<size_t> &component){
        // Exact ordered member identities, independent of other components
        // and of the current list indices. A dynamic member makes just
        // this component ineligible for persistent reuse.
        QString result=QString::number(entry.rgb)+":";
        for(auto index:component){
            const auto &identity=entry.shapes[index].identity;
            if(identity.isEmpty())return {};
            result+=QString::number(identity.size())+":"+identity;
        }
        return result;
    }
    // Memoize immutable intermediate unions, not just complete
    // components. Exact tree identities retain the same boolean
    // evaluation order as the uncached path, including fill rules.
    struct CoverageUnionCache{
        static constexpr qsizetype budget=8*1024*1024;
        QCache<QString,QPainterPath> entries{budget};
        size_t hits=0,builds=0;
        bool get(const QString &key,QPainterPath &out){
            if(const auto *path=entries.object(key)){out=*path;++hits;return true;}
            return false;
        }
        void put(const QString &key,const QPainterPath &path){
            if(key.isEmpty()||key.size()>budget/2)return;
            const qsizetype cost=key.size()*2;
            if(cost>budget-128||path.elementCount()>(budget-cost-128)/64)return;
            entries.insert(key,new QPainterPath(path),cost+128+path.elementCount()*64);
        }
    };
    struct CoverageUnionNode{QPainterPath path;QString identity;};
    // Keep the balanced reduction deterministic. Cache only immutable
    // leaves and their exact parenthesized ordered subtrees; a live or
    // transformed member invalidates its ancestors, not its siblings.
    static QPainterPath balancedCoverageUnion(std::vector<CoverageUnionNode> paths,CoverageUnionCache *cache=nullptr){
        if(paths.empty())return {};
        while(paths.size()>1){
            size_t out=0;
            for(size_t i=0;i<paths.size();i+=2){
                if(out!=i)paths[out]=std::move(paths[i]);
                if(i+1<paths.size()){
                    auto &left=paths[out];const auto &right=paths[i+1];
                    QString key;
                    if(cache&&!left.identity.isEmpty()&&!right.identity.isEmpty())
                        key="("+QString::number(left.identity.size())+":"+left.identity+right.identity+")";
                    if(key.isEmpty()||!cache->get(key,left.path)){
                        addCoveragePath(left.path,right.path);
                        if(cache){++cache->builds;cache->put(key,left.path);}
                    }
                    left.identity=std::move(key);
                }
                ++out;
            }
            paths.resize(out);
        }
        return std::move(paths.front().path);
    }
    static CoverageFills prepareCoverageComponent(const CoverageColor &entry,const std::vector<size_t> &component,
                                                    CoverageUnionCache *cache=nullptr){
        CoverageFills fills;
        QMap<int,std::vector<CoverageUnionNode>> byAlpha;
        for(auto index:component){
            const auto &shape=entry.shapes[index];
            const auto key=cache&&!shape.identity.isEmpty()?"L"+QString::number(shape.identity.size())+":"+shape.identity:QString{};
            byAlpha[shape.alpha].push_back({shape.path,key});
        }
        QPainterPath stronger;
        for(auto it=byAlpha.end();it!=byAlpha.begin();){
            --it;
            auto shape=balancedCoverageUnion(std::move(it.value()),cache);
            const auto visible=stronger.isEmpty()?shape:shape.subtracted(stronger);
            QColor color=QColor::fromRgb(entry.rgb);color.setAlpha(it.key());
            fills.emplace_back(color,visible);
            addCoveragePath(stronger,shape);
        }
        return fills;
    }
    // A component is indivisible: a remote shape may affect its union
    // through an overlap chain. Test the complete component, not individual
    // source objects, and retain the original global color order.
    static bool coverageComponentVisible(const CoverageColor &entry,const std::vector<size_t> &component,
                                        const QTransform &device,const QRectF &extent){
        if(!device.isAffine())return true;
        for(auto index:component){
            const auto b=device.mapRect(entry.shapes[index].path.controlPointRect()).adjusted(-2.,-2.,2.,2.);
            if(!std::isfinite(b.left())||!std::isfinite(b.top())||!std::isfinite(b.right())||!std::isfinite(b.bottom())||b.intersects(extent))return true;
        }
        return false;
    }
    static CoverageFills prepareCoverage(const std::vector<CoverageColor> &colors,const CoveragePartitions &partitions,
                                        const QTransform *device=nullptr,const QRectF &extent={}){
        CoverageFills fills;
        for(size_t i=0;i<colors.size();++i)for(const auto &component:partitions[i]){
            if(device&&!coverageComponentVisible(colors[i],component,*device,extent))continue;
            auto local=prepareCoverageComponent(colors[i],component);
            fills.insert(fills.end(),std::make_move_iterator(local.begin()),std::make_move_iterator(local.end()));
        }
        return fills;
    }
    static CoverageFills prepareCoverage(const std::vector<CoverageColor> &colors,const QTransform &device){
        return prepareCoverage(colors,coveragePartitions(colors,device));
    }
    // Native immutable geometry, not a document or plugin cache. Charge
    // conservative estimated path storage and key bytes in a bounded LRU.
    using CoveragePlan=std::shared_ptr<const CoverageFills>;
    struct CoveragePlanCache{
        QCache<QString,CoveragePlan> entries{8*1024*1024};
        CoveragePlan get(const QString &key)const{
            if(const auto *entry=entries.object(key))return *entry;
            return {};
        }
        void put(const QString &key,const CoveragePlan &plan){
            constexpr qsizetype budget=8*1024*1024;
            if(key.size()>budget/2)return;
            qsizetype cost=key.size()*2+128;
            for(const auto &[color,path]:*plan){
                Q_UNUSED(color);
                const qsizetype n=path.elementCount();
                if(cost>budget-128||n>(budget-cost-128)/64)return;
                cost+=128+n*64;
            }
            if(cost<=budget)entries.insert(key,new CoveragePlan(plan),cost);
        }
    };
    static void paintCoverageFills(QPainter *p,const CoverageFills &fills){
        p->save();p->setPen(Qt::NoPen);
        for(const auto &[color,path]:fills)p->fillPath(path,color);
        p->restore();
    }
    static void paintCoverage(QPainter *p,std::vector<CoverageColor> &colors,bool cull=false){
        const auto device=p->deviceTransform();
        const auto partitions=coveragePartitions(colors,device);
        const QRectF extent(0.,0.,p->device()->width(),p->device()->height());
        paintCoverageFills(p,prepareCoverage(colors,partitions,cull?&device:nullptr,extent));
        colors.clear();
    }
    bool coveragePreview()const{
        return std::any_of(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return g.coverageCount>0;});
    }
    bool coverageDocument()const{
        for(const auto &id:m_order){auto g=m_preparedGroups.constFind(key(id));if(g!=m_preparedGroups.cend()&&g->coverageCount)return true;}
        return false;
    }
    void drawCoverageScene(QPainter *p,const QSet<QString> &hidden={},const QJsonObject &transforms={},const QRegion *dirty=nullptr,bool includePreview=false){
        std::vector<CoverageColor> colors;
        QSet<QString> composed;
        auto draw=[&](const PreparedGroup &g,const QJsonArray &replacement,bool preview){
            const auto transform=replacement.isEmpty()?g.transform:canvas_detail::decodeTransform(replacement);
            const bool visible=groupVisible(p,transform,g.hasBounds,g.bounds,dirty);
            if(visible&&g.contact){
                p->save();p->setWorldTransform(transform,true);
                if(!paintContact(p,g,dirty))qWarning("CPU contact tile paint failed");
                p->restore();
            }
            for(size_t i=0;i<g.primitives.size();++i){
                const auto &d=g.primitives[i];
                // Retain the same coverage input sequence for full and
                // dirty paints; the compositor partitions disjoint support
                // before performing the local path unions.
                if(i<g.coverageCount&&collectCoverage(d,transform,colors))continue;
                if(!visible||preview)continue; // guide overlays are drawn later
                p->save();p->setWorldTransform(transform,true);paintPrepared(p,d,dirty);p->restore();
            }
        };
        auto flush=[&](const QString &layer){
            if(composed.contains(layer))return;
            if(includePreview)for(const auto &g:m_preparedPreview)
                if(g.replacement.isEmpty()&&(g.contact||g.coverageCount)&&g.layer==layer)draw(g,{},true);
            paintCoverage(p,colors,m_cull&&m_reuseTiles);composed.insert(layer);
        };
        auto drawObject=[&](const QString &k,const PreparedGroup &g){
            if(hidden.contains(k)){
                if(includePreview)for(const auto &replacement:m_preparedPreview)
                    if(replacement.replacement==k)draw(replacement,{},false);
                return;
            }
            draw(g,transforms.value(k).toArray(),false);
        };
        QElapsedTimer traversalClock;if(m_measureFrameStages&&!m_hybrid)traversalClock.start();
        // Coverage and contact groups remain unconditional candidates.
        // Explicit preview sources may have moved beyond their old bounds.
        const auto candidates=cpuCandidates(p,dirty,true,previewSceneSlots(hidden,transforms));
        const auto query=canvas_ordered_query_view(candidates.get());
        const auto count=candidates?query.count:size_t(m_order.size());
        const auto slotAt=[&](size_t i){return qsizetype(candidates?query.indices[i]:i);};
        quint64 visited=0;
        size_t position=0;
        for(const auto &layerId:m_layerOrder){
            const auto layer=key(layerId);
            while(position<count){
                const auto k=key(m_order.at(slotAt(position)));
                const auto it=m_preparedGroups.constFind(k);
                if(it==m_preparedGroups.cend()){++position;continue;}
                if(it->layer!=layer)break;
                ++visited;drawObject(k,it.value());++position;
            }
            flush(layer);
        }
        QString remainingLayer;bool remaining=false;
        for(;position<count;++position){
            const auto k=key(m_order.at(slotAt(position)));
            const auto it=m_preparedGroups.constFind(k);
            if(it==m_preparedGroups.cend())continue;
            if(remaining&&remainingLayer!=it->layer)flush(remainingLayer);
            remainingLayer=it->layer;remaining=true;++visited;drawObject(k,it.value());
        }
        if(remaining)flush(remainingLayer);
        if(includePreview)for(const auto &g:m_preparedPreview)
            if(g.replacement.isEmpty()&&(g.contact||g.coverageCount))flush(g.layer);
        recordCpuTraversal(visited,traversalClock);
    }
    void drawCommitted(QPainter *p,const QString &id,const QJsonArray &replacement={},const QRegion *dirty=nullptr){
        if(m_prepare||m_numericScene){
            auto it=m_preparedGroups.constFind(id);
            if(it!=m_preparedGroups.cend()){drawPreparedGroup(p,it.value(),replacement,dirty);return;}
        }
        drawGroup(p,m_groups.value(id),replacement,dirty);
    }
    template<class LoadAsset>
    static void paintDynamic(QPainter *p,const QJsonObject &d,const QRegion *dirty,canvas_media::Cache &images,LoadAsset load){
        if (d.contains("label")) {
            const auto pos = point(d.value("position").toArray(), 0);
            // Presentation labels follow their document anchor, but their
            // glyphs and background stay upright in the display frame.
            p->save();
            const auto linear=p->worldTransform();
            const double degrees=std::atan2(linear.m12(),linear.m11())*180./3.14159265358979323846;
            if(degrees!=0.){
                p->translate(pos);p->rotate(-degrees);p->translate(-pos);
            }
            QFont font = p->font(); font.setPixelSize(std::max(1, int(d.value("size").toDouble(12))));
            p->setFont(font);
            const QString label = d.value("label").toString();
            const auto metrics = p->fontMetrics();
            QRectF r = metrics.boundingRect(label);
            r.moveCenter(pos);
            const QRectF box = r.adjusted(-3,-3,3,3);
            p->setBrush(QColor(255,255,255,238)); p->drawRoundedRect(box,3,3);
            p->setPen(color(d.value("color").toArray())); p->drawText(box, Qt::AlignCenter, label);
            p->restore();
        } else if (d.contains("image")) {
            const auto id = d.value("image").toInteger();
            const auto r=d.value("rect").toArray();
            const QRectF rect(r.at(0).toDouble(),r.at(1).toDouble(),r.at(2).toDouble(),r.at(3).toDouble());
            const auto image=images.getEncoded(id,rect,p->deviceTransform(),[&]{return load(id);});
            p->drawImage(rect,image);
        } else if(d.contains("ribbon")) {
            canvas_ribbon::paint(*p,d.value("ribbon").toArray(),color(d.value("color").toArray()),true,dirty);
        }
    }
    // Experimental mixed scene path: ordered GPU contact nodes with
    // transparent QPainter runs for the existing portable vocabulary.
    // Retained runs are reused during brush motion and untouched mesh nodes
    // never re-upload merely because a viewport or selection changed.
    // The generic resource cache owns shared texture handles. Scene nodes
    // pin visible resources independently of LRU eviction. Both owners
    // live exclusively on the scene graph render thread.
    using RasterTexture=std::shared_ptr<QSGTexture>;
    struct RasterTileNode : QSGSimpleTextureNode {
        explicit RasterTileNode(RasterTexture resource):texture(std::move(resource)){
            setOwnsTexture(false);
            setTexture(texture.get());
        }
    private:
        RasterTexture texture;
    };
    struct HybridRoot : QSGClipNode {
        QHash<QString,QSGNode*> nodes;
        // Charge estimated RGBA storage; native driver allocation and
        // currently visible pinned resources can exceed this LRU budget.
        // One demand pool for both native and raster tiles; no plugin cache.
        canvas_tiles::Cache<SceneTileResource> tiles{64u*1024u*1024u,CANVAS_RASTER_TILE_SIDE};
        // Separate probationary pool: speculative entries cannot evict
        // demand entries. Same generic cache, keys and resource handles.
        canvas_tiles::Cache<RasterTexture> prefetched{4u*1024u*1024u,CANVAS_RASTER_TILE_SIDE};
        CoveragePlanCache coveragePlans;
        CoverageUnionCache coverageUnions;
    };
    QSGNode *updateHybridScene(QSGNode *old){
        auto *root=old?static_cast<HybridRoot*>(old):new HybridRoot;
        root->setIsRectangular(true);root->setClipRect(boundingRect());
        if(!window()||width()<=0.||height()<=0.)return root;
        auto previous=std::exchange(root->nodes,{});
        // Reconcile the ordered scene in place. Detaching every retained
        // node dirties Qt's batching state even on a one-chunk pen update.
        QSGNode *last=nullptr;
        auto retain=[&](const QString &key,auto create){
            QSGNode *node=previous.take(key);
            if(!node)node=create();
            if(!node)return node;
            auto *expected=last?last->nextSibling():root->firstChild();
            if(node!=expected){
                if(node->parent()==root)root->removeChildNode(node);
                if(expected)root->insertChildNodeBefore(node,expected);
                else root->appendChildNode(node);
            }
            last=node;
            root->nodes.insert(key,node);
            return node;
        };
        const auto previewView=m_preview.value("view").toObject();
        const auto view=viewTransform(previewView.isEmpty()?m_view:previewView);
        const double dpr=window()->devicePixelRatio();
        const QSize pixels(qCeil(width()*dpr),qCeil(height()*dpr));
        const auto viewKey=QString::fromUtf8(json(previewView.isEmpty()?m_view:previewView))+"/"+QString::number(pixels.width())+"x"+QString::number(pixels.height());
        const QRect viewport(QPoint(0,0),pixels);
        QRect runBounds;
        bool unbounded=false;
        auto extendBounds=[&](const PreparedGroup &g,const QTransform &transform)->QRectF{
            if(!g.hasBounds||!transform.isAffine()||!view.isAffine()){unbounded=true;return {};}
            const auto b=(transform*view*QTransform::fromScale(dpr,dpr)).mapRect(g.bounds).adjusted(-4,-4,4,4);
            if(!std::isfinite(b.left())||!std::isfinite(b.top())||!std::isfinite(b.right())||!std::isfinite(b.bottom())){unbounded=true;return {};}
            runBounds=runBounds.united(b.intersected(QRectF(viewport)).toAlignedRect());
            return b;
        };
        auto *paper=static_cast<QSGSimpleRectNode*>(retain("paper",[&]{return new QSGSimpleRectNode;}));
        paper->setRect(boundingRect());paper->setColor(fillColor());
        using Paint=std::function<void(QPainter*)>;
        std::vector<Paint> run;
        // Stable paint entries carry conservative bounds and individual
        // content identities. Dynamic overlays deliberately omit these.
        std::vector<std::pair<QRectF,QString>> stable;
        QString runKey;
        int runIndex=0;
        // Budget is frame-wide, not per plugin or per layer. Required
        // rendering, current ink and already-ready resources are exempt.
        const bool optionalBudget=m_rasterInteractive&&!m_drawing;
        QElapsedTimer optionalClock;optionalClock.start();
        size_t optionalCompleted=0;
        const bool prefetch=m_prefetchRequested.exchange(false)&&!m_drawing&&!m_rasterInteractive&&!m_navigating;
        const QPointF prefetchDelta=m_prefetchDelta*dpr;
        // One idle pass, no self-rescheduling. Optional work never runs
        // on the active stroke path or an interactive navigation frame.
        QElapsedTimer prefetchClock;prefetchClock.start();
        size_t prefetchCompleted=0;
        // Flushes may be nested by contact/coverage composition. Attribute
        // inclusive elapsed times separately, not as additive stage totals.
        struct StageTimer {
            std::atomic<quint64> *counter;
            QElapsedTimer clock;
            StageTimer(bool enabled,std::atomic<quint64> &c):counter(enabled?&c:nullptr){if(counter)clock.start();}
            ~StageTimer(){if(counter)counter->fetch_add(quint64(clock.nsecsElapsed()),std::memory_order_relaxed);}
        };
        auto flush=[&]{
            if(run.empty())return;
            StageTimer stage(m_measureFrameStages,m_sceneRasterFlushNs);
            if(m_measureFrameStages)m_sceneRasterEntries.fetch_add(quint64(run.size()),std::memory_order_relaxed);
            const auto index=QString::number(runIndex++);
            const bool stableRun=stable.size()==run.size();
            // The order of scene nodes is reconciled independently of
            // their resource identity. Removing an earlier composition
            // run must not invalidate an unchanged downstream run.
            QString exactSignature;
            if(stableRun)for(const auto &entry:stable){
                const auto &id=entry.second;
                exactSignature+=QString::number(id.size())+":"+id;
            }
            const auto key=stableRun?"raster:stable:"+viewKey+":"+QString::number(dpr,'g',17)+":"+exactSignature
                :"raster:dynamic:"+index+":"+viewKey+":"+runKey;
            const QRect extent=unbounded?viewport:runBounds.intersected(viewport);
            bool tiled=false;
            constexpr int side=CANVAS_RASTER_TILE_SIDE,gutter=CANVAS_RASTER_TILE_GUTTER;
            const bool largeRun=qint64(extent.width())*extent.height()>=side*side||run.size()>=8;
            const double cameraScale=canvas_detail::cameraScale(view);
            if(m_hybridTiles&&!unbounded&&!extent.isEmpty()&&largeRun&&stable.size()==run.size()&&view.isAffine()&&dpr>0.&&std::isfinite(cameraScale)&&cameraScale>0.){
                // Core chooses a stable physical raster scale during zoom.
                // Scale the entire screen coordinate system for planning,
                // then map tile rectangles back for scene presentation.
                const double rasterScale=canvas_render_interactive_scale(cameraScale*dpr,m_zoomPreview&&!m_drawing);
                const double ratio=rasterScale/(cameraScale*dpr);
                // Settled raster content is sampled on the physical pixel
                // lattice, not resampled from a fractional world tile.
                // Keep fractional phase in the raster identity and paint
                // transform; integer pans still retain the same tile keys.
                // Interactive navigation deliberately reuses world tiles.
                const bool exactPhase=!m_rasterInteractive||m_drawing;
                const double rawX=view.dx()*dpr*ratio,rawY=view.dy()*dpr*ratio;
                const double gridX=exactPhase?std::floor(rawX):rawX;
                const double gridY=exactPhase?std::floor(rawY):rawY;
                const double phaseX=exactPhase?rawX-gridX:0.;
                const double phaseY=exactPhase?rawY-gridY:0.;
                const CanvasDamageRect bounds{extent.left()*ratio,extent.top()*ratio,(extent.x()+extent.width())*ratio,(extent.y()+extent.height())*ratio};
                std::vector<CanvasDamageRect> objects;objects.reserve(stable.size());
                for(const auto &entry:stable){
                    const auto &r=entry.first;
                    // Preserve a conservative four-physical-pixel margin
                    // even when approximate raster scale is smaller.
                    const double pad=std::max(0.,4.*(1.-ratio));
                    objects.push_back({r.left()*ratio-pad,r.top()*ratio-pad,r.right()*ratio+pad,r.bottom()*ratio+pad});
                }
                QElapsedTimer planClock;if(m_measureFrameStages)planClock.start();
                std::unique_ptr<CanvasRasterPlan,decltype(&canvas_raster_plan_free)> plan(
                    canvas_raster_plan(bounds,gridX,gridY,objects.data(),objects.size()),canvas_raster_plan_free);
                if(m_measureFrameStages)m_scenePlanNs.fetch_add(quint64(planClock.nsecsElapsed()),std::memory_order_relaxed);
                const auto work=canvas_raster_plan_view(plan.get());
                const auto scaleKey=QString::number(rasterScale,'g',17)+"/"+QString::number(dpr,'g',17)+
                    "/"+QString::number(phaseX,'g',17)+"/"+QString::number(phaseY,'g',17)+
                    "/"+canvas_detail::rasterLinearKey(view,ratio);
                tiled=bool(plan);
                struct TileIdentity{canvas_tiles::Key key;std::string scope;QString node;};
                auto identify=[&](const CanvasRasterWork &w,const size_t *members){
                    const auto &tile=w.tile;
                    QString signature;
                    for(size_t n=0;n<w.member_count;++n){
                        const auto &id=stable[members[w.member_start+n]].second;
                        signature+=QString::number(id.size())+":"+id;
                    }
                    // Nonempty tiles carry unique ordered object identities.
                    // Empty tiles have no such identity; keep their run
                    // ordinal to prevent duplicate retained scene nodes.
                    const auto domain=w.member_count?QStringLiteral("members"):QStringLiteral("empty:")+index;
                    const auto scope=("tile:"+domain+":"+scaleKey+":"+signature).toStdString();
                    const auto tileKey="tile:"+domain+":"+scaleKey+":"+QString::number(qlonglong(tile.key_x))+":"+QString::number(qlonglong(tile.key_y))+":"+signature;
                    return TileIdentity{{tile.key_x,tile.key_y},scope,tileKey};
                };
                std::vector<TileIdentity> identities;identities.reserve(work.count);
                std::vector<uint8_t> cold; cold.reserve(work.count);
                for(size_t i=0;i<work.count;++i){
                    identities.push_back(identify(work.work[i],work.members));
                    const auto &identity=identities.back();
                    cold.push_back(!previous.contains(identity.node)&&!root->tiles.contains(identity.key,identity.scope)&&!root->prefetched.contains(identity.key,identity.scope));
                }
                // A zoom bucket is required paint, not speculative work:
                // declining its cold tiles repaints the complete run at
                // every exact view and never warms that bucket. Keep the
                // optional admission policy for pan-only navigation.
                const bool budgetedRun=optionalBudget&&!m_zoomPreview;
                // Paint each cold strip once, then extract guttered tiles.
                // The core decides membership, batching and ordering;
                // QPainter only executes the resulting raster work.
                std::unique_ptr<CanvasRasterBatches,decltype(&canvas_raster_batches_free)> batches(
                    budgetedRun?nullptr:canvas_raster_batches(plan.get(),cold.data(),cold.size()),canvas_raster_batches_free);
                const auto batchView=canvas_raster_batches_view(batches.get());
                auto paintStrip=[&](const CanvasRasterTile &tile,size_t count,const size_t *members,size_t memberCount){
                    QImage image(int(count)*side+2*gutter,side+2*gutter,QImage::Format_ARGB32_Premultiplied);
                    if(image.isNull())return image;
                    image.setDevicePixelRatio(dpr);image.fill(Qt::transparent);
                    QPainter painter(&image);
                    painter.setRenderHint(QPainter::Antialiasing);painter.setRenderHint(QPainter::SmoothPixmapTransform);
                    const QTransform tileView(view.m11()*ratio,view.m12()*ratio,view.m21()*ratio,view.m22()*ratio,
                        (gutter-double(tile.key_x)*side+phaseX)/dpr,(gutter-double(tile.key_y)*side+phaseY)/dpr);
                    painter.setWorldTransform(tileView,true);
                    for(size_t n=0;n<memberCount;++n)run[members[n]](&painter);
                    painter.end();
                    return image;
                };
                // Materialize at most one strip, only on an actual miss.
                // No viewport-sized staging array and no prepainting a hit.
                size_t batchIndex=0;
                QImage strip;
                bool attemptedStrip=false;
                auto rasterTile=[&](size_t i){
                    while(batchIndex<batchView.count&&i>=batchView.work[batchIndex].first+batchView.work[batchIndex].count){
                        ++batchIndex;strip={};attemptedStrip=false;
                    }
                    if(batchIndex<batchView.count){
                        const auto &b=batchView.work[batchIndex];
                        if(i>=b.first&&i<b.first+b.count){
                            if(!attemptedStrip){
                                attemptedStrip=true;
                                strip=paintStrip(work.work[b.first].tile,b.count,batchView.members+b.member_start,b.member_count);
                            }
                            if(!strip.isNull())return b.count==1?strip:strip.copy(int(i-b.first)*side,0,side+2*gutter,side+2*gutter);
                        }
                    }
                    const auto &w=work.work[i];
                    return paintStrip(w.tile,1,work.members+w.member_start,w.member_count);
                };
                auto acquireTexture=[&](size_t i){
                    const auto &identity=identities[i];
                    bool hit=false;
                    auto texture=root->tiles.acquire(identity.key,identity.scope,[&]()->std::optional<std::pair<SceneTileResource,size_t>>{
                        if(const auto *prepared=root->prefetched.get(identity.key,identity.scope)){
                            auto resource=*prepared;
                            root->prefetched.remove(identity.key,identity.scope);
                            ++m_hybridPrefetchHits;
                            return std::make_pair(SceneTileResource{std::move(resource)},size_t(side+2*gutter)*size_t(side+2*gutter)*4);
                        }
                        auto image=rasterTile(i);
                        if(image.isNull())return std::nullopt;
                        ++m_hybridTileRasters;
                        const auto bytes=size_t(image.sizeInBytes());
                        RasterTexture resource(window()->createTextureFromImage(image));
                        if(!resource)return std::nullopt;
                        ++m_hybridTextureUploads;
                        return std::make_pair(SceneTileResource{std::move(resource)},bytes);
                    },&hit);
                    if(hit){++m_hybridTileHits;++m_hybridTextureReuses;}
                    if(texture)if(auto *raster=std::get_if<RasterTexture>(&*texture))return std::optional<RasterTexture>{*raster};
                    return std::optional<RasterTexture>{};
                };
                // Stage all required resources before publishing nodes.
                // A budget refusal or allocation failure falls back to
                // complete paint, never holes or duplicated translucent
                // paint. Cold zoom tiles are batched and cached for reuse.
                std::vector<RasterTexture> ready;
                if(tiled){
                    ready.resize(work.count);
                    for(size_t i=0;i<work.count;++i){
                        const auto &identity=identities[i];
                        if(previous.contains(identity.node))continue;
                        if(budgetedRun&&!root->tiles.contains(identity.key,identity.scope)&&!root->prefetched.contains(identity.key,identity.scope)){
                            if(!canvas_render_optional_work_allowed(uint64_t(optionalClock.nsecsElapsed()),optionalCompleted,1)){
                                tiled=false;++m_hybridBudgetFallbacks;break;
                            }
                            ++optionalCompleted;
                        }
                        auto texture=acquireTexture(i);
                        if(!texture){tiled=false;break;}
                        ready[i]=std::move(*texture);
                    }
                }
                if(tiled)for(size_t i=0;i<work.count;++i){
                    const auto &tile=work.work[i].tile;const auto &identity=identities[i];
                    if(previous.contains(identity.node))++m_hybridTileHits;
                    auto *node=static_cast<QSGSimpleTextureNode*>(retain(identity.node,[&]()->QSGNode*{
                        if(!ready[i])return nullptr;
                        auto *node=new RasterTileNode(ready[i]);
                        node->setSourceRect(QRectF(gutter,gutter,side,side));
                        return node;
                    }));
                    if(node){
                        node->setRect(QRectF(tile.screen_x/(dpr*ratio),tile.screen_y/(dpr*ratio),side/(dpr*ratio),side/(dpr*ratio)));
                        node->setFiltering(QSGTexture::Linear);
                    }
                }
                if(tiled&&prefetch&&canvas_render_optional_work_allowed(uint64_t(prefetchClock.nsecsElapsed()),prefetchCompleted,1)){
                    const CanvasDamageRect fullView{0.,0.,double(pixels.width()),double(pixels.height())};
                    std::unique_ptr<CanvasRasterPlan,decltype(&canvas_raster_plan_free)> lead(
                        canvas_raster_prefetch_plan(fullView,gridX,gridY,prefetchDelta.x(),prefetchDelta.y(),objects.data(),objects.size()),canvas_raster_plan_free);
                    const auto candidates=canvas_raster_plan_view(lead.get());
                    for(size_t i=0;i<candidates.count;++i){
                        const auto &w=candidates.work[i];
                        const auto identity=identify(w,candidates.members);
                        if(root->tiles.contains(identity.key,identity.scope)||root->prefetched.contains(identity.key,identity.scope))continue;
                        if(!canvas_render_optional_work_allowed(uint64_t(prefetchClock.nsecsElapsed()),prefetchCompleted,1))break;
                        ++prefetchCompleted;
                        auto image=paintStrip(w.tile,1,candidates.members+w.member_start,w.member_count);
                        if(image.isNull())continue;
                        RasterTexture texture(window()->createTextureFromImage(image));
                        if(!texture)continue;
                        root->prefetched.put(identity.key,std::move(texture),size_t(image.sizeInBytes()),identity.scope);
                        ++m_hybridPrefetchPrepared;
                    }
                }
            }
            if(!tiled&&!extent.isEmpty())retain(key,[&]()->QSGNode*{
                QElapsedTimer paintClock;paintClock.start();
                QImage image(extent.size(),QImage::Format_ARGB32_Premultiplied);
                if(image.isNull())return nullptr;
                image.setDevicePixelRatio(dpr);image.fill(Qt::transparent);
                QPainter painter(&image);
                painter.setRenderHint(QPainter::Antialiasing);painter.setRenderHint(QPainter::SmoothPixmapTransform);
                painter.setWorldTransform(view*QTransform::fromTranslate(-extent.x()/dpr,-extent.y()/dpr),true);
                for(auto &paint:run)paint(&painter);
                painter.end();
                ++m_hybridFullRasterBuilds;
                m_hybridFullRasterPaintNs.fetch_add(quint64(paintClock.nsecsElapsed()),std::memory_order_relaxed);
                auto *texture=window()->createTextureFromImage(image);
                if(!texture)return nullptr;
                auto *node=new QSGSimpleTextureNode;
                node->setTexture(texture);node->setOwnsTexture(true);
                node->setRect(QRectF(extent.x()/dpr,extent.y()/dpr,extent.width()/dpr,extent.height()/dpr));node->setFiltering(QSGTexture::Nearest);
                return node;
            });
            run.clear();stable.clear();runKey.clear();runBounds={};unbounded=false;
        };
        // Admission is bounded for the entire committed scene, not per
        // stroke. Live drawing reserves its own two-target working set.
        // Use the same pixel grid and pigment precision at pen-up.
        size_t committedTargetBudget=32u*1024u*1024u;
        auto mesh=[&](const QString &key,const PreparedGroup &g,const QTransform &transform){
            flush();
            const bool live=key.startsWith("preview:");
            const bool visible=!g.hasBounds||!transform.isAffine()||!view.isAffine()||
                (transform*view).mapRect(g.bounds).adjusted(-4.,-4.,4.,4.).intersects(boundingRect());
            // Preserve the raster/contact boundary (flush above) even
            // when no fragment from this standalone contact can be seen.
            // Keep the exhaustive reference and culling instrumentation
            // paths intact; use the conservative native mesh footprint.
            if(!live&&m_hybridTiles&&m_contactCull&&!m_measureContactCull&&g.hasBounds&&transform.isAffine()&&view.isAffine()){
                const auto b=(transform*view).mapRect(g.bounds.united(g.committedContactBounds)).adjusted(-4.,-4.,4.,4.);
                if(std::isfinite(b.left())&&std::isfinite(b.top())&&std::isfinite(b.right())&&std::isfinite(b.bottom())&&!b.intersects(boundingRect()))return;
            }
            const auto bytes=pixels.width()>0&&pixels.height()>0?canvas_contact_accumulation_bytes(
                uint32_t(pixels.width()),uint32_t(pixels.height()),8,std::min(committedTargetBudget,size_t(32u*1024u*1024u))):0;
            const bool admit=!live&&visible&&g.contact->meshes.size()>=4&&bytes>0;
            if(live||admit){
                if(admit)committedTargetBudget-=bytes;
                auto *node=static_cast<AccumulatedContactNode*>(retain("accumulated:"+key,[&]{return new AccumulatedContactNode(window(),live?m_contactAccumulationCheckpoint:nullptr,m_contactAccumulationCulled,m_contactTargetAllocations);}));
                node->sync(g.contact,transform*view,boundingRect(),dpr,m_contactCull,live&&m_contactReferenceReplay);
                if(m_measureContactCull)m_contactVisibleChunks.fetch_add(node->visibleChunks());
                return;
            }
            auto *node=static_cast<TexturedContactNode*>(retain("contact:"+key,[]{return new TexturedContactNode;}));
            node->sync(g.contact,transform*view,boundingRect(),m_contactCull);
            if(m_measureContactCull)m_contactVisibleChunks.fetch_add(node->visibleChunks());
        };
        QSet<QString> hidden;
        for(const auto &id:m_preview.value("hidden_objects").toArray())hidden.insert(key(id));
        const auto transforms=m_preview.value("object_transforms").toObject();
        const auto frame=QString::number(++m_hybridFrame);
        // Preserve the existing highlighter policy: union same-layer
        // coverage after all ordinary content in that layer.
        struct CoverageInput{const PreparedGroup *group;QTransform transform;QString identity;};
        std::vector<CoverageInput> coverage;
        QString coverageKey;
        bool coverageStable=true;
        const bool unionPreview=coveragePreview();
        QSet<QString> composedPreviewLayers;
        auto flushCoverage=[&]{
            StageTimer stage(m_measureFrameStages,m_sceneCoverageFlushNs);
            if(coverage.empty())return;
            runKey+="coverage:"+coverageKey;
            QRectF bounds;
            for(const auto &[g,t,identity]:coverage)bounds=bounds.united(extendBounds(*g,t));
            if(coverageStable)stable.emplace_back(bounds,"coverage:"+coverageKey);
            // The same coverage operation may be requested by several
            // cold strips/tiles. Compile its ordered vector union once per
            // device linear transform within this frame. Keep unsupported
            // primitives on the ordinary paint path, in original order.
            // The compiled result is shared by all strips in this frame.
            // Filter against the entire device viewport plus complete
            // lattice tiles and prefetch reach, never the first strip.
            const auto visibilityDevice=view*QTransform::fromScale(dpr,dpr);
            const double scale=canvas_detail::cameraScale(view)*dpr;
            const double rasterScale=canvas_render_interactive_scale(scale,m_zoomPreview&&!m_drawing);
            const double ratio=rasterScale/scale;
            const bool cullComponents=m_cull&&m_hybridTiles&&visibilityDevice.isAffine()&&std::isfinite(ratio)&&ratio>0.;
            const double margin=cullComponents?(2.*CANVAS_RASTER_TILE_SIDE+2.*CANVAS_RASTER_TILE_GUTTER+8.)/std::min(1.,ratio):0.;
            const auto visibilityExtent=QRectF(viewport).adjusted(-margin,-margin,margin,margin);
            run.push_back([this,root,items=std::move(coverage),compiled=std::optional<QTransform>{},
                fills=CoveragePlan{},fallback=std::vector<std::pair<const PreparedPrimitive*,QTransform>>{},
                cullComponents,visibilityDevice,visibilityExtent](QPainter *p) mutable {
                const auto device=coverageDevice(p->deviceTransform());
                if(!compiled||*compiled!=device){
                    std::vector<CoverageColor> colors;
                    fallback.clear();
                    for(const auto &[g,t,identity]:items)for(size_t i=0;i<g->coverageCount&&i<g->primitives.size();++i){
                        const auto member=identity.isEmpty()?QString{}:identity+"/"+QString::number(qulonglong(i));
                        if(!collectCoverage(g->primitives[i],t,colors,member))fallback.emplace_back(&g->primitives[i],t);
                    }
                    const auto partitions=coveragePartitions(colors,device);
                    auto combined=std::make_shared<CoverageFills>();
                    for(size_t i=0;i<colors.size();++i)for(const auto &component:partitions[i]){
                        if(cullComponents&&!coverageComponentVisible(colors[i],component,visibilityDevice,visibilityExtent))continue;
                        const auto key=coverageComponentKey(colors[i],component);
                        auto local=key.isEmpty()?CoveragePlan{}:root->coveragePlans.get(key);
                        if(local)++m_hybridCoverageReuses;
                        else{
                            local=std::make_shared<const CoverageFills>(prepareCoverageComponent(colors[i],component,&root->coverageUnions));
                            if(!key.isEmpty())root->coveragePlans.put(key,local);
                            ++m_hybridCoverageCompiles;
                        }
                        combined->insert(combined->end(),local->begin(),local->end());
                    }
                    fills=std::move(combined);
                    compiled=device;
                }else ++m_hybridCoverageReuses;
                for(const auto &[primitive,t]:fallback){
                    p->save();p->setWorldTransform(t,true);paintPrepared(p,*primitive);p->restore();
                }
                paintCoverageFills(p,*fills);
            });
            coverage.clear();coverageKey.clear();coverageStable=true;
        };
        struct PendingContact{QString key;const PreparedGroup *group;QTransform transform;};
        std::vector<PendingContact> contactRun;
        size_t contactRunIndex=0;
        auto flushContacts=[&]{
            StageTimer stage(m_measureFrameStages,m_sceneContactFlushNs);
            if(contactRun.empty())return;
            const auto scope="contact-run:"+contactRun.front().group->layer+":"+QString::number(qulonglong(contactRunIndex++));
            // Short runs do not amortize allocating an offscreen tile.
            // Live or non-cacheable geometry retains its existing executor.
            if(contactRun.size()<3){
                for(const auto &entry:contactRun)mesh(entry.key,*entry.group,entry.transform);
            }else{
                flush();
                std::vector<ContactRunNode::Member> members;members.reserve(contactRun.size());
                for(const auto &entry:contactRun){
                    members.push_back({{entry.key.toULongLong(),entry.group->generation},entry.group->contact,entry.group->committedContactBounds});
                }
                auto *node=static_cast<ContactRunNode*>(retain(scope,[&]{return new ContactRunNode(window(),&root->tiles,m_contactRunCounters);}));
                node->sync(std::move(members),scope,contactRun.front().transform,view,boundingRect(),dpr,m_rasterInteractive&&!m_drawing,m_zoomPreview&&!m_drawing);
            }
            contactRun.clear();
        };
        auto drawGroupInOrder=[&](const QString &nodeKey,const PreparedGroup &g,const QTransform &transform,const QString &signature,bool cacheable){
            if(g.contact){
                bool validId=false;nodeKey.toULongLong(&validId);
                if(cacheable&&validId&&g.hasBounds&&transform.isAffine()){
                    if(!contactRun.empty()&&(contactRun.back().group->layer!=g.layer||contactRun.back().transform!=transform))flushContacts();
                    contactRun.push_back({nodeKey,&g,transform});
                }else{flushContacts();mesh(nodeKey,g,transform);}
                return;
            }
            flushContacts();
            if(g.coverageCount){coverage.push_back({&g,transform,cacheable?signature:QString{}});coverageKey+=signature+";";coverageStable=coverageStable&&cacheable;}
            if(g.primitives.size()>g.coverageCount){
                runKey+=signature+";";
                const auto bounds=extendBounds(g,transform);
                if(cacheable)stable.emplace_back(bounds,signature);
                run.push_back([this,g=&g,transform](QPainter *p){
                    p->save();p->setWorldTransform(transform,true);
                    for(size_t i=g->coverageCount;i<g->primitives.size();++i)paintPrepared(p,g->primitives[i]);
                    p->restore();
                });
            }
        };
        // Walk authoritative visible layers, including empty layers.
        // A newly drawn contact belongs at the end of its active layer,
        // before that layer's coverage and before every higher layer.
        auto finishLayer=[&](const QString &id){
            if(composedPreviewLayers.contains(id))return;
            flushContacts();
            for(size_t i=0;i<m_preparedPreview.size();++i){
                const auto &g=m_preparedPreview[i];
                if(!g.replacement.isEmpty()||g.layer!=id)continue;
                if(g.contact)mesh("preview:"+id+":"+QString::number(qulonglong(i)),g,g.transform);
                else if(g.coverageCount){coverage.push_back({&g,g.transform,{}});coverageKey+="preview"+frame;coverageStable=false;}
            }
            flushCoverage();composedPreviewLayers.insert(id);
        };
        quint64 visited=0;
        auto drawObject=[&](const QString &k,const PreparedGroup &g){
            ++visited;
            if(hidden.contains(k)){
                size_t fragment=0;
                for(const auto &replacement:m_preparedPreview)if(replacement.replacement==k){
                    const auto fragmentKey="replacement:"+k+":"+QString::number(qulonglong(fragment++));
                    drawGroupInOrder(fragmentKey,replacement,replacement.transform,fragmentKey+":"+frame,false);
                }
                return;
            }
            const auto replacement=transforms.value(k).toArray();
            const auto transform=replacement.isEmpty()?g.transform:canvas_detail::decodeTransform(replacement);
            drawGroupInOrder(k,g,transform,k+"/"+QString::number(g.generation)+QString::fromUtf8(json(replacement)),replacement.isEmpty());
        };
        QElapsedTimer traversalClock;if(m_measureFrameStages)traversalClock.start();
        // Query a conservative world AABB of the full device viewport
        // plus complete lattice tiles and the optional leading prefetch band.
        // Direct-paint comparison retains exhaustive traversal. Contact
        // and coverage barriers are unconditional candidates; changed
        // preview sources and their successors are explicitly included.
        SceneQuery candidates(nullptr,canvas_ordered_query_free);
        if(m_sceneBounds&&m_cull&&m_hybridTiles){
            const double scale=canvas_detail::cameraScale(view)*dpr;
            const double rasterScale=canvas_render_interactive_scale(scale,m_zoomPreview&&!m_drawing);
            const double ratio=rasterScale/scale;
            if(std::isfinite(ratio)&&ratio>0.){
                const double margin=(2.*CANVAS_RASTER_TILE_SIDE+2.*CANVAS_RASTER_TILE_GUTTER+8.)/std::min(1.,ratio);
                candidates=sceneCandidates(view*QTransform::fromScale(dpr,dpr),QRectF(viewport),margin,true,previewSceneSlots(hidden,transforms));
            }
        }
        const auto query=canvas_ordered_query_view(candidates.get());
        const auto count=candidates?query.count:size_t(m_order.size());
        const auto slotAt=[&](size_t i){return qsizetype(candidates?query.indices[i]:i);};
        size_t position=0;
        for(const auto &layerId:m_layerOrder){
            const auto current=key(layerId);
            while(position<count){
                const auto k=key(m_order.at(slotAt(position)));
                const auto it=m_preparedGroups.constFind(k);
                if(it==m_preparedGroups.cend()){++position;continue;}
                if(it->layer!=current)break;
                drawObject(k,it.value());++position;
            }
            finishLayer(current);
        }
        // An older/incomplete packet must not drop document content.
        QString remainingLayer;bool remaining=false;
        for(;position<count;++position){
            const auto k=key(m_order.at(slotAt(position)));const auto it=m_preparedGroups.constFind(k);
            if(it==m_preparedGroups.cend())continue;
            if(remaining&&remainingLayer!=it->layer)finishLayer(remainingLayer);
            remainingLayer=it->layer;remaining=true;drawObject(k,it.value());
        }
        if(remaining)finishLayer(remainingLayer);
        flushContacts();
        if(m_measureFrameStages){
            m_sceneVisited.fetch_add(visited,std::memory_order_relaxed);
            m_sceneTraversalNs.fetch_add(quint64(traversalClock.nsecsElapsed()),std::memory_order_relaxed);
        }
        for(const auto &g:m_preparedPreview)if(g.replacement.isEmpty()&&(g.contact||g.coverageCount)&&!composedPreviewLayers.contains(g.layer))
            finishLayer(g.layer);
        flush();
        if(!m_preview.value("replace_overlay").toBool())for(const auto &g:m_preparedOverlay){
            if(g.primitives.empty())continue;
            extendBounds(g,g.transform);
            runKey+="overlay"+frame;run.push_back([this,g=&g](QPainter *p){drawPreparedGroup(p,*g);});
        }
        for(size_t i=0;i<m_preparedPreview.size();++i){
            const auto &g=m_preparedPreview[i];
            if(!g.replacement.isEmpty())continue;
            if(g.contact)continue; // already composed within its active layer
            const size_t skip=unionPreview?g.coverageCount:0;
            if(g.primitives.size()<=skip)continue;
            extendBounds(g,g.transform);
            runKey+="preview"+frame;
            run.push_back([this,g=&g,skip](QPainter *p){
                p->save();p->setWorldTransform(g->transform,true);
                for(size_t n=skip;n<g->primitives.size();++n)paintPrepared(p,g->primitives[n]);
                p->restore();
            });
        }
        if(!m_drawing&&!m_hover.value("groups").toArray().isEmpty()){
            for(const auto &value:m_hover.value("groups").toArray()){
                const auto g=prepareGroup(value.toObject());extendBounds(g,g.transform);
            }
            runKey+="hover"+frame;
            run.push_back([this](QPainter *p){for(const auto &g:m_hover.value("groups").toArray())drawGroup(p,g.toObject());});
        }
        flush();
        for(auto *node:previous){root->removeChildNode(node);delete node;}
        return root;
    }
    // Select the native backend from Qt's graphics capabilities, once per
    // item lifetime. There is no persisted renderer selection or feature flag.
    const bool m_hybrid=qEnvironmentVariable("QT_QUICK_BACKEND")!="software"
        &&QQuickWindow::sceneGraphBackend()!="software"
        &&QQuickWindow::graphicsApi()!=QSGRendererInterface::Software;
    quint64 m_hybridSerial=0,m_hybridFrame=0,m_hybridGroupGeneration=0;
    bool m_hybridTiles=true;
    bool m_contactCull=true,m_measureContactCull=false;
    // Only the in-process parity benchmark can force direct reference replay.
    // Application rendering always uses automatic accumulation admission.
    bool m_contactReferenceReplay=false;
    std::shared_ptr<std::atomic<size_t>> m_contactAccumulationCheckpoint=std::make_shared<std::atomic<size_t>>(0);
    std::shared_ptr<std::atomic<size_t>> m_contactAccumulationCulled=std::make_shared<std::atomic<size_t>>(0);
    std::shared_ptr<std::atomic<size_t>> m_contactTargetAllocations=std::make_shared<std::atomic<size_t>>(0);
    std::atomic<size_t> m_contactVisibleChunks{0};
    std::shared_ptr<ContactRunCounters> m_contactRunCounters=std::make_shared<ContactRunCounters>();
    std::atomic<quint64> m_hybridTileHits{0},m_hybridTileRasters{0};
    std::atomic<quint64> m_hybridTextureUploads{0},m_hybridTextureReuses{0},m_hybridBudgetFallbacks{0};
    std::atomic<quint64> m_hybridFullRasterBuilds{0},m_hybridFullRasterPaintNs{0};
    // Benchmark-only stage attribution; counters are collected on the
    // scene render thread and sampled around the actual frame readback.
    bool m_measureFrameStages=false;
    std::atomic<quint64> m_sceneVisited{0},m_sceneTraversalNs{0},m_sceneRasterFlushNs{0},
        m_sceneContactFlushNs{0},m_sceneCoverageFlushNs{0},m_scenePlanNs{0},m_sceneRasterEntries{0};
    std::atomic<quint64> m_hybridCoverageCompiles{0},m_hybridCoverageReuses{0};
    std::atomic<quint64> m_hybridPrefetchPrepared{0},m_hybridPrefetchHits{0};
    QString m_graphitePath;
    InputAdapter m_input;
    QJsonArray m_profile;
    bool m_profileLoaded=false;
    Qt::MouseButton m_mouseButton=Qt::NoButton;
    qint64 m_pointerDeviceId=0;
    bool m_touchContacts=false,m_touchBlocked=false;
    QPointer<QQuickWindow> m_window;
    QPointer<QQuickItem> m_inputExclusion,m_secondaryInputExclusion,m_auxiliaryInputExclusion;
    std::optional<qint64> m_uiTabletDevice;
    QVariantList m_tools;
    static constexpr size_t parameterPreviewBudget=16u*1024u*1024u;
    QThreadPool m_previewWorkers;
    bool m_previewInFlight=false;
    std::shared_ptr<std::atomic_bool> m_previewCancel;
    canvas_tiles::Cache<QVariantMap> m_parameterPreviews{parameterPreviewBudget,int(canvas_tiles::side),64};
    QString m_tool, m_gestureTool, m_error;
    QJsonObject m_gestureInvocation;
    QVariantMap m_interaction;
    QHash<QString,QJsonObject> m_groups;
    QHash<QString,PreparedGroup> m_preparedGroups;
    std::unique_ptr<CanvasOrderedBounds,decltype(&canvas_ordered_bounds_free)> m_sceneBounds{nullptr,canvas_ordered_bounds_free};
    QHash<QString,qsizetype> m_sceneSlots;
    std::vector<PreparedGroup> m_preparedPreview,m_preparedOverlay;
    bool m_numericScene=true,m_partialFrames=true;
    quint64 m_partialFrameUpdates=0,m_partialFramePixels=0;
    bool m_prepare=true,m_reusePan=true,m_compactScene=true,m_damagePreview=true;
    quint64 m_damageReuses=0,m_committedRepairs=0;
    bool m_repairCommitted=true;
    quint64 m_panReuses=0;
    canvas_media::Cache m_images;
    QImage m_cache,m_referenceEdit;
    canvas_tiles::Cache<QImage> m_viewCache{24u*1024u*1024u,int(canvas_tiles::side),8};
    canvas_tiles::Cache<QImage> m_worldTiles{8u*1024u*1024u};
    // Transient live checkpoints only. Committed content uses m_cache and
    // m_worldTiles; no second committed renderer or persistent cache.
    canvas_tiles::Cache<CpuContactResource> m_cpuContactPrefixTiles{8u*1024u*1024u,128};
    size_t m_cpuContactStableDraws=0,m_cpuContactPrefixReuses=0,m_cpuContactSceneReuses=0;
    QTransform m_tileAnchor;
    bool m_tileAnchorValid=false,m_reuseTiles=true;
    quint64 m_worldTileReuses=0,m_worldTileInvalidations=0;
    bool m_reuseViews=true;
    quint64 m_viewReuses=0;
    QTransform m_cacheTransform;
    qsizetype m_cachedCount=0;
    bool m_uniformCoverage=false;
    QJsonArray m_order, m_liveIds, m_overlay, m_layerOrder;
    std::vector<CanvasPointerSample> m_samples;
    QJsonObject m_view, m_preview, m_hover;
    QString m_viewPreference;
    QTimer m_frame, m_save, m_hold,m_zoomSettle,m_prefetchIdle;
    QPointF m_prefetchDelta;
    std::atomic<bool> m_prefetchRequested{false};
    bool m_zoomPreview=false,m_rasterInteractive=false;
    QPointF m_holdOrigin;
    QPointF m_penHoverPosition;
    bool m_penHoverValid=false,m_radialButtonLatched=false;
    bool m_holdMoved=false;
    int m_navCount=0;
    double m_precision=1.;
    bool m_cull=true;
    qint64 m_epoch=0;
    size_t m_sent=0;
    QJsonObject m_navBase;
    QPointF m_navCenter;
    double m_navSpan=1,m_navAngle=0.;
    QList<qint64> m_navIds;
    bool m_rotationEnabled=true,m_navRotationAcquired=false;
    bool m_open=false, m_drawing=false, m_tablet=false, m_navigating=false, m_fingerDraw=false, m_touchDrawing=false;
};
