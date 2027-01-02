#pragma once
#include "path_paint.h"
#include "canvas_build_revision.h"
#include "canvas_paper.h"
#include "file_import.h"
#include "canvas_app.h"
#include <array>
#include "ribbon_raster.h"
#include "media_cache.h"
#include "page_export.h"
#include "tile_cache.h"
#include "frame_damage.h"
#include "input_adapter.h"
#include "gesture_session.h"
#include "page_swipe.h"
#include "zoom_landmarks.h"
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
#include <QEventLoop>
#include <QFile>
#include <QSaveFile>
#include <QFileInfo>
#include <QTextStream>
#include <vector>
#include <memory>
#include <map>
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
#include <QMimeDatabase>
#ifdef Q_OS_ANDROID
#include <QJniObject>
#include <QCoreApplication>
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
// Ask a plugin's Rust part. The answer has `ok`, and either `value` or `error`.
inline QJsonObject pluginRequest(const char *id,const QVariantMap &input={}) {
    return object(canvas_plugin_request(id,payload(input).constData()));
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
    Q_PROPERTY(QVariantMap documentPaint READ documentPaint NOTIFY documentPaintChanged)
    Q_PROPERTY(QVariantMap paletteDrawingDefaults READ paletteDrawingDefaults WRITE setPaletteDrawingDefaults)
    Q_PROPERTY(QQuickItem* inputExclusion READ inputExclusion WRITE setInputExclusion)
    Q_PROPERTY(QQuickItem* secondaryInputExclusion READ secondaryInputExclusion WRITE setSecondaryInputExclusion)
    Q_PROPERTY(QString toolPopupCapability READ toolPopupCapability WRITE setToolPopupCapability)
    Q_PROPERTY(QJSValue extensionInputHitTest READ extensionInputHitTest WRITE setExtensionInputHitTest)
    Q_PROPERTY(QJSValue extensionPasteHandler READ extensionPasteHandler WRITE setExtensionPasteHandler)
    Q_PROPERTY(QJSValue extensionContextProvider READ extensionContextProvider WRITE setExtensionContextProvider)
    Q_PROPERTY(QJSValue extensionDestinationHandler READ extensionDestinationHandler WRITE setExtensionDestinationHandler)
    Q_PROPERTY(QQuickItem* auxiliaryInputExclusion READ auxiliaryInputExclusion WRITE setAuxiliaryInputExclusion)
    Q_PROPERTY(QVariantList tools READ tools NOTIFY toolsChanged)
    Q_PROPERTY(QString tool READ tool WRITE setTool NOTIFY toolChanged)
    Q_PROPERTY(QVariantMap interaction READ interaction NOTIFY interactionChanged)
    Q_PROPERTY(bool canUndo READ canUndo NOTIFY historyAvailabilityChanged)
    Q_PROPERTY(bool canRedo READ canRedo NOTIFY historyAvailabilityChanged)
    Q_PROPERTY(QVariantList documentToItem READ documentToItem NOTIFY documentToItemChanged)
    Q_PROPERTY(QString inlineHiddenObject READ inlineHiddenObject WRITE setInlineHiddenObject)
    Q_PROPERTY(QQuickItem* inlineInputExclusion READ inlineInputExclusion WRITE setInlineInputExclusion)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
    Q_PROPERTY(bool quickDraw READ quickDraw WRITE setQuickDraw NOTIFY quickDrawChanged)
    Q_PROPERTY(bool fingerDraw READ fingerDraw WRITE setFingerDraw NOTIFY fingerDrawChanged)
    Q_PROPERTY(bool threeFingerPageSwipe READ threeFingerPageSwipe WRITE setThreeFingerPageSwipe NOTIFY threeFingerPageSwipeChanged)
    Q_PROPERTY(QVariantList bindings READ bindings NOTIFY bindingsChanged)
    Q_PROPERTY(double viewScale READ viewScale NOTIFY viewScaleChanged)
    Q_PROPERTY(bool snapViewZoom READ snapViewZoom WRITE setSnapViewZoom NOTIFY snapViewZoomChanged)
    Q_PROPERTY(bool snapViewPan READ snapViewPan WRITE setSnapViewPan NOTIFY snapViewPanChanged)
    Q_PROPERTY(QVariantList viewPanGuides READ viewPanGuides NOTIFY viewPanGuidesChanged)
    Q_PROPERTY(bool viewZoomGestureActive READ viewZoomGestureActive NOTIFY viewZoomGestureChanged)
    Q_PROPERTY(QPointF viewZoomGestureCenter READ viewZoomGestureCenter NOTIFY viewZoomGestureChanged)
    Q_PROPERTY(double viewGuideRadius READ viewGuideRadius NOTIFY viewZoomGestureChanged)
    Q_PROPERTY(bool viewZoomGestureMoved READ viewZoomGestureMoved NOTIFY viewZoomGestureChanged)
    Q_PROPERTY(bool viewZoomSnapLatched READ viewZoomSnapLatched NOTIFY viewZoomGestureChanged)
    Q_PROPERTY(QVariantList viewZoomGuides READ viewZoomGuides CONSTANT)
    Q_PROPERTY(bool rotationEnabled READ rotationEnabled WRITE setRotationEnabled NOTIFY rotationEnabledChanged)
    Q_PROPERTY(bool snapViewRotation READ snapViewRotation WRITE setSnapViewRotation NOTIFY snapViewRotationChanged)
    Q_PROPERTY(double viewRotation READ viewRotation NOTIFY viewRotationChanged)
    Q_PROPERTY(bool viewRotationGestureActive READ viewRotationGestureActive NOTIFY viewRotationGestureChanged)
    Q_PROPERTY(QPointF viewRotationGestureCenter READ viewRotationGestureCenter NOTIFY viewRotationGestureChanged)
    Q_PROPERTY(double viewRotationGestureStart READ viewRotationGestureStart NOTIFY viewRotationGestureChanged)
    Q_PROPERTY(bool viewRotationSnapLatched READ viewRotationSnapLatched NOTIFY viewRotationGestureChanged)
    Q_PROPERTY(bool gpuTexturesActive READ gpuTexturesActive CONSTANT)
    Q_PROPERTY(QString contactPath READ contactPath NOTIFY contactPathChanged)
    Q_PROPERTY(QString rendererVersion READ rendererVersion CONSTANT)
    Q_PROPERTY(bool diagnosticRecording READ diagnosticRecording NOTIFY diagnosticChanged)
    Q_PROPERTY(bool diagnosticAvailable READ diagnosticAvailable NOTIFY diagnosticChanged)
    Q_PROPERTY(bool diagnosticPartial READ diagnosticPartial NOTIFY diagnosticChanged)
    Q_PROPERTY(QVariantList savedDestinations READ savedDestinations NOTIFY savedDestinationsChanged)
    Q_PROPERTY(QVariantMap notebookPages READ notebookPages NOTIFY notebookPagesChanged)
    Q_PROPERTY(QString notebookName READ notebookName NOTIFY notebookChanged)
    Q_PROPERTY(QString notebookStatus READ notebookStatus NOTIFY notebookStatusChanged)
    Q_PROPERTY(QVariantList recentNotebooks READ recentNotebooks NOTIFY notebookLibraryChanged)
    Q_PROPERTY(QVariantList availableNotebooks READ availableNotebooks NOTIFY notebookLibraryChanged)
    Q_PROPERTY(bool pageExportBusy READ pageExportBusy NOTIFY pageExportBusyChanged)
    Q_PROPERTY(bool fileImportBusy READ fileImportBusy NOTIFY fileImportBusyChanged)
    Q_PROPERTY(QVariantMap pagePaperStyle READ pagePaperStyle NOTIFY paperStyleChanged)
    Q_PROPERTY(qreal systemBottomInset READ systemBottomInset NOTIFY systemBottomInsetChanged)
    Q_PROPERTY(QColor effectivePaperColor READ effectivePaperColor NOTIFY paperAppearanceChanged)
    // The patterns on offer with their settings, the one on this page, its
    // values and the lattices they give.
    Q_PROPERTY(QVariantMap pagePattern READ pagePattern NOTIFY pagePatternChanged)
public:
    explicit CanvasItem(QQuickItem *parent = nullptr) : QQuickPaintedItem(parent) {
        setAcceptedMouseButtons(Qt::LeftButton|Qt::MiddleButton|Qt::RightButton|Qt::BackButton|Qt::ForwardButton);
        setAcceptHoverEvents(true);
        connect(this,&QQuickItem::enabledChanged,this,[this]{if(!isEnabled())clearHover();});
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
        m_quickDraw=QSettings().value("input/quickDraw",false).toBool();
        m_fingerDraw=QSettings().value("input/fingerInk",false).toBool();
        m_threeFingerPageSwipe=QSettings().value("input/threeFingerPageSwipe",true).toBool();
        m_rotationEnabled=QSettings().value("input/viewportRotation",true).toBool();
        m_snapViewRotation=QSettings().value("input/snapViewportRotation",true).toBool();
        m_snapViewZoom=QSettings().value("input/snapViewportZoom",true).toBool();
        m_snapViewPan=QSettings().value("input/snapViewportPan",true).toBool();

        m_hold.setSingleShot(true);
        m_hold.setInterval(550);
        connect(&m_hold,&QTimer::timeout,this,[this]{
            if(!m_touchContacts||m_touchBlocked||m_tablet||m_navCount>1||m_holdMoved)return;
            // A long press is an alternate invocation of the same context
            // menu as a mouse right click. Do not commit the held gesture.
            const auto pos=m_holdOrigin;
            const auto tool=m_touchDrawing?m_gesture.tool():m_tool;
            const auto settings=holdSettings(tool,pos);
            if(!settings.isEmpty()){
                cancel();m_touchBlocked=true;emit contextRequested(settings,pos);
            }else if(showContext(pos,false)){cancel();m_touchBlocked=true;}
        });
        m_penHold.setSingleShot(true);
        m_penHold.setTimerType(Qt::PreciseTimer);
        m_penHold.setInterval(m_hold.interval());
        connect(&m_penHold,&QTimer::timeout,this,[this]{consumePenContext(true);});
        m_frame.setSingleShot(true);
        m_frame.setInterval(16);
        connect(&m_frame, &QTimer::timeout, this, &CanvasItem::preview);
        m_zoomHudIdle.setSingleShot(true);
        m_zoomHudIdle.setInterval(320);
        connect(&m_zoomHudIdle,&QTimer::timeout,this,&CanvasItem::endZoomGesture);
        m_panHudIdle.setSingleShot(true);m_panHudIdle.setInterval(320);
        connect(&m_panHudIdle,&QTimer::timeout,this,&CanvasItem::endPanGesture);
        m_nativeRotationIdle.setSingleShot(true);
        m_nativeRotationIdle.setInterval(240);
        connect(&m_nativeRotationIdle,&QTimer::timeout,this,&CanvasItem::hideRotationLevel);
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
        m_pageWorkers.setMaxThreadCount(1);
        m_saveWorker.setMaxThreadCount(1);
        connect(&m_save, &QTimer::timeout, this, [this]{ autosave(); });
        connect(qApp, &QCoreApplication::aboutToQuit, this, &CanvasItem::preserveOnShutdown);
        connect(qApp, &QGuiApplication::applicationStateChanged, this, [this](Qt::ApplicationState state){
            if(state==Qt::ApplicationSuspended||state==Qt::ApplicationHidden) preserveOnShutdown();
        });
    }
    QQuickItem *inputExclusion() const {return m_inputExclusion.data();}
    void setInputExclusion(QQuickItem *item){m_inputExclusion=item;}
    QQuickItem *secondaryInputExclusion() const {return m_secondaryInputExclusion.data();}
    void setSecondaryInputExclusion(QQuickItem *item){m_secondaryInputExclusion=item;}
    QJSValue extensionPasteHandler()const{return m_extensionPasteHandler;}
    void setExtensionPasteHandler(const QJSValue &handler){m_extensionPasteHandler=handler;}
    QJSValue extensionContextProvider()const{return m_extensionContextProvider;}
    void setExtensionContextProvider(const QJSValue &provider){m_extensionContextProvider=provider;}
    QJSValue extensionInputHitTest()const{return m_extensionInputHitTest;}
    QJSValue extensionDestinationHandler()const{return m_extensionDestinationHandler;}
    void setExtensionDestinationHandler(const QJSValue &handler){m_extensionDestinationHandler=handler;}
    void setExtensionInputHitTest(const QJSValue &callback){m_extensionInputHitTest=callback;}
    QQuickItem *auxiliaryInputExclusion() const{return m_auxiliaryInputExclusion.data();}
    void setAuxiliaryInputExclusion(QQuickItem *item){m_auxiliaryInputExclusion=item;}
    bool gpuTexturesActive()const{return m_hybrid;}
    QString rendererVersion()const{return QStringLiteral("Contact accumulation / ") + QString::fromLatin1(canvas_build::revision());}
    QString contactPath()const{return m_contactPath;}
    void updateContactPath(const QString &path){
        if(m_contactPath==path)return;
        m_contactPath=path;emit contactPathChanged();
        qInfo("Graphite stroke path: %s",qPrintable(path));
    }
    QVariantList tools() const { return m_tools; }
    QString tool() const { return m_tool; }
    QVariantMap interaction() const { return m_interaction; }
    bool canUndo() const{return m_canUndo;}
    bool canRedo() const{return m_canRedo;}
    QVariantList documentToItem() const {
        const auto m=viewTransform(m_view);
        return {m.m11(),m.m12(),m.m21(),m.m22(),m.dx(),m.dy()};
    }
    QString inlineHiddenObject() const {return m_inlineHiddenObject;}
    void setInlineHiddenObject(const QString &id){
        if(m_inlineHiddenObject==id)return;
        m_inlineHiddenObject=id;
        update();
    }
    QQuickItem *inlineInputExclusion() const{return m_inlineInputExclusion.data();}
    void setInlineInputExclusion(QQuickItem *item){m_inlineInputExclusion=item;}
    QString error() const { return m_error; }
    bool diagnosticRecording()const{return m_diagnosticRecording;}
    bool diagnosticAvailable()const{return !m_diagnosticBytes.isEmpty();}
    bool diagnosticPartial()const{return diagnosticAvailable()&&m_diagnosticPartial;}
    Q_INVOKABLE bool startDiagnostic();
    Q_INVOKABLE bool stopDiagnostic();
    Q_INVOKABLE bool saveDiagnostic(const QUrl &url);
    Q_INVOKABLE void discardDiagnostic();
    QVariantList bindings() const { return m_profile.toVariantList(); }
    Q_INVOKABLE QVariantList defaultBindings() const { return InputAdapter::defaults().toVariantList(); }
    Q_INVOKABLE bool setBindings(const QVariantList &bindings) {
        const auto profile=QJsonArray::fromVariantList(bindings);
        if (!installBindings(profile)) return false;
        QSettings().setValue("input/profile",QJsonDocument(profile).toJson(QJsonDocument::Compact));
        return true;
    }
    bool quickDraw() const { return m_quickDraw; }
    void setQuickDraw(bool value) {
        if(m_quickDraw==value||m_diagnosticRecording||m_nativeReplay)return;
        cancel();
        if(m_open&&!canvas_set_quick_draw(value))return;
        m_quickDraw=value;
        QSettings().setValue("input/quickDraw",value);
        emit quickDrawChanged();
    }
    bool fingerDraw() const { return m_fingerDraw; }
    void setFingerDraw(bool value) { if (m_fingerDraw != value) { cancel(); m_fingerDraw = value; QSettings().setValue("input/fingerInk",value); emit fingerDrawChanged(); } }
    bool threeFingerPageSwipe() const { return m_threeFingerPageSwipe; }
    void setThreeFingerPageSwipe(bool value){
        if(m_threeFingerPageSwipe==value)return;
        m_threeFingerPageSwipe=value;
        m_pageSwipe.reset();
        QSettings().setValue("input/threeFingerPageSwipe",value);
        emit threeFingerPageSwipeChanged();
    }
    void setTool(const QString &id) {
        if (id == m_tool || !(isGesture(id)||hasPointPresenter(id))) return;
        emit inlineEditCommitRequested();
        if(m_inlineInputExclusion&&m_inlineInputExclusion->isVisible())return;
        cancel();
        if(!canvas_activate_tool(id.toUtf8().constData())){
            fail("Could not activate tool");return;
        }
        m_tool = id;
        if(m_diagnosticRecording)diagnosticEvent("tool_select",{{"tool",id}});
        updateContactPath({});
        emit toolChanged();
        reload();
    }
    QVariantMap paletteDrawingDefaults() const {
        return {{"paper",m_defaultPaper.name()},{"pencil",m_defaultPencil.name()},{"pasteboard",pageDeskColor().name()}};
    }
    QColor effectivePaperColor() const {return effectivePaper().color;}
    QVariantMap pagePattern() const {return m_pagePattern;}
    // Ephemeral display-only paper. Never change document paint, palette
    // policy, page thumbnails, undo history, or autosave during a drag.
    Q_INVOKABLE void previewPaperColor(const QColor &color){
        if(!m_open||!color.isValid()||color.alpha()!=255||m_previewPaper==color)return;
        m_previewPaper=color;
        setFillColor(m_sheet.isEmpty()?displayPaper().color:pageDeskColor());
        repaintDocumentPaint();
    }
    Q_INVOKABLE void clearPaperColorPreview(){
        if(!m_previewPaper.isValid())return;
        m_previewPaper=QColor();
        setFillColor(m_sheet.isEmpty()?displayPaper().color:pageDeskColor());
        repaintDocumentPaint();
    }
    // A pattern with some settings changed: its values and lattices.
    Q_INVOKABLE QVariantMap pagePatternWith(const QString &id,const QVariantMap &settings) const {
        return m_open?object(canvas_page_pattern_preview(id.toUtf8().constData(),payload(settings).constData())).toVariantMap():QVariantMap();
    }
    // Same contract as the color preview: shown, never stored.
    Q_INVOKABLE void previewPagePattern(const QString &id,const QVariantMap &settings){
        const auto shown=pagePatternWith(id,settings);
        if(!shown.contains("layers"))return;
        const auto layers=canvas_paper::Layer::list(QJsonArray::fromVariantList(shown.value("layers").toList()));
        if(m_previewLayers&&*m_previewLayers==layers)return;
        m_previewLayers=layers;
        repaintDocumentPaint();
    }
    Q_INVOKABLE void clearPatternPreview(){
        if(!m_previewLayers)return;
        m_previewLayers.reset();
        repaintDocumentPaint();
    }
    Q_INVOKABLE bool setPagePattern(const QString &id,const QVariantMap &settings){
        if(!m_open)return false;
        if(m_pageExportBusy)return fail(tr("Wait for the export before changing pages."));
        cancel();
        if(!canvas_set_page_pattern(id.toUtf8().constData(),payload(settings).constData()))
            return fail(nativeGestureError("Could not change the page pattern","Invalid pattern settings"));
        m_hover={};
        refreshPages();
        refreshDocumentPaint();
        changed();
        repaintDocumentPaint();
        emit toolSettingsChanged();
        return true;
    }
    void setPaletteDrawingDefaults(const QVariantMap &values) {
        const QColor paper(values.value("paper").toString()),pencil(values.value("pencil").toString());
        const QColor desk(values.value("pasteboard").toString());
        if(!paper.isValid()||!pencil.isValid()||!desk.isValid()||paper.alpha()!=255||pencil.alpha()!=255||desk.alpha()!=255)return;
        if(paper==m_defaultPaper&&pencil==m_defaultPencil&&desk==m_pageDesk)return;
        const auto oldDevice=devicePaperColor();
        m_defaultPaper=paper;m_defaultPencil=pencil;m_pageDesk=desk;
        queuePaletteForeground();
        syncPaperFill();
        refreshDevicePaper(oldDevice);
        repaintDocumentPaint();
    }
    void enablePaletteDrawingDefaults() {
        m_usePaletteDrawingDefaults=true;
        m_explicitForegrounds=QSettings().value("ui/explicitBrushColors").toMap();
        queuePaletteForeground();
    }
    Q_INVOKABLE bool canUsePaletteForeground(const QString &tool,const QString &key) const {
        return m_usePaletteDrawingDefaults&&isPaletteForeground(tool,key);
    }
    Q_INVOKABLE bool usePaletteForeground(const QString &tool,const QString &key) {
        if(!canUsePaletteForeground(tool,key)||m_drawing||!m_defaultPencil.isValid())return false;
        if(!applyParameterValue(tool,key,rgbList(defaultPencilOnPaper()),false))return false;
        m_explicitForegrounds.remove(tool);
        QSettings().setValue("ui/explicitBrushColors",m_explicitForegrounds);
        return true;
    }
    bool hasOpenNotebook() const { return m_open; }
    // Older versions, whose files do not open here, used default.canvas.
    static QString defaultNotebookPath() {
        return QStandardPaths::writableLocation(QStandardPaths::AppDataLocation)+"/notebook.canvas";
    }
    Q_INVOKABLE bool open(const QUrl &url) {
        emit inlineEditCommitRequested();
        if(m_inlineInputExclusion&&m_inlineInputExclusion->isVisible())return false;
        if(m_pageExportBusy)return fail(tr("Wait for the export before opening another notebook."));
        if(m_diagnosticRecording)return fail("Stop diagnostic recording before switching notebooks");
        if (!url.isLocalFile()) return fail("A local notebook path is required");
        cancel();
        if(m_open && !save()) return false;
        const auto path=QFileInfo(url.toLocalFile()).absoluteFilePath();
        const auto paper=newPaperColor();
        const auto filename=path.toUtf8();
        const bool opened=paper.isValid()?canvas_open_with_paper(filename.constData(),paper.red(),paper.green(),paper.blue()):canvas_open(filename.constData());
        if(!opened)return fail(takeNativeError(tr("Could not open this notebook.")));
        // Compact analytic contacts are shared by both native backends.
        if(!canvas_contact_rendering(true))return fail("Could not configure renderer");
        qInfo("Canvas contact renderer: %s",m_hybrid?"GPU":"CPU");
        m_save.stop();
        m_open = true;
        refreshDocumentPaint();
        cancelParameterPreviews();m_parameterPreviews.clear();
        // View state is a local presentation preference, not a document
        // edit or an undo entry. Separate notebooks retain separate views.
        m_notebookPath=path;
        ++m_notebookGeneration;
        m_pagePreviews.clear();m_previewRevisions.clear();
        refreshPages();
        m_notebookViewKey="notebookView/"+m_pages.value("id").toString();
        restorePageView();
        canvas_input_precision(m_precision);
        // Explicit reference tools own construction intent. Start each
        // editor in normal interaction mode; no persisted global toggle.
        if(!canvas_set_quick_draw(m_quickDraw)||!canvas_interaction_profile(false))return fail("Could not initialize interaction mode");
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
        if(!m_tool.isEmpty()&&!canvas_activate_tool(m_tool.toUtf8().constData()))return fail("Could not restore active tool");
        applyPaletteForeground();
        resetPageScene();
        reload(true);
        repaintDocumentPaint();
        emit toolSettingsChanged();
        const bool ok=save();
        if(ok)rememberNotebook(path);
        emit notebookChanged();
        emit notebookLibraryChanged();
        emit savedDestinationsChanged();
        return ok;
    }
    QString notebookName() const {
        return notebookName(m_notebookPath,m_pages.value("title").toString());
    }
    static QString notebookName(const QString &path,const QString &title){
        if(!title.isEmpty())return title;
        return path==defaultNotebookPath()?tr("My notebook"):QFileInfo(path).completeBaseName();
    }
    Q_INVOKABLE bool renameNotebook(const QString &title){
        if(!m_open||!labelNotebook({{"action","rename_notebook"},{"title",title.trimmed()}}))return false;
        emit notebookChanged();
        return true;
    }
    QString notebookStatus()const{return m_notebookStatus;}
    QVariantList recentNotebooks()const{
        QVariantList result;
        const auto paths=QSettings().value("ui/recentNotebooks").toStringList();
        for(const auto &path:paths){
            if(path==m_notebookPath||!QFileInfo(path).isFile())continue;
            auto entry=notebookEntry(path);
            entry.insert("canForget",!entry.value("managed").toBool());
            result.push_back(entry);
        }
        return result;
    }
    QVariantList availableNotebooks()const{
        auto result=recentNotebooks();
        QSet<QString> seen{m_notebookPath};
        for(const auto &entry:result)
            seen.insert(entry.toMap().value("path").toUrl().toLocalFile());

        const QString defaultPath=defaultNotebookPath();
        auto append=[&](const QString &path){
            if(seen.contains(path))return;
            seen.insert(path);
            result.push_back(notebookEntry(path));
        };
        if(QFileInfo(defaultPath).isFile())append(defaultPath);
        const QDir folder(QFileInfo(defaultPath).absolutePath()+"/notebooks");
        for(const auto &entry:folder.entryInfoList({"*.canvas"},QDir::Files|QDir::Readable,QDir::Name|QDir::IgnoreCase))
            append(entry.absoluteFilePath());
        return result;
    }
    QVariantMap notebookEntry(const QString &path)const{
        const QFileInfo file(path);
        const QFileInfo defaultFile(defaultNotebookPath());
        const bool isDefault=path==defaultFile.absoluteFilePath();
        const bool isManaged=isDefault||file.absolutePath()==defaultFile.absolutePath()+"/notebooks";
        return {{"name",notebookName(path,nativeString(canvas_notebook_title(path.toUtf8().constData())))},
                {"path",QUrl::fromLocalFile(path)},
                {"folder",QUrl::fromLocalFile(file.absolutePath())},
                {"managed",isManaged},
                {"location",isManaged?tr("In Canvas"):QDir::toNativeSeparators(file.absolutePath())}};
    }
    Q_INVOKABLE bool forgetRecentNotebook(const QUrl &url){
        if(!url.isLocalFile())return false;
        const auto path=url.toLocalFile();
        if(path==m_notebookPath||notebookEntry(path).value("managed").toBool())return false;
        QSettings prefs;
        auto paths=prefs.value("ui/recentNotebooks").toStringList();
        if(!paths.removeAll(path))return false;
        prefs.setValue("ui/recentNotebooks",paths);
        emit notebookLibraryChanged();
        return true;
    }
    Q_INVOKABLE bool openRecentNotebook(const QUrl &url){
        if(!url.isLocalFile()||!QFileInfo(url.toLocalFile()).isFile())return fail(tr("This notebook is no longer on this device"));
        return open(url);
    }
    Q_INVOKABLE bool createNotebook(const QString &title){
        const auto name=title.trimmed();
        const QString invalid=QStringLiteral("/\\:*?\"<>|");
        if(name.isEmpty()||name.size()>80||name=="."||name==".."||
            std::any_of(name.begin(),name.end(),[&](QChar c){return c.unicode()<32||invalid.contains(c);}))
            return fail(tr("Choose a notebook name without path punctuation"));
        const auto folder=QFileInfo(defaultNotebookPath()).absolutePath()+"/notebooks";
        if(!QDir().mkpath(folder))return fail(tr("Could not create the notebooks folder"));
        const auto path=QDir(folder).filePath(name+".canvas");
        if(QFileInfo::exists(path))return fail(tr("A notebook with this name already exists"));
        return open(QUrl::fromLocalFile(path))&&renameNotebook(name);
    }
    Q_INVOKABLE bool openDefault();
    Q_INVOKABLE bool openNotebookFile(const QUrl &url,bool importAsCopy=false);
    Q_INVOKABLE bool saveNotebookCopy(const QUrl &destination,bool recovery=false);
#ifdef Q_OS_ANDROID
    Q_INVOKABLE bool chooseNotebookCopy(bool recovery);
    void resumeNotebookCopy(const QString &token, const QString &uri);
#endif
    Q_INVOKABLE bool flushForClose();
    Q_INVOKABLE void finishClose();
    Q_INVOKABLE bool saveWithInlineEdit() {
        emit inlineEditCommitRequested();
        return !(m_inlineInputExclusion&&m_inlineInputExclusion->isVisible()) && save();
    }
    Q_INVOKABLE bool save();
private:
    QString saveFailureMessage() const;
    bool reportSaveFailure();
    void reportSaveSuccess();
    bool beginNotebookCopy(bool recovery);
    void finishNotebookCopy(bool ok, const QUrl &destination, bool recovery,
                            std::optional<quint64> revision, bool canceled = false);
#ifdef Q_OS_ANDROID
    QString m_copyToken;
    quint64 m_copyRevision = 0;
    bool m_copyRecovery = false;
#endif
    void autosave();
    void drainAutosave();
    void preserveOnShutdown();
    QString m_recoveryPath;
    bool m_closeHandled=false;
    void queueDocumentSave();
public:
    Q_INVOKABLE void undo() {
        emit inlineEditCommitRequested();
        if(m_inlineInputExclusion&&m_inlineInputExclusion->isVisible())return;
        if(m_diagnosticRecording)diagnosticEvent("undo",{{"routed",m_routeDepth>0}});
        cancel(); if (canvas_undo()) {const bool paint=refreshDocumentPaint();changed();if(paint)repaintDocumentPaint();emit toolSettingsChanged();}
    }
    Q_INVOKABLE void redo() {
        emit inlineEditCommitRequested();
        if(m_inlineInputExclusion&&m_inlineInputExclusion->isVisible())return;
        if(m_diagnosticRecording)diagnosticEvent("redo",{{"routed",m_routeDepth>0}});
        cancel(); if (canvas_redo()) {const bool paint=refreshDocumentPaint();changed();if(paint)repaintDocumentPaint();emit toolSettingsChanged();}
    }
    Q_SIGNAL void contextRequested(const QVariantList &sections,QPointF position);
    QString toolPopupCapability() const { return m_toolPopupCapability; }
    void setToolPopupCapability(const QString &value) { m_toolPopupCapability=value; }
    Q_SIGNAL void toolPopupRequested(const QString &tool,QPointF position);
    Q_INVOKABLE bool requestToolPopup(QPointF pos){
        if(!isEnabled()||!m_open||m_drawing||m_navigating||!contains(pos)||overInputExclusion(mapToScene(pos)))return false;
        if(m_toolPopupCapability.isEmpty())return false;
        const auto tool=std::find_if(m_tools.begin(),m_tools.end(),[&](const QVariant &entry){
            return entry.toMap().value("id").toString()==m_tool;
        });
        if(tool==m_tools.end()||!tool->toMap().value("surfaces").toStringList().contains(m_toolPopupCapability))return false;
        emit toolPopupRequested(m_tool,mapToScene(pos));return true;
    }
    // Native Android hover positions are physical global pixels; Qt
    // item geometry and the wheel anchor use logical scene coordinates.
    void setNativeBarrelBridge(bool enabled){m_nativeBarrelBridge=enabled;m_nativePenHoverActive=false;m_barrel.reset();}
    void observeNativeBarrel(QPointF raw,bool down,bool contact,bool reset){
        if(reset||!m_window||!m_window->isActive()){
            m_nativePenHoverActive=false;
            m_barrel.cancel();
            clearHover();
            return;
        }
        m_nativePenHoverActive=!contact;
        const auto global=raw/m_window->devicePixelRatio();
        const auto pos=mapFromScene(m_window->mapFromGlobal(global));
        const bool eligible=hoverEligible(pos,mapToScene(pos));
        const bool click=m_barrel.update(down,contact,eligible);
        if(down)stopPenContext();
        // Use the raw Android hover position but resolve its temporary
        // tool via the same router used by native desktop tablet events.
        if(!contact&&eligible){
            inputPrecision(1.);
            m_penHoverPosition=pos;m_penHoverValid=true;
            m_input.penHover(down,QGuiApplication::keyboardModifiers());
            hover(pos,routeInput().value("tool").toString(m_tool));
        }else if(!contact)clearHover();
        if(click)requestToolPopup(pos);
    }
    QVariantList holdSettings(const QString &tool,QPointF pos) const {
        return object(canvas_hold_settings(tool.toUtf8().constData(),pos.x(),pos.y())).value("sections").toArray().toVariantList();
    }
    bool showContext(QPointF pos,bool includeSettings=true){
        if(includeSettings){
            const auto settings=holdSettings(m_tool,pos);
            if(!settings.isEmpty()){emit contextRequested(settings,pos);return true;}
        }
        const auto tool=m_tool.toUtf8();
        const auto menu=object(includeSettings
            ?canvas_context_menu(tool.constData(),pos.x(),pos.y(),true)
            :canvas_touch_context_menu(tool.constData(),pos.x(),pos.y()));
        if(menu.value("blocked").toBool())return false;
        auto sections=menu.value("sections").toArray().toVariantList();
        sections=extensionContextSections(pos,false,true)+sections;
        // Paper is a page action, not an object/tool action. Preserve hit and handle precedence.
        if(!includeSettings&&!m_diagnosticRecording&&pageAcceptsInput(pos,QString{})&&
           !object(canvas_context_placement(pos.x(),pos.y(),false)).value("occupied").toBool(true)){
            QVariantMap choice{{"label",tr("Background / paper…")},{"pagePaper",true}};
            QVariantMap menu{{"title",tr("Page")},{"choices",QVariantList{choice}}};
            sections.append(QVariantMap{{"menu",menu}});
        }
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
    bool fileImportBusy() const{return m_fileImportBusy;}
    Q_INVOKABLE QStringList imageImportFilters() const;
    // File dialog filters for what an import tool accepts.
    Q_INVOKABLE QStringList importFilters(const QStringList &mimes) const;
    Q_INVOKABLE bool importFile(const QString &id,const QUrl &url);
    bool importFileAt(const QString &id,const QUrl &url,std::optional<QPointF> anchor);
    // Turns a file into a notebook on a worker thread. `source` is a private
    // copy and `target` the notebook to write. Returns the error, if any.
    using StageNotebook=std::function<QString(const QString &source,const QString &mime,const QTemporaryDir &scratch,const QString &target)>;
    // Opens the staged notebook, or adds its pages after the current one.
    // `fit` shows the whole drawing afterwards.
    bool importNotebook(const QUrl &url,const QString &untitled,StageNotebook stage,bool fit,bool intoCurrent);
    qreal systemBottomInset()const{return m_systemBottomInset;}
    void setSystemBottomInsetPixels(int pixels) {
        const qreal value=qMax(0,pixels)/(m_window?m_window->devicePixelRatio():1.);
        if(qFuzzyCompare(1.+value,1.+m_systemBottomInset))return;
        m_systemBottomInset=value;
        emit systemBottomInsetChanged();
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
    Q_INVOKABLE QVariantMap captureViewport(const QRectF &area);
    Q_INVOKABLE bool openViewport(const QVariantMap &target,const QRectF &area);
    Q_INVOKABLE QVariantMap requestViewportPreview(const QString &context,const QString &id,const QVariantMap &target);
    QVariantList savedDestinations()const;
    Q_INVOKABLE bool saveViewportDestination(const QString &label,const QRectF &area);
    Q_INVOKABLE bool saveExternalDestination(const QString &label,const QUrl &url);
    Q_INVOKABLE bool followSavedDestination(const QString &id,const QRectF &area);
    Q_INVOKABLE bool renameSavedDestination(const QString &id,const QString &label);
    Q_INVOKABLE bool removeSavedDestination(const QString &id);
    Q_INVOKABLE QVariantList clipboardObjectChoices(const QString &tool,QPointF at) const {
        if(!m_open||tool.isEmpty())return {};
        const auto data=object(canvas_touch_context_menu(tool.toUtf8().constData(),at.x(),at.y()));
        QVariantList choices;
        for(const auto &section:data.value("sections").toArray()){
            const auto part=section.toObject();
            for(const auto &value:part.value("menu").toObject().value("choices").toArray()){
                auto row=value.toObject().toVariantMap();
                if(row.value("input").toMap().value("context").toString()!="paste")continue;
                row["clipboardTool"]=part.value("tool").toString();
                choices.append(row);
            }
        }
        return choices;
    }
    Q_INVOKABLE QVariantMap contextPlacement(QPointF at,bool selected)const {
        if(!m_open)return {};
        auto hit=object(canvas_context_placement(at.x(),at.y(),selected)).toVariantMap();
        hit["context"]=extensionContextKey();
        return hit;
    }
    Q_INVOKABLE QVariantList indexPlacements(const QStringList &types)const;
    Q_INVOKABLE QVariantMap managePlacement(const QString &context,const QString &id,const QString &op,const QString &name);
    Q_INVOKABLE bool revealPlacement(const QString &context,const QString &id,const QRectF &area);
    Q_INVOKABLE bool duplicateSavedDestination(const QString &id,const QString &label);
    Q_INVOKABLE QVariantList frameRows(const QString &typeId) const {
        if(!m_open || typeId.isEmpty() || typeId.size()>96)return {};
        auto *raw=canvas_frame_rows(typeId.toUtf8().constData());
        if(!raw)return {};
        const auto snapshot=QJsonDocument::fromJson(raw).array();
        canvas_free_string(raw);
        QVariantList rows;
        const auto context=extensionContextKey();
        for(const auto &value:snapshot){
            auto row=value.toObject().toVariantMap();
            row.insert(QStringLiteral("context"),context);
            rows.append(row);
        }
        return rows;
    }
    Q_INVOKABLE QString extensionContextKey()const {
        return QString::number(m_notebookGeneration)+'/'+m_pages.value("active").toString();
    }
    const QJsonObject &extensionView()const { return m_view; }
    const QString &extensionNotebookPath()const { return m_notebookPath; }
    bool extensionEditingBusy()const { return !m_open||m_drawing||m_navigating||m_diagnosticRecording; }
    void extensionDocumentChanged(){changed();}
    bool extensionError(const QString &message){return fail(message);}
    void extensionViewChanged(){reload();savePageView();}
    void extensionDestinationsChanged(){emit savedDestinationsChanged();}
    QVariantMap notebookPages()const{return m_pages;}
    Q_INVOKABLE QString pageTitle(const QString &id)const{
        return notebookPage(id).value("title").toString();
    }
    Q_INVOKABLE bool renameNotebookPage(const QString &id,const QString &requested){
        return m_open&&!notebookPage(id).isEmpty()&&
            labelNotebook({{"action","rename"},{"id",id},{"title",requested.trimmed()}});
    }
    Q_INVOKABLE bool setNotebookPageBookmarked(const QString &id,bool bookmarked){
        const auto page=notebookPage(id);
        if(!m_open||m_diagnosticRecording||page.isEmpty())return false;
        return page.value("bookmarked").toBool()==bookmarked||
            labelNotebook({{"action","bookmark"},{"id",id},{"bookmarked",bookmarked}});
    }
    bool pageExportBusy()const{return m_pageExportBusy;}
    Q_INVOKABLE QString pagePreview(const QString &id);
    Q_INVOKABLE QRectF exportPlane(qreal x1,qreal y1,qreal x2,qreal y2)const;
    Q_INVOKABLE bool exportPages(const QUrl &url,const QString &kind,const QStringList &ids,
                                 const QRectF &region,bool paper);
    QVariantMap pagePaperStyle()const{return {
        {"pattern",int(m_paper.pattern)},{"x",m_paper.x},{"y",m_paper.y},
        {"customColor",m_customDevicePaper},{"color",devicePaperColor().name()}
    };}
    Q_INVOKABLE bool selectNotebookPage(const QString &id){
        if(id==m_pages.value("active").toString())return true;
        return changeNotebookPage({{"action","switch"},{"id",id}});
    }
    Q_INVOKABLE bool fitNotebookPage(QRectF unobscured,bool widthOnly){
        if(!m_open||!isEnabled()||m_drawing||m_navigating||m_tablet||m_touchContacts||
           m_diagnosticRecording||m_fileImportBusy||m_pageExportBusy)return false;
        constexpr qreal gutter=16.;
        if(!fitPageView(unobscured.intersected(boundingRect()).adjusted(gutter,gutter,-gutter,-gutter),
                        widthOnly,100.))return false;
        clearHover();
        reload();
        savePageView();
        return true;
    }
    Q_INVOKABLE bool stepNotebookPage(int delta){
        return turnNotebookPage(delta,false);
    }
private:
    bool turnNotebookPage(int delta,bool offerNewPage){
        if((delta!=1&&delta!=-1)||m_drawing||m_navigating||
           m_tablet||m_diagnosticRecording||m_pageExportBusy||m_fileImportBusy)return false;
        const auto active=m_pages.value("active");
        const auto pages=m_pages.value("pages").toList();
        for(qsizetype i=0;i<pages.size();++i){
            if(pages[i].toMap().value("id")!=active)continue;
            auto next=i+delta;
            while(next>=0&&next<pages.size()&&pages[next].toMap().value("hidden").toBool())next+=delta;
            if(next<0)return false;
            if(next>=pages.size()){
                if(offerNewPage)emit notebookAddPageRequested();
                return false;
            }
            return selectNotebookPage(pages[next].toMap().value("id").toString());
        }
        return false;
    }
public:
    Q_INVOKABLE bool addNotebookPage(QVariantMap options){
        options["action"]="append";
        const auto paper=newPaperColor();
        if(paper.isValid())options["default_paper"]=rgbList(paper);
        return changeNotebookPage(options);
    }
    Q_INVOKABLE bool insertNotebookPage(QVariantMap options){
        options["action"]="insert";
        options["after"]=m_pages.value("active");
        const auto paper=newPaperColor();
        if(paper.isValid())options["default_paper"]=rgbList(paper);
        return changeNotebookPage(options);
    }
    Q_INVOKABLE bool continueNotebook(){
        return changeNotebookPage({{"action","continue"}});
    }
    Q_INVOKABLE bool duplicateNotebookPage(const QString &source){
        const auto title=pageTitle(source);
        if(!changeNotebookPage({{"action","duplicate"},{"id",source}}))return false;
        if(!title.isEmpty())
            renameNotebookPage(m_pages.value("active").toString(),tr("%1 (copy)").arg(title.left(65)).left(80));
        return true;
    }
    Q_INVOKABLE bool moveNotebookPage(const QString &source,const QString &target){
        if(!m_open||m_drawing||m_navigating||m_diagnosticRecording||source==target)return false;
        if(!applyPageAction({{"action","move"},{"id",source},{"target",target}}))return false;
        refreshPages();
        return true;
    }
    Q_INVOKABLE bool copyNotebookPages(const QStringList &ids){
        return changeNotebookPage({{"action","copy_pages"},{"ids",ids}});
    }
    Q_INVOKABLE bool cutNotebookPages(const QStringList &ids){
        return changeNotebookPage({{"action","cut_pages"},{"ids",ids}});
    }
    Q_INVOKABLE bool pasteNotebookPages(const QString &after){
        return changeNotebookPage({{"action","paste_pages"},{"after",after}});
    }
    Q_INVOKABLE bool deleteNotebookPages(const QStringList &ids){
        return changeNotebookPage({{"action","delete_pages"},{"ids",ids}});
    }
    // Why the last deletion failed: only then is a final one worth offering.
    Q_INVOKABLE bool notebookDeletionTooLarge()const{
        return object(canvas_notebook_pages()).value("delete_too_large").toBool();
    }
    // For pages that are too large to keep for an undo.
    Q_INVOKABLE bool deleteNotebookPagesForever(const QStringList &ids){
        return changeNotebookPage({{"action","delete_pages"},{"ids",ids},{"permanent",true}});
    }
    Q_INVOKABLE bool restoreDeletedNotebookPages(){
        return changeNotebookPage({{"action","restore_pages"}});
    }
    Q_INVOKABLE void forgetDeletedNotebookPages(){
        if(!m_open||m_pages.value("restorable").toInt()==0)return;
        // This runs on a timer. It changes no page, so the stroke or pinch
        // in progress and a running export go on.
        if(canvas_notebook_page_action(payload(QVariantMap{{"action","forget_deleted_pages"}}).constData()))m_pages["restorable"]=0;
    }
    Q_INVOKABLE bool setNotebookPagesHidden(const QStringList &ids,bool hidden){
        return changeNotebookPage({{"action","hide_pages"},{"ids",ids},{"hidden",hidden}});
    }
    Q_INVOKABLE bool clearNotebookPageClipboard(){
        return changeNotebookPage({{"action","clear_page_clipboard"}});
    }
    Q_INVOKABLE bool hasContact()const{return m_drawing||m_touchContacts;}
    Q_INVOKABLE bool setNotebookPageSize(QVariantMap options){
        options["action"]="layout";
        const bool wasInfinite=m_sheet.isEmpty();
        if(!applyPageAction(options))return false;
        invalidatePagePreview();
        refreshPages();
        if(wasInfinite&&!m_sheet.isEmpty())fitPageView();
        reload();repaintDocumentPaint();queueDocumentSave();return true;
    }
    Q_INVOKABLE bool setPaperStyle(const QVariantMap &values){
        const auto next=canvas_paper::Style::fromPreferences(values);
        const QColor requested(values.value("color").toString());
        const bool custom=values.value("customColor").toBool()&&requested.isValid()&&requested.alpha()==255;
        if(next==m_paper&&custom==m_customDevicePaper)return true;
        const auto oldDevice=devicePaperColor();
        const bool changedGrid=next.pattern!=m_paper.pattern||next.x!=m_paper.x||next.y!=m_paper.y;
        if(m_open&&changedGrid){
            const auto id=m_pagePattern.value("patterns").toList().value(int(next.pattern)).toMap().value("id").toString();
            QVariantMap settings;
            if(next.pattern==canvas_paper::Pattern::Ruled)settings["spacing"]=next.y/UnitsPerMillimetre;
            else if(next.pattern==canvas_paper::Pattern::Hex)settings["spacing"]=next.x/UnitsPerMillimetre;
            else if(next.pattern!=canvas_paper::Pattern::Plain)settings={{"width",next.x/UnitsPerMillimetre},{"height",next.y/UnitsPerMillimetre}};
            if(!setPagePattern(id,settings))return false;
        }
        m_paper=next;m_customDevicePaper=custom;
        invalidatePagePreview();
        refreshDevicePaper(oldDevice);
        emit paperStyleChanged();
        queuePaletteForeground();
        syncPaperFill();
        if(m_open&&changedGrid){m_hover={};refreshPages();emit toolSettingsChanged();}
        else emit notebookPagesChanged();
        repaintDocumentPaint();return true;
    }
    QVariantMap documentPaint() const {return m_documentPaint;}
    Q_INVOKABLE bool setDocumentPaint(const QVariantMap &catalog){
        cancel();
        if(!canvas_set_document_paint(payload(catalog).constData()))return fail("Could not save document palette");
        const bool paint=refreshDocumentPaint();
        changed();
        if(paint)repaintDocumentPaint();
        emit toolSettingsChanged();
        return true;
    }
    Q_INVOKABLE bool selectNamedBrushColor(const QString &tool,const QString &key){
        cancel();
        if(!canvas_select_named_brush_color(tool.toUtf8().constData(),key.toUtf8().constData()))return fail("Could not select named brush color");
        emit toolSettingsChanged();
        return true;
    }
    Q_INVOKABLE QVariant uiPreference(const QString &key,const QVariant &fallback) const {
        return QSettings().value("ui/"+key,fallback);
    }
    Q_INVOKABLE void setUiPreference(const QString &key,const QVariant &value) {
        QSettings().setValue("ui/"+key,value);
    }
    Q_INVOKABLE void saveSidebarPins(const QVariantList &pins) const {
        QSettings().setValue("ui/sidebarPins",QJsonDocument(QJsonArray::fromVariantList(pins)).toJson(QJsonDocument::Compact));
    }
    Q_INVOKABLE QVariantList sidebarPins() const {
        QSettings prefs;
        const auto defaults=object(canvas_tools()).value("default_shortcuts").toArray();
        const auto saved=QJsonDocument::fromJson(prefs.value("ui/sidebarPins").toByteArray());
        if(saved.isArray())return saved.array().toVariantList();
        return defaults.toVariantList();
    }
    Q_INVOKABLE QVariantMap menu(const QString &id) {
        return object(canvas_menu(id.toUtf8().constData())).toVariantMap();
    }
    double viewScale() const {return m_view.value("scale").toDouble(1.);}
    bool snapViewZoom()const{return m_snapViewZoom;}
    bool snapViewPan()const{return m_snapViewPan;}
    QVariantList viewPanGuides()const{return m_panGuides;}
    void setSnapViewPan(bool value){
        if(m_snapViewPan==value)return;
        m_navCount=0;endPanGesture();m_snapViewPan=value;
        QSettings().setValue("input/snapViewportPan",value);emit snapViewPanChanged();
    }
    void setSnapViewZoom(bool enabled){
        if(m_snapViewZoom==enabled)return;
        // The current camera is unchanged; rebase an in-progress touch session.
        m_navCount=0;endZoomGesture();m_snapViewZoom=enabled;
        QSettings().setValue("input/snapViewportZoom",enabled);emit snapViewZoomChanged();
    }
    bool viewZoomGestureActive()const{return m_zoomGestureActive;}
    QPointF viewZoomGestureCenter()const{return m_zoomGestureCenter;}
    // Half the finger distance at the start, scaled by the zoom that is applied.
    // It rests with the page while a snap or a limit holds the zoom.
    double viewGuideRadius()const{return m_viewGuideRadius;}
    // False while two fingers only pan or twist.
    bool viewZoomGestureMoved()const{return m_zoomGestureMoved;}
    bool viewZoomSnapLatched()const{return m_zoomGestureLatched;}
    QVariantList viewZoomGuides()const{
        QVariantList values;
        for(const auto landmark:canvas_zoom::landmarks)values.append(landmark);
        return values;
    }
    Q_INVOKABLE bool resetViewZoom(){
        if(!m_open||m_drawing||m_navigating)return false;
        const QPointF center(width()/2.,height()/2.);
        endZoomGesture();
        return std::abs(viewScale()-1.)<1.e-10||navigate(m_view,center,center,1./viewScale());
    }
    double viewRotation() const {return m_view.value("rotation").toDouble();}
    bool rotationEnabled() const {return m_rotationEnabled;}
    void setRotationEnabled(bool value){
        if(m_rotationEnabled==value)return;
        // Rebase any navigation on the next contact frame; never cancel ink.
        m_navCount=0;endRotationGesture();m_rotationEnabled=value;
        QSettings().setValue("input/viewportRotation",value);emit rotationEnabledChanged();
    }
    bool snapViewRotation()const{return m_snapViewRotation;}
    void setSnapViewRotation(bool value) {
        if(m_snapViewRotation==value)return;
        // Apply the new rule on the next twist, not to an existing view.
        m_navCount=0;endRotationGesture();m_snapViewRotation=value;
        QSettings().setValue("input/snapViewportRotation",value);emit snapViewRotationChanged();
    }
    bool viewRotationGestureActive()const{return m_rotationGestureActive;}
    QPointF viewRotationGestureCenter()const{return m_rotationGestureCenter;}
    double viewRotationGestureStart()const{return m_rotationGestureStart;}
    bool viewRotationSnapLatched()const{return m_rotationGestureLatched;}
    Q_INVOKABLE bool resetViewRotation(){
        if(!m_open||m_drawing||m_navigating)return false;
        const QPointF center(width()/2.,height()/2.);
        endRotationGesture();
        return std::abs(viewRotation())<1.e-10||navigate(m_view,center,center,1.,false,-viewRotation());
    }
    ~CanvasItem() override {
        drainAutosave();
        if(m_previewCancel)m_previewCancel->store(true,std::memory_order_relaxed);
        m_previewWorkers.waitForDone();
        m_pageStopping.store(true,std::memory_order_relaxed);
        m_pageWorkers.waitForDone();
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
        // The worker retains the finished frames until batch publication.
        // Bound raw allocations independently of the persistence/cache budget.
        size_t pendingBytes=0;
        constexpr size_t batchByteBudget=24u*1024u*1024u;
        for(qsizetype i=0;i<requests.size();++i){
            const auto request=actionValue(requests[i]).toObject();
            const auto id=request.value("tool").toString(),key=request.value("key").toString();
            const auto w=request.value("width").toInt(),h=request.value("height").toInt();
            if(id.isEmpty()||w<8||w>1024||h<8||h>256)continue;
            const auto settings=request.value("values").toObject();
            auto context=settings;if(!key.isEmpty())context.remove(key);
            const auto cacheKey=id+"|"+key+"|"+QString::number(w)+"x"+QString::number(h)+"|"+QString::number(batch.dpr)+"|"+QString::fromUtf8(json(context));
            if(const auto *cached=m_parameterPreviews.get(cacheKey.toStdString())){batch.results[i]=*cached;continue;}
            const auto frameBytes=4u*size_t(std::ceil(w*batch.dpr))*size_t(std::ceil(h*batch.dpr));
            if(frameBytes>batchByteBudget-pendingBytes)continue;
            pendingBytes+=frameBytes;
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
            rendered[i]={{"frame",QVariant::fromValue(std::move(image))},{"scale",scale}};
        },parallelRaster);
        batch.rasterNs=timer.nsecsElapsed();
        return rendered;
    }
    QVariantList publishParameterPreviews(ParameterPreviewBatch &batch,const std::vector<QVariantMap> &rendered){
        for(size_t i=0;i<batch.pending.size()&&i<rendered.size();++i){
            const auto frame=rendered[i].value("frame").value<QImage>();
            if(!frame.isNull()){
                const auto bytes=size_t(frame.sizeInBytes())+sizeof(QVariantMap)+size_t(batch.pending[i].key.size())*sizeof(QChar);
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
        if(m_previewInFlight){
            if(m_diagnosticRecording)diagnosticEvent("parameter_preview_busy",{{"requests",double(requests.size())}});
            return false;
        }
        const quint64 diagnosticGeneration=m_diagnosticRecording?m_diagnosticGeneration:0;
        const quint64 diagnosticRequest=diagnosticGeneration?++m_diagnosticPreviewRequest:0;
        if(diagnosticGeneration)diagnosticEvent("parameter_preview_request",{{"request",double(diagnosticRequest)},{"count",double(requests.size())}});
        auto batch=std::make_shared<ParameterPreviewBatch>(prepareParameterPreviews(requests));
        m_previewInFlight=true;
        const auto cancel=std::make_shared<std::atomic_bool>(false);
        m_previewCancel=cancel;
        const auto snapshot=batch->pending.empty()?ParameterSnapshot{}:captureParameterSnapshot();
        m_previewWorkers.setMaxThreadCount(1);
        m_previewWorkers.start([this,batch,snapshot,cancel,diagnosticGeneration,diagnosticRequest]{
            std::vector<QVariantMap> rendered;
            try{rendered=renderParameterPreviews(*batch,snapshot,false,cancel.get());}
            catch(...){qWarning("Parameter preview worker failed");}
            QMetaObject::invokeMethod(this,[this,batch,cancel,diagnosticGeneration,diagnosticRequest,rendered=std::move(rendered)]{
                m_previewInFlight=false;m_previewCancel.reset();
                const bool valid=!cancel->load(std::memory_order_relaxed);
                if(qEnvironmentVariableIsSet("PHENIX_PREVIEW_PROFILE")||batch->pluginNs+batch->rasterNs>100000000)
                    qInfo("parameter preview: prepare=%.2fms plugin=%.2fms raster=%.2fms jobs=%zu cancelled=%d",
                        batch->prepareNs/1e6,batch->pluginNs/1e6,batch->rasterNs/1e6,batch->pending.size(),!valid);
                QElapsedTimer publishTiming;publishTiming.start();
                emit parameterPreviewsReady(valid?publishParameterPreviews(*batch,rendered):QVariantList{},valid);
                if(m_diagnosticRecording&&diagnosticGeneration==m_diagnosticGeneration)
                    diagnosticEvent("parameter_preview_result",{{"request",double(diagnosticRequest)},
                        {"prepare_us",double(batch->prepareNs/1000)},{"plugin_us",double(batch->pluginNs/1000)},
                        {"raster_us",double(batch->rasterNs/1000)},{"publish_notify_us",double(publishTiming.nsecsElapsed()/1000)},
                        {"jobs",double(batch->pending.size())},{"cancelled",!valid}});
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
        return applyParameterValue(id,key,value,true);
    }
    bool applyParameterValue(const QString &id,const QString &key,const QVariant &value,bool explicitEdit) {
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
        if(m_usePaletteDrawingDefaults&&explicitEdit&&isPaletteForeground(id,key)){
            m_explicitForegrounds.insert(id,next.toVariant());
            QSettings().setValue("ui/explicitBrushColors",m_explicitForegrounds);
        }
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
        if(m_diagnosticRecording)diagnosticEvent("parameter_apply",{{"tool",id},{"key",key},{"value",next},
            {"apply_us",double(applyNs/1000)},{"notify_us",double(notifyNs/1000)},{"refresh_scene",outcome.value("refresh_scene").toBool()}});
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
        if (isGesture(id)||hasPointPresenter(id)) setTool(id);
        else action(id, QVariant());
    }
    bool smoke(const QString &path);
    bool shellDeferredParameter();
    bool shellPreviewNavigation(double factor);
    void shellClearParameterPreviews();
    bool shellParameterStroke();
    bool pluginGallery(const QString &path,const QString &artifactDir);
    bool nativeDiagnosticReplay(const QByteArray &bytes,const QString &scratch);
    bool inputScenario(const QString &name,const QString &path,const QString &artifactDir);
    // What a person could tell about the document and the current interaction.
    QJsonObject visibleState() const;
#if defined(CANVAS_BUILD_VERIFICATION)
#endif
    bool contactSceneBench(const QString &path,const QString &artifactDir,bool expectGpu,bool historyOnly=false);
    bool largeCanvasBench(const QString &directory,const QString &artifactDir,bool expectGpu);
    bool benchmark(const QString &path,const QString &artifactDir);
    bool renderChecks(const QString &artifactDir);

    void paint(QPainter *p) override {
        p->save();
        p->setRenderHint(QPainter::Antialiasing);
        p->setRenderHint(QPainter::SmoothPixmapTransform);
        const auto previewView = m_preview.value("view").toObject();
        const auto view=viewTransform(previewView.isEmpty() ? m_view : previewView);
        if(!m_sheet.isEmpty()){
            QPainterPath sheet;sheet.addPolygon(view.map(QPolygonF(m_sheet)));sheet.closeSubpath();
            p->fillRect(boundingRect(),pageDeskColor());
            p->setClipPath(sheet,Qt::IntersectClip);
            p->fillPath(sheet,displayPaper().color);
        }
        if(const auto shown=displayPaper();!shown.layers().isEmpty() && !m_hybrid)
            canvas_paper::paint(p,shown,view,boundingRect());
        p->setWorldTransform(view, true);
        QSet<QString> hidden;
        for (const auto &id : m_preview.value("hidden_objects").toArray()) hidden.insert(key(id));
        if(!m_inlineHiddenObject.isEmpty())hidden.insert(m_inlineHiddenObject);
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
    void frontendPointTapped(const QString &tool,QPointF point);
    void interactionChanged();
    void historyAvailabilityChanged();
    void toolSettingsChanged();
    void toolMenuContextChanged();
    void systemBottomInsetChanged();
    void documentPaintChanged();
    void paperAppearanceChanged();
    void paperStyleChanged();
    void pagePatternChanged();
    void devicePaperChanged();
    void notebookPagesChanged();
    void documentToItemChanged();
    void inlineEditCommitRequested();
    void notebookChanged();
    void notebookLibraryChanged();
    void extensionSceneChanged();
    void viewportPreviewReady(const QString &key,const QImage &frame,const QString &status);
    void savedDestinationsChanged();
    void notebookStatusChanged();
    void notebookPageSaved(const QString &id);
    void pagePreviewReady(const QString &id,const QString &source);
    void pageExportFinished(bool ok,const QUrl &url);
    void notebookCopyFinished(bool ok,const QUrl &url);
    void pageExportBusyChanged();
    void fileImportBusyChanged();
    void fileImportFinished(bool ok,const QString &name);
    void parameterPreviewsReady(const QVariantList &results,bool valid);
    void errorChanged();
    void diagnosticChanged();
    void quickDrawChanged();
    void fingerDrawChanged();
    void threeFingerPageSwipeChanged();
    void notebookPageSwiped();
    void notebookAddPageRequested();
    void bindingsChanged();
    void viewScaleChanged();
    void snapViewZoomChanged();
    void snapViewPanChanged();
    void viewPanGuidesChanged();
    void viewZoomGestureChanged();
    void viewRotationChanged();
    void rotationEnabledChanged();
    void snapViewRotationChanged();
    void viewRotationGestureChanged();
    void contactPathChanged();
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
    void mousePressEvent(QMouseEvent *e) override;
    void mouseMoveEvent(QMouseEvent *e) override;
    void mouseReleaseEvent(QMouseEvent *e) override;
    void mouseUngrabEvent() override;
    void hoverMoveEvent(QHoverEvent *e) override;
    void keyPressEvent(QKeyEvent *e) override;
    void keyReleaseEvent(QKeyEvent *e) override;
    void focusOutEvent(QFocusEvent *e) override;
    void hoverLeaveEvent(QHoverEvent *) override;
    void touchEvent(QTouchEvent *e) override;
    // The Qt event adapter owns contact extraction; the same normalized
    // frame can be replayed without requiring a physical touchscreen.
    void handleTouch(QEvent::Type phase,const QList<QPointF> &points,QPointF release,
                     quint64 timestamp,Qt::KeyboardModifiers modifiers,const QJsonArray &nativeContacts={});
    void touchUngrabEvent() override;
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
    void wheelEvent(QWheelEvent *e) override;
    double magneticRotation(double raw,double speed){
        return canvas_zoom::rotationSnap(m_rotationMagnet,raw,
            m_snapViewRotation&&!m_nativeReplay&&!m_diagnosticRecording,speed);
    }
    void endPanGesture(){
        m_panHudIdle.stop();m_panX.reset();m_panY.reset();m_panGuideX=m_panGuideY=-1;
        m_panVelocityClock.invalidate();m_panSampleTime=0;
        if(!m_panGuides.isEmpty()){m_panGuides.clear();emit viewPanGuidesChanged();}
    }
    QPointF panCorrection(const QRectF &sheet,QPointF speed,bool xMoved,bool yMoved){
        if(!m_snapViewPan||m_sheet.isEmpty()||m_nativeReplay||m_diagnosticRecording){endPanGesture();return {};}
        // Snap the actual sheet centre or matching edges to the viewport.
        // Coordinates are Qt logical pixels (dp); infinite pages stay free.
        auto axis=[&](canvas_zoom::AdaptiveMagnet &magnet,int &guide,double center,double extent,double viewport,double velocity,bool moved){
            if(!moved&&!magnet.active())return 0.;
            const std::array<double,3> candidates{viewport/2.,extent/2.,viewport-extent/2.};
            const int nearest=int(std::min_element(candidates.begin(),candidates.end(),[&](double a,double b){
                return std::abs(a-center)<std::abs(b-center);
            })-candidates.begin());
            if(guide<0||(!magnet.active()&&guide!=nearest)){magnet.reset();guide=nearest;}
            // Express the value relative to its identified alignment guide,
            // so changing zoom/rotation cannot leave a stale edge target.
            const double error=center-candidates[guide];
            return magnet.apply(error,0.,true,velocity,canvas_zoom::panTuning)-error;
        };
        const QPointF correction(axis(m_panX,m_panGuideX,sheet.center().x(),sheet.width(),width(),speed.x(),xMoved),
                                 axis(m_panY,m_panGuideY,sheet.center().y(),sheet.height(),height(),speed.y(),yMoved));
        QVariantList guides;
        auto guide=[&](const canvas_zoom::AdaptiveMagnet &magnet,int index,double viewport,bool vertical){
            if(magnet.latched()){
                const double at=index==0?viewport/2.:index==1?0.:viewport;
                guides.append(QVariantMap{{"vertical",vertical},{"position",at}});
            }
        };
        guide(m_panX,m_panGuideX,width(),true);guide(m_panY,m_panGuideY,height(),false);
        if(guides!=m_panGuides){m_panGuides=guides;emit viewPanGuidesChanged();}
        return correction;
    }
    QPointF touchPanTarget(QPointF center,double factor,double rotation,QPointF speed){
        if(!m_snapViewPan||m_sheet.isEmpty())return center;
        QTransform gesture;gesture.translate(center.x(),center.y());gesture.rotateRadians(rotation);
        gesture.scale(factor,factor);gesture.translate(-m_navCenter.x(),-m_navCenter.y());
        const auto sheet=gesture.map(viewTransform(m_navBase).map(QPolygonF(m_sheet))).boundingRect();
        const auto delta=center-m_navCenter;
        return center+panCorrection(sheet,speed,std::abs(delta.x())>=2.,std::abs(delta.y())>=2.);
    }
    bool incrementalPan(QPointF pivot,QPointF delta,quint64 timestamp){
        const auto dt=velocityInterval(m_panVelocityClock,m_panSampleTime,timestamp);
        if(dt>250.){endPanGesture();m_panSampleTime=timestamp;}
        const QPointF previous(m_panX.correction(),m_panY.correction());
        const auto rawSheet=viewTransform(m_view).mapRect(m_sheet).translated(delta-previous);
        const auto correction=panCorrection(rawSheet,{canvas_zoom::speed(delta.x(),dt),canvas_zoom::speed(delta.y(),dt)},
            delta.x()!=0.,delta.y()!=0.);
        m_panHudIdle.start();
        return navigate(m_view,pivot,pivot+delta+correction-previous,1.,true);
    }
    void showRotationGesture(QPointF center,double start) {
        const bool latched=m_rotationMagnet.latched();
        if(m_rotationGestureActive&&m_rotationGestureCenter==center&&m_rotationGestureLatched==latched)return;
        if(!m_rotationGestureActive)m_rotationGestureStart=start;
        m_rotationGestureActive=true;
        m_rotationGestureCenter=center;
        m_rotationGestureLatched=latched;
        emit viewRotationGestureChanged();
    }
    void hideRotationLevel(){
        if(!m_rotationGestureActive)return;
        m_rotationGestureActive=false;
        m_rotationGestureLatched=false;
        emit viewRotationGestureChanged();
    }
    void endRotationGesture(){
        m_nativeRotationIdle.stop();
        m_nativeRawRotation.reset();
        m_rotationVelocityClock.invalidate();m_rotationSampleTime=0;
        m_rotationMagnet.reset();
        hideRotationLevel();
    }
    enum class ZoomInput { None, Native, Wheel };
    bool zoomSnapAllowed()const{
        // Native trace replay and recording remain independent of local settings.
        return m_snapViewZoom&&!m_nativeReplay&&!m_diagnosticRecording;
    }
    void showZoomGesture(QPointF center,double radius=44.,bool moved=true){
        const bool latched=m_zoomMagnet.latched();
        const double stop=latched?viewScale():0.;
        if(m_zoomGestureActive&&m_zoomGestureCenter==center&&m_zoomGestureStop==stop&&m_viewGuideRadius==radius&&m_zoomGestureMoved==moved)return;
        m_viewGuideRadius=radius;m_zoomGestureMoved=moved;
        m_zoomGestureStop=stop;
        m_zoomGestureActive=true;m_zoomGestureCenter=center;m_zoomGestureLatched=latched;
        emit viewZoomGestureChanged();
    }
    void endZoomGesture(){
        m_zoomHudIdle.stop();m_zoomMagnet.reset();m_zoomInput=ZoomInput::None;m_zoomVelocityClock.invalidate();m_zoomSampleTime=0;
        if(!m_zoomGestureActive)return;
        m_zoomGestureActive=false;m_zoomGestureLatched=false;m_zoomGestureStop=0.;
        emit viewZoomGestureChanged();
    }
    static double velocityInterval(QElapsedTimer &clock,quint64 &previous,quint64 timestamp){
        const auto elapsed=clock.isValid()?clock.restart():0;
        if(!clock.isValid())clock.start();
        const auto dt=timestamp?(timestamp>previous&&previous?timestamp-previous:0):elapsed;
        previous=timestamp;
        return double(dt);
    }
    bool incrementalZoom(QPointF pivot,double factor,ZoomInput input,quint64 timestamp=0){
        if(!std::isfinite(factor)||factor<=0.)return false;
        if(factor==1.)return true;
        const double current=viewScale();
        if(m_zoomInput!=input){endZoomGesture();m_zoomInput=input;m_zoomRaw=current;
            if(input==ZoomInput::Native)m_zoomSampleTime=m_nativeBeginTime;
        }
        // Accumulate unsnapped input. Otherwise repeated small increments
        // never escape a rendered scale that has latched to a landmark.
        const double beforeRaw=m_zoomRaw;
        m_zoomRaw=std::clamp(m_zoomRaw*factor,.01,100.);
        const auto dt=velocityInterval(m_zoomVelocityClock,m_zoomSampleTime,timestamp);
        const auto speed=canvas_zoom::speed(std::log(m_zoomRaw/beforeRaw),dt);
        const auto target=m_zoomMagnet.apply(m_zoomRaw,zoomSnapAllowed(),speed);
        if(target!=current&&!navigate(m_view,pivot,pivot,target/current,true))return false;
        showZoomGesture(pivot);
        m_zoomHudIdle.start();
        return true;
    }
    bool handleNativeGesture(Qt::NativeGestureType kind,QPointF pivot,double value,QPointF delta,quint64 timestamp=0) {
        if(!m_open||m_drawing||m_navigating)return false;
        if(kind==Qt::BeginNativeGesture||kind==Qt::EndNativeGesture){
            endRotationGesture();endZoomGesture();endPanGesture();
            m_nativeBeginTime=kind==Qt::BeginNativeGesture?timestamp:0;
            m_rotationSampleTime=m_nativeBeginTime;m_panSampleTime=m_nativeBeginTime;
            return true;
        }
        if(kind==Qt::ZoomNativeGesture)return incrementalZoom(pivot,1+value,ZoomInput::Native,timestamp);
        if(kind==Qt::PanNativeGesture)return incrementalPan(pivot,delta,timestamp);
        if(kind==Qt::RotateNativeGesture){
            if(!m_rotationEnabled)return true;
            if(!std::isfinite(value))return false;
            if(value==0.)return true;
            constexpr double pi=3.14159265358979323846,turn=2.*pi;
            const auto before=viewRotation();
            double change=value*pi/180.;
            if(m_snapViewRotation){
                // Native trackpads emit incremental packets. Retain the
                // unsnapped value even while the rendered angle is latched.
                m_nativeRawRotation=m_nativeRawRotation.value_or(before)+change;
                const auto dt=velocityInterval(m_rotationVelocityClock,m_rotationSampleTime,timestamp);
                const auto target=magneticRotation(*m_nativeRawRotation,canvas_zoom::speed(change,dt));
                change=std::remainder(target-before,turn);
            }
            showRotationGesture(pivot,before);
            // Backends should send EndNativeGesture; do not keep transient
            // chrome on-screen if an adapter omits the terminal packet.
            m_nativeRotationIdle.start();
            return std::abs(change)<1.e-10||navigate(m_view,pivot,pivot,1.,true,change);
        }
        return false;
    }
    bool eventFilter(QObject *watched, QEvent *event) override;
    bool popupPen(QTabletEvent *e);
    bool overPopup(QPointF scene) const;
    bool handleTablet(QTabletEvent *e,NativePenContact native);
private:
    QVariantList extensionContextSections(QPointF pos,bool selected=false,bool allowCreation=false){
        if(!m_open||m_diagnosticRecording||!m_extensionContextProvider.isCallable())return {};
        const auto result=m_extensionContextProvider.call({QJSValue(pos.x()),QJSValue(pos.y()),QJSValue(selected),QJSValue(allowCreation)});
        return result.isArray()?result.toVariant().toList():QVariantList{};
    }
    void stopPenContext(){m_penHold.stop();m_penHoldSections.clear();m_pointerSettingsMouse=false;}
    bool consumePenContext(bool present){
        if((!m_tablet&&!m_pointerSettingsMouse)||!m_drawing)return false;
        const auto pos=m_penHoldOrigin;
        if(!isEnabled()||!contains(pos)||overInputExclusion(mapToScene(pos))){
            stopPenContext();
            return false;
        }
        auto sections=std::exchange(m_penHoldSections,{});
        // A held resize handle remains available for a deliberate drag.
        if(sections.isEmpty()&&canvas_control_hit(m_gesture.tool().toUtf8().constData(),pos.x(),pos.y()))return false;
        if(!sections.isEmpty()&&sections.front().toMap().contains("open_settings")){
            // Keep the existing direct-settings hold for an object control.
        }else sections=extensionContextSections(pos)+sections;
        if(sections.isEmpty())return false;
        if(m_tablet)m_contextPenDevice=m_pointerDeviceId;
        if(m_diagnosticRecording)diagnosticEvent("pen_context_hold",{});
        cancel();
        if(present)emit contextRequested(sections,pos);
        return true;
    }
    bool hoverEligible(QPointF local,QPointF scene) const {
        return isEnabled()&&m_open&&!m_drawing&&!m_navigating&&contains(local)&&!overInputExclusion(scene);
    }
    void clearHover() {
        m_penHoverValid=false;
        if(m_hover.isEmpty())return;
        canvas_damage::FrameDamage damage;
        transientDamage(damage,m_hover);
        m_hover={};
        presentDamage(damage);
    }
    bool overInputExclusion(QPointF scene) const {
        const auto hit=[scene](const QPointer<QQuickItem> &item){
            return item&&item->isVisible()&&item->contains(item->mapFromScene(scene));
        };
        if(hit(m_inputExclusion)||hit(m_secondaryInputExclusion)||hit(m_auxiliaryInputExclusion)||
           hit(m_inlineInputExclusion))return true;
        if(!m_extensionInputHitTest.isCallable())return false;
        const auto result=m_extensionInputHitTest.call({QJSValue(scene.x()),QJSValue(scene.y())});
        return result.isBool()&&result.toBool();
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
        struct RouteScope{int &depth;explicit RouteScope(int &d):depth(d){++depth;}~RouteScope(){--depth;}} scope(m_routeDepth);
        const auto result=m_input.route(m_tool,m_drawing||m_navigating);
        for(const auto &value:result.value("effects").toArray()){
            const auto effect=value.toObject(); const auto target=effect.value("target").toString();
            if(effect.value("kind").toString()=="select") { if(isGesture(target)) setTool(target); continue; }
            if(target=="app.undo") undo();
            else if(target=="app.redo") redo();
            else if(target=="app.save") saveWithInlineEdit();
            else if(target=="app.paste"){
                const auto input=effect.value("input").toObject();
                const auto provider=input.value("target").toString();
                if(!m_diagnosticRecording&&m_extensionPasteHandler.isCallable()){
                    const auto result=m_extensionPasteHandler.call({QJSValue(provider)});
                    if(result.isError())fail(result.toString());
                }else if(!provider.isEmpty())
                    action(provider,input.value("input").toVariant());
            }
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
    QVariant toolValue(const QString &id,const char *key)const {
        for(const auto &item:m_tools){
            const auto tool=item.toMap();
            if(tool.value("id").toString()==id)return tool.value(key);
        }
        return {};
    }
    bool hasPointPresenter(const QString &id)const {
        return toolValue(id,"surfaces").toStringList().contains("canvas.surface.point-presenter");
    }
    bool isGesture(const QString &id) const {
        for (const auto &t : m_tools) {
            const auto map = t.toMap();
            if (map.value("id").toString() == id) return map.value("gesture").toBool();
        }
        return false;
    }
    bool fail(const QString &message) {
        if(m_diagnosticRecording)diagnosticEvent("error",{{"message",message.left(512)}});
        m_error = message; emit errorChanged(); return false;
    }
    void resetPageScene(){
        clearPaperColorPreview();clearPatternPreview();
        ++m_pageEpoch;
        m_zoomSettle.stop();m_prefetchIdle.stop();
        m_rasterInteractive=false;m_zoomPreview=false;m_prefetchRequested=false;m_prefetchDelta={};
        m_groups.clear();m_preparedGroups.clear();
        m_cache = {};
        m_viewCache.clear();m_worldTiles.clear();m_tileAnchorValid=false;
        m_cachedCount = 0;
        m_order = {};m_sceneBounds.reset();m_sceneSlots.clear();
        m_liveIds = {};m_sceneWireRevision.clear();
        m_images.clear();
    }
    static constexpr double UnitsPerMillimetre=96./25.4;
    QColor pageDeskColor() const{return m_pageDesk;}
    QColor devicePaperColor() const {
        return !m_customDevicePaper&&m_defaultPaper.isValid()?m_defaultPaper:m_paper.color;
    }
    void refreshDevicePaper(const QColor &previous) {
        if(previous==devicePaperColor())return;
        ++m_paperAppearanceRevision;
        m_pagePreviews.clear();
        // Stale workers have distinct keys and cannot populate the new cache.
        m_pagePreviewPending.clear();
        emit paperAppearanceChanged();
        emit paperStyleChanged();
        emit devicePaperChanged();
    }
    void syncPaperFill(){
        setFillColor(m_sheet.isEmpty()?displayPaper().color:pageDeskColor());
        const auto color=devicePaperColor();
        if(m_open&&canvas_set_fallback_paper(color.red(),color.green(),color.blue())&&!m_documentPaper.isValid()){
            m_hover={};
            QTimer::singleShot(0,this,[this]{if(m_open&&!m_drawing)reload();});
        }
    }
    void refreshPages(){
        m_pages=object(canvas_notebook_pages()).toVariantMap();
        const auto pages=m_pages.value("pages").toList();
        const auto id=m_pages.value("active").toString();
        m_sheet={};
        for(const auto &entry:pages){
            const auto page=entry.toMap();
            if(page.value("id").toString()!=id)continue;
            const double w=page.value("width_mm").toDouble(),h=page.value("height_mm").toDouble();
            if(w>0.&&h>0.)m_sheet=QRectF(0.,0.,w*UnitsPerMillimetre,h*UnitsPerMillimetre);
            m_paper.pattern=canvas_paper::Pattern(page.value("pattern").toInt());
            m_paper.x=page.value("x").toDouble();
            m_paper.y=page.value("y").toDouble();
            break;
        }
        refreshPagePattern();
        syncPaperFill();
        emit paperStyleChanged();
        emit notebookPagesChanged();
    }
    void savePageView(){
        if(!m_viewPreference.isEmpty()&&!m_view.isEmpty()){
            QSettings preferences;
            const auto encoded=json(m_view);
            if(preferences.value(m_viewPreference).toByteArray()!=encoded){
                preferences.setValue(m_viewPreference,encoded);
                preferences.sync();
            }
        }
    }
    void restorePageView(){
        const auto id=m_pages.value("active").toString();
        m_viewPreference=m_notebookViewKey+"/page-"+id;
        QSettings preferences;
        const auto raw=preferences.value(m_viewPreference).toByteArray();
        if(!raw.isEmpty()&&canvas_view(raw.constData()))return;
        fitPageView();
    }
    void fitPageView(){
        const QSizeF size(std::max(width()-112.,1.),std::max(height()-80.,1.));
        fitPageView(QRectF(QPointF((width()-size.width())/2.,(height()-size.height())/2.),size),false,1.);
    }
    bool fitPageView(const QRectF &region,bool widthOnly,double maxScale){
        if(m_sheet.isEmpty()||region.isEmpty()||!qIsFinite(region.x())||!qIsFinite(region.y())||
           !qIsFinite(region.width())||!qIsFinite(region.height()))return false;
        const double wide=region.width()/m_sheet.width(),tall=region.height()/m_sheet.height();
        const double scale=std::clamp(widthOnly?wide:std::min(wide,tall),.01,maxScale);
        const auto top=region.center().y()-m_sheet.height()*scale/2.;
        const QPointF offset(region.center().x()-m_sheet.width()*scale/2.,
                             widthOnly?std::max(region.top(),top):top);
        return canvas_view(json(QJsonObject{{"offset",QJsonObject{{"x",offset.x()},{"y",offset.y()}}},{"scale",scale}}).constData());
    }
    bool applyPageAction(const QVariantMap &options){
        if(m_pageExportBusy)return fail(tr("Wait for the export before changing pages."));
        cancel();
        if(!canvas_notebook_page_action(payload(options).constData()))return fail(nativeGestureError("Could not change notebook page","Invalid page operation"));
        return true;
    }
    QVariantMap notebookPage(const QString &id)const{
        for(const auto &entry:m_pages.value("pages").toList()){
            const auto page=entry.toMap();
            if(page.value("id").toString()==id)return page;
        }
        return {};
    }
    // Titles and bookmarks are stored at once. They leave the open page and
    // its undo history alone.
    bool labelNotebook(const QVariantMap &options){
        // Repeat an interrupted autosave, whose result is not reported.
        if(m_autosaveRunning)m_save.start();
        drainAutosave();
        if(!canvas_notebook_page_action(payload(options).constData()))
            return fail(takeNativeError(tr("Could not change this notebook.")));
        m_pages=object(canvas_notebook_pages()).toVariantMap();
        emit notebookPagesChanged();
        return true;
    }
    bool changeNotebookPage(const QVariantMap &options){
        emit inlineEditCommitRequested();
        if(m_inlineInputExclusion&&m_inlineInputExclusion->isVisible())return false;
        if(m_diagnosticRecording)return fail("Stop diagnostic recording before changing pages");
        if(!m_open || m_navigating)return false;
        const bool saving=m_autosaveRunning||m_save.isActive();
        drainAutosave();
        if(!applyPageAction(options)){
            if(saving)m_save.start();
            return false;
        }
        // Clipboard, reordering and visibility changes on inactive pages
        // retain the actual editor, its undo history and viewport.
        const auto catalog=object(canvas_notebook_pages()).toVariantMap();
        if(catalog.value("active")==m_pages.value("active")){
            m_pages=catalog;
            emit notebookPagesChanged();
            if(saving)m_save.start();
            return true;
        }
        savePageView();
        setNotebookStatus(tr("Saved on this device"));
        m_save.stop();
        m_input.reset();m_navCount=0;
        m_touchContacts=false;m_touchBlocked=false;m_pageSwipe.reset();
        cancelParameterPreviews();m_parameterPreviews.clear();
        m_precision=1.;canvas_input_precision(m_precision);
        refreshPages();restorePageView();refreshDocumentPaint();
        applyPaletteForeground();
        resetPageScene();reload(true);repaintDocumentPaint();
        emit toolSettingsChanged();
        return true;
    }
    static QVariantList rgbList(const QColor &c){return {c.red(),c.green(),c.blue()};}
    QColor newPaperColor() const {
        if(!m_usePaletteDrawingDefaults)return {};
        const auto saved=QJsonDocument::fromJson(QSettings().value("ui/paperStyle").toString().toUtf8()).object();
        if(saved.value("customColor").toBool()){
            const QColor manual(saved.value("color").toString());
            if(manual.isValid()&&manual.alpha()==255)return manual;
        }
        // An unset document paper follows the current device palette. Do not
        // write the resolved RGB into the notebook just because it was created.
        return {};
    }
    bool isPaletteForeground(const QString &tool,const QString &key) const {
        if(key.isEmpty())return false;
        return std::any_of(m_tools.cbegin(),m_tools.cend(),[&](const QVariant &entry){
            const auto t=entry.toMap();
            return t.value("id").toString()==tool&&t.value("palette_foreground").toString()==key;
        });
    }
    QColor defaultPencilOnPaper() const {
        const auto luminance=[](const QColor &c){
            const auto linear=[](double n){return n<=.04045?n/12.92:std::pow((n+.055)/1.055,2.4);};
            return .2126*linear(c.redF())+.7152*linear(c.greenF())+.0722*linear(c.blueF());
        };
        const double paper=luminance(effectivePaper().color);
        const auto contrast=[&](const QColor &c) {
            const double ink=luminance(c);
            return (std::max(ink,paper)+.05)/(std::min(ink,paper)+.05);
        };
        if(contrast(m_defaultPencil)>=4.5)return m_defaultPencil;
        if(contrast(m_defaultPaper)>=4.5)return m_defaultPaper;
        return contrast(Qt::white)>contrast(Qt::black)?QColor(Qt::white):QColor(Qt::black);
    }
    void queuePaletteForeground(){
        if(!m_usePaletteDrawingDefaults||m_paletteForegroundPending)return;
        m_paletteForegroundPending=true;
        QTimer::singleShot(0,this,[this]{applyPaletteForeground();});
    }
    void applyPaletteForeground(){
        m_paletteForegroundPending=false;
        if(!m_usePaletteDrawingDefaults||!m_open||!m_defaultPencil.isValid())return;
        if(m_drawing){m_paletteForegroundDeferred=true;return;}
        m_paletteForegroundDeferred=false;
        const auto color=rgbList(defaultPencilOnPaper());
        for(const auto &entry:m_tools){
            const auto t=entry.toMap();
            const auto key=t.value("palette_foreground").toString();
            if(key.isEmpty())continue;
            const auto id=t.value("id").toString();
            const auto values=menu(id).value("panel").toMap().value("values").toMap();
            if(!values.value("color_slot").toString().isEmpty())continue;
            const auto wanted=m_explicitForegrounds.value(id,color).toList();
            if(wanted.size()==3&&values.value(key).toList()!=wanted)
                applyParameterValue(id,key,wanted,false);
        }
    }
    canvas_paper::Style effectivePaper() const {
        auto style=m_paper;
        style.color=m_documentPaper.isValid()?m_documentPaper:devicePaperColor();
        style.contributed=m_patternLayers;
        return style;
    }
    canvas_paper::Style displayPaper() const {
        auto style=effectivePaper();
        if(m_previewPaper.isValid())style.color=m_previewPaper;
        if(m_previewLayers)style.contributed=m_previewLayers;
        return style;
    }
    // Request a complete item paint after the new background and scene
    // arrive together; the retained Rust delta and geometry remain exact.
    void repaintDocumentPaint(){
        update(boundingRect().toAlignedRect());
        if(window())window()->update();
    }
    void refreshPagePattern(){
        const auto next=object(canvas_page_pattern());
        const auto values=next.toVariantMap();
        if(values==m_pagePattern)return;
        m_pagePattern=values;
        m_patternLayers.reset();
        if(next.contains("layers"))m_patternLayers=canvas_paper::Layer::list(next.value("layers").toArray());
        if(!m_pages.isEmpty()&&m_pages.value("active").isValid()){
            // The page list names the pattern of each page.
            const auto pages=object(canvas_notebook_pages()).toVariantMap();
            if(!pages.isEmpty()&&pages!=m_pages){m_pages=pages;emit notebookPagesChanged();}
        }
        emit pagePatternChanged();
    }
    bool refreshDocumentPaint(){
        const auto data=object(canvas_document_paint());
        const auto next=data.toVariantMap();
        if(next==m_documentPaint)return false;
        const auto rgb=data.value("paper_rgb").toArray();
        m_documentPaper=rgb.size()==3?QColor(rgb[0].toInt(),rgb[1].toInt(),rgb[2].toInt()):QColor();
        m_documentPaint=next;
        refreshPagePattern();
        queuePaletteForeground();
        syncPaperFill();
        update();
        emit documentPaintChanged();
        emit paperAppearanceChanged();
        return true;
    }
    void changed() {
        reload();
        if(!m_nativeReplay){
            invalidatePagePreview();
            queueDocumentSave();
        }
    }
    void fitDrawing();
    void rememberNotebook(const QString &path){
        QSettings prefs;
        auto paths=prefs.value("ui/recentNotebooks").toStringList();
        paths.removeAll(path);paths.prepend(path);
        while(paths.size()>8)paths.removeLast();
        prefs.setValue("ui/recentNotebooks",paths);
    }
    void setNotebookStatus(const QString &status){
        if(m_notebookStatus==status)return;
        m_notebookStatus=status;emit notebookStatusChanged();
    }
    QString pagePreviewKey(const QString &id)const{
        return QString::number(m_notebookGeneration)+"/"+id+"/"+QString::number(m_previewRevisions.value(id))
            +"/"+QString::number(m_paperAppearanceRevision);
    }
    void invalidatePagePreview(){
        const auto id=m_pages.value("active").toString();
        m_pagePreviews.remove(pagePreviewKey(id));
        ++m_previewRevisions[id];
        ++m_viewportRevision;
    }
    using PageOutput=std::shared_ptr<CanvasPageOutput>;
    static PageOutput pageOutput(const QString &id){
        return PageOutput(canvas_page_output(id.toUtf8().constData()),canvas_page_output_free);
    }
    void reload(bool reset = false);
    bool pageAcceptsInput(QPointF point,const QString &tool)const{
        if(m_sheet.isEmpty()||toolValue(tool,"beyond_page").toBool())return true;
        bool ok=false;
        const auto inverse=viewTransform(m_view).inverted(&ok);
        return ok&&m_sheet.contains(inverse.map(point));
    }
    void begin(const QJsonObject &s,const QString &resolved={}){begin(typedSample(s),resolved);}
    void begin(const CanvasPointerSample &s,const QString &resolved={},const QJsonObject &invocation={}){
        const auto tool=isGesture(resolved)?resolved:m_tool;
        if (tool.isEmpty()) return;
        if(!pageAcceptsInput(QPointF(s.x,s.y),tool))return;
        const auto wire=invocation.isEmpty()?QByteArray("null"):json(invocation);
        if(!canvas_gesture_invocation(tool.toUtf8().constData(),wire.constData())){
            fail("Invalid gesture invocation");return;
        }
        m_zoomPreview=false;m_rasterInteractive=false;m_zoomSettle.stop();
        m_prefetchIdle.stop();m_prefetchRequested=false;m_prefetchDelta={};
        m_gesture.begin(tool,invocation);
        m_drawing = true;
        m_preview = {};m_preparedPreview.clear();
        // The hover disappears when a gesture starts, even before the
        // first preview arrives. Include its old pixels in the update.
        canvas_damage::FrameDamage damage;transientDamage(damage,m_hover);
        m_hover = {};presentDamage(damage);
        if(m_diagnosticRecording)diagnosticEvent("gesture_begin",{{"epoch",double(m_gesture.epoch())},{"tool",m_gesture.tool()},{"invocation",m_gesture.invocation()}});
        append(s);
    }
    void append(const QJsonObject &s){append(typedSample(s));}
    void append(const CanvasPointerSample &s){
        // Retain every delivered sample; never silently truncate a gesture.
        m_gesture.append(s);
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
        return stage+": "+takeNativeError(fallback);
    }
    // Takes ownership.
    static QString nativeString(char *raw){
        const auto text=QString::fromUtf8(raw);
        if(raw)canvas_free_string(raw);
        return text;
    }
    // Why the last native call on this thread failed.
    static QString takeNativeError(const QString &fallback){
        const auto detail=nativeString(canvas_take_error());
        return detail.isEmpty()?fallback:detail;
    }
    void preview() {
        if (!m_drawing) return;
        const auto tail=m_gesture.previewTail();
        if(tail.count==0 && m_preview.contains("groups"))return;
        QElapsedTimer diagnosticTiming;if(m_diagnosticRecording)diagnosticTiming.start();
        canvas_damage::FrameDamage damage;
        transientDamage(damage,m_preview);
        using Packet=std::unique_ptr<CanvasGeometryPacket,decltype(&canvas_geometry_free)>;
        Packet packet(canvas_preview_geometry(m_gesture.tool().toUtf8().constData(),tail.samples,tail.count,tail.epoch,tail.offset),canvas_geometry_free);
        QJsonObject next;
        if(packet){
            const auto *meta=canvas_geometry_metadata(packet.get());
            if(meta)next=QJsonDocument::fromJson(QByteArray::fromRawData(meta,qsizetype(std::strlen(meta)))).object();
        }
        if(!packet||!prepareTypedPreview(next,canvas_geometry_data(packet.get()),canvas_geometry_count(packet.get()),tail.offset!=0)){
            // The previous prepared packet is immutable until a complete
            // replacement succeeds. Keep it visible and retry from zero.
            m_gesture.restartPreview();
            fail(nativeGestureError("Preview failed",packet?"invalid native geometry packet":"no native preview packet"));
        }else{
            m_preview=next;m_gesture.acceptPreview();
            const bool contact=std::any_of(m_preparedPreview.begin(),m_preparedPreview.end(),[](const auto &g){return g.contact&&!g.contact->meshes.empty();});
            updateContactPath(!contact?QString():m_hybrid?QStringLiteral("GPU contact shader"):QStringLiteral("CPU contact tiles"));
        }
        transientDamage(damage,m_preview);
        presentDamage(damage);
        if(m_diagnosticRecording)diagnosticEvent("preview",{{"epoch",double(m_gesture.epoch())},{"start",double(tail.offset)},
            {"count",double(tail.count)},{"accepted",m_gesture.previewTail().count==0},{"duration_us",double(diagnosticTiming.nsecsElapsed()/1000)}});
    }
    QHash<QString,QVariantMap> m_pendingParameters;
    void finish() {
        m_frame.stop();
        const auto pending=std::exchange(m_pendingParameters,{});
        QElapsedTimer diagnosticTiming;if(m_diagnosticRecording)diagnosticTiming.start();
        const bool ok=canvas_commit_samples(m_gesture.tool().toUtf8().constData(),m_gesture.samples().data(),m_gesture.samples().size());
        if(m_diagnosticRecording)diagnosticEvent("commit",{{"epoch",double(m_gesture.epoch())},{"tool",m_gesture.tool()},
            {"count",double(m_gesture.samples().size())},{"ok",ok},{"duration_us",double(diagnosticTiming.nsecsElapsed()/1000)}});
        const auto error=ok?QString():nativeGestureError("Gesture failed","native commit returned false");
        cancel();
        if (ok) {changed();emit toolMenuContextChanged();} else fail(error);
        for(auto tool=pending.cbegin();tool!=pending.cend();++tool)
            for(auto parameter=tool.value().cbegin();parameter!=tool.value().cend();++parameter)
                setParameter(tool.key(),parameter.key(),parameter.value());
    }
    void cancel() {
        if(m_diagnosticRecording&&(m_drawing||m_navigating))diagnosticEvent("gesture_end",{{"epoch",double(m_gesture.epoch())},
            {"samples",double(m_gesture.samples().size())},{"navigation",m_navigating}});
        if(m_open)canvas_gesture_invocation(nullptr,nullptr);
        m_gesture.clear();
        endRotationGesture();endZoomGesture();endPanGesture();
        m_pendingParameters.clear();
        m_frame.stop(); m_hold.stop(); stopPenContext(); m_navCount=0; m_drawing = false; m_tablet = false; m_navigating = false; m_touchDrawing = false; m_mouseButton=Qt::NoButton;
        m_preview = {};m_preparedPreview.clear();m_cpuContactPrefixTiles.clear(); m_hover = {}; update();
        if(m_paletteForegroundDeferred)queuePaletteForeground();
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
        enum class Kind { Dynamic, Path, Points, Ribbon, PlacementRaster } kind=Kind::Dynamic;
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
        QJsonObject paint;
        std::shared_ptr<const canvas_path_paint::Band> paintBand;
        canvas_path_paint::Raster paintRaster;
        QJsonObject dynamic;
        QImage placementRaster;
        QRectF placementRect;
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
    void updateSceneBounds(const QJsonArray &old,const QJsonArray &groups,bool reset,qsizetype appendFrom){
        if(reset||!m_sceneBounds){rebuildSceneBounds();return;}
        const auto common=appendFrom>=0?appendFrom:std::min(old.size(),m_order.size());
        if(appendFrom<0&&old!=m_order)for(qsizetype i=0;i<common;++i){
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
        out.paint=d.value("paint").toObject();
        if(!out.paint.isEmpty())out.brush=canvas_path_paint::brush(out.paint);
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
        const auto mode=out.paint.value("mode").toString();
        if(mode=="band"){
            if(prior&&prior->paint==out.paint)out.paintBand=prior->paintBand;
            else out.paintBand=std::make_shared<const canvas_path_paint::Band>(canvas_path_paint::prepareBand(out.paint));
        }
        else if(mode=="pins"){
            if(prior&&prior->paint==out.paint&&count==0&&out.pathReady)
                out.paintRaster=prior->paintRaster;
            else out.paintRaster=canvas_path_paint::field(out.paint,preparedPath(out),live);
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
    static void paintPath(QPainter *p,const PreparedPrimitive &d){
        const auto &path=preparedPath(d);
        if(d.paintBand&&d.paintBand->valid)canvas_path_paint::drawBand(p,path,*d.paintBand);
        else if(!d.paintRaster.pixels.isNull())canvas_path_paint::draw(p,path,d.paintRaster);
        else p->drawPath(path);
    }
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
        case PreparedPrimitive::Kind::PlacementRaster:{
            if(!d.placementRaster.isNull()&&d.placementRect.isValid()){
                auto fit=QSizeF(d.placementRaster.size());
                fit.scale(d.placementRect.size(),Qt::KeepAspectRatio);
                const auto center=d.placementRect.center();
                p->drawImage(QRectF(center-QPointF(fit.width()/2.,fit.height()/2.),fit),d.placementRaster);
            }
            break;
        }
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
    static bool collectCoverage(const PreparedPrimitive &d,const QTransform &transform,std::vector<CoverageColor> &colors,const QString &identity={}){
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
    // Paint an independent committed scene, without overlays or viewport
    // state. Both outputs reuse the native geometry and coverage routines.
    static QImage renderPage(CanvasPageOutput *snapshot,QColor fallback,int longest,const QRectF &region,bool paper,
                             QSizeF *physicalSize=nullptr,double rotation=0.,
                             const std::function<void(QPainter&,const QString&,const QJsonObject&)> &composite={},
                             bool camera=false);
    struct ViewportComposition {
        int remaining=12,cycles=0,limited=0;
        QSet<QString> path;
        bool incomplete=false;
        const std::atomic_bool *stopping=nullptr;
        QCache<QByteArray,QImage> cameras{16*1024*1024};
    };
    static QImage renderViewportScene(CanvasPageOutput *root,CanvasPageOutput *snapshot,const QString &page,
                                      QColor surface,int longest,const QRectF &region,bool paper,
                                      QSizeF *physicalSize,double rotation,int depth,ViewportComposition &state);
    static QImage renderViewportCamera(CanvasPageOutput *root,const QJsonObject &camera,QColor surface,
                                       int longest,int depth,ViewportComposition &state);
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
        HybridRoot(){
            appendChildNode(desk);
            appendChildNode(sheet);
            sheet->setGeometry(new QSGGeometry(QSGGeometry::defaultAttributes_Point2D(),4));
            sheet->geometry()->setDrawingMode(QSGGeometry::DrawTriangleStrip);
            sheet->setFlag(QSGNode::OwnsGeometry,true);
        }
        QSGSimpleRectNode *desk=new QSGSimpleRectNode;
        QSGClipNode *sheet=new QSGClipNode;
        quint64 pageEpoch=0;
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
        auto *root=static_cast<HybridRoot*>(old);
        if(!root||root->pageEpoch!=m_pageEpoch){
            delete root;
            root=new HybridRoot;
            root->pageEpoch=m_pageEpoch;
        }
        auto *sheet=root->sheet;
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
            auto *expected=last?last->nextSibling():sheet->firstChild();
            if(node!=expected){
                if(node->parent()==sheet)sheet->removeChildNode(node);
                if(expected)sheet->insertChildNodeBefore(node,expected);
                else sheet->appendChildNode(node);
            }
            last=node;
            root->nodes.insert(key,node);
            return node;
        };
        const auto previewView=m_preview.value("view").toObject();
        const auto view=viewTransform(previewView.isEmpty()?m_view:previewView);
        root->desk->setRect(m_sheet.isEmpty()?QRectF():boundingRect());
        root->desk->setColor(pageDeskColor());
        sheet->setIsRectangular(m_sheet.isEmpty());
        sheet->setClipRect(boundingRect());
        if(!m_sheet.isEmpty()){
            auto *vertices=sheet->geometry()->vertexDataAsPoint2D();
            const QPointF corners[]={m_sheet.topLeft(),m_sheet.bottomLeft(),m_sheet.topRight(),m_sheet.bottomRight()};
            for(int i=0;i<4;++i){
                const auto pt=view.map(corners[i]);
                vertices[i].set(float(pt.x()),float(pt.y()));
            }
            sheet->markDirty(QSGNode::DirtyGeometry);
        }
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
        paper->setRect(boundingRect());paper->setColor(displayPaper().color);
        if(const auto shown=displayPaper();!shown.layers().isEmpty()) {
            auto *marks=static_cast<canvas_paper::SceneMarks*>(retain("paper-marks",[]{return new canvas_paper::SceneMarks;}));
            marks->sync(shown,view,boundingRect());
        }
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
        for(auto *node:previous){sheet->removeChildNode(node);delete node;}
        return root;
    }
    // Select the native backend from Qt's graphics capabilities, once per
    // item lifetime. There is no persisted renderer selection or feature flag.
    canvas_paper::Style m_paper;
    QVariantMap m_documentPaint;
    QColor m_previewPaper;
    QVariantMap m_pagePattern;
    std::optional<QList<canvas_paper::Layer>> m_patternLayers,m_previewLayers;
    QColor m_documentPaper,m_defaultPaper,m_defaultPencil,m_pageDesk=QColor("#666b75");
    bool m_customDevicePaper=false;
    quint64 m_paperAppearanceRevision=0;
    QVariantMap m_explicitForegrounds;
    bool m_usePaletteDrawingDefaults=false,m_paletteForegroundPending=false,m_paletteForegroundDeferred=false;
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
    QString m_contactPath;
    InputAdapter m_input;
    QJsonArray m_profile;
    bool m_profileLoaded=false;
    Qt::MouseButton m_mouseButton=Qt::NoButton;
    qint64 m_pointerDeviceId=0;
    bool m_touchContacts=false,m_touchBlocked=false,m_threeFingerPageSwipe=true;
    PageSwipe m_pageSwipe;
    QPointer<QQuickWindow> m_window;
    qreal m_systemBottomInset=0.;
    QString m_toolPopupCapability;
    QJSValue m_extensionInputHitTest,m_extensionDestinationHandler;
    QJSValue m_extensionContextProvider;
    QJSValue m_extensionPasteHandler;
    QPointer<QQuickItem> m_inputExclusion,m_secondaryInputExclusion,m_auxiliaryInputExclusion,m_inlineInputExclusion;
    QString m_inlineHiddenObject;
    std::optional<qint64> m_uiTabletDevice,m_popupPenDevice;
    struct FrontendPenTap {qint64 device;QPointF origin;QString tool;bool moved=false;};
    std::optional<FrontendPenTap> m_frontendPenTap;
    QVariantList m_tools;
    static constexpr size_t parameterPreviewBudget=16u*1024u*1024u;
    bool m_fileImportBusy=false;
    QThreadPool m_previewWorkers,m_pageWorkers;
    QCache<QString,QString> m_pagePreviews{4*1024*1024};
    QSet<QString> m_pagePreviewPending;
    QHash<QString,quint64> m_previewRevisions;
    quint64 m_notebookGeneration=0;
    QString m_notebookPath,m_notebookStatus;
    bool m_pageExportBusy=false;
    std::atomic_bool m_pageStopping{false};
    void publishPlacementRaster(const QString &id,const QImage &image);
    QCache<QString,QVariantMap> m_viewportPreviews{16*1024*1024};
    QSet<QString> m_viewportPending;
    quint64 m_viewportRevision=0;
    bool m_previewInFlight=false;
    std::shared_ptr<std::atomic_bool> m_previewCancel;
    canvas_tiles::Cache<QVariantMap> m_parameterPreviews{parameterPreviewBudget,int(canvas_tiles::side),64};
    QString m_tool, m_error;
    CanvasGestureSession m_gesture;
    bool m_diagnosticRecording=false,m_nativeReplay=false,m_quickDraw=false;
    bool m_acceptTabDown=false;
    int m_routeDepth=0;
    QByteArray m_diagnosticBytes;
    bool m_diagnosticPartial=false;
    QElapsedTimer m_diagnosticClock;
    QJsonObject m_diagnosticMetadata;
    QJsonArray m_diagnosticEvents;
    QHash<qint64,int> m_diagnosticDevices;
    bool m_diagnosticRawTruncated=false;
    QMetaObject::Connection m_diagnosticFrameConnection;
    quint64 m_diagnosticGeneration=0,m_diagnosticPreviewRequest=0;
    qsizetype m_diagnosticLastStage=-1;
    int diagnosticDevice(const QPointingDevice *device);
    void diagnosticEvent(const QString &kind,QJsonObject data);
    void diagnosticMouse(const QMouseEvent *e);
    void diagnosticKey(const QKeyEvent *e);

    QVariantMap m_interaction;
    bool m_canUndo=false,m_canRedo=false;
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
    QString m_sceneWireRevision;
    QJsonObject m_view, m_preview, m_hover;
    QString m_viewPreference,m_notebookViewKey;
    QVariantMap m_pages;
    QRectF m_sheet;
    quint64 m_pageEpoch=1;
    QThreadPool m_saveWorker;
    quint64 m_autosaveToken=0,m_saveRevision=0;
    bool m_autosaveRunning=false,m_autosavePending=false;
    QTimer m_frame, m_save, m_hold,m_penHold,m_zoomSettle,m_prefetchIdle,m_nativeRotationIdle,m_zoomHudIdle,m_panHudIdle;
    QPointF m_penHoldOrigin;
    QVariantList m_penHoldSections;
    bool m_pointerSettingsMouse=false;
    std::optional<qint64> m_contextPenDevice;
    QPointF m_prefetchDelta;
    std::atomic<bool> m_prefetchRequested{false};
    bool m_zoomPreview=false,m_rasterInteractive=false;
    QPointF m_holdOrigin;
    QPointF m_penHoverPosition;
    bool m_penHoverValid=false,m_nativeBarrelBridge=false,m_nativePenHoverActive=false;
    PenBarrelGesture m_barrel;
    bool m_holdMoved=false;
    int m_navCount=0;
    double m_precision=1.;
    bool m_cull=true;
    QJsonObject m_navBase;
    QPointF m_navCenter;
    double m_navSpan=1.;
    QList<qint64> m_navIds;
    bool m_rotationEnabled=true,m_snapViewRotation=true,m_navRotationAcquired=false,m_navZoomAcquired=false;
    quint64 m_navSampleTime=0;
    double m_navLastSpan=1.,m_navLastAngle=0.;
    double m_viewGuideRadius=44.;
    bool m_zoomGestureMoved=false;
    QElapsedTimer m_rotationVelocityClock,m_zoomVelocityClock;
    quint64 m_rotationSampleTime=0,m_zoomSampleTime=0,m_nativeBeginTime=0;
    std::optional<double> m_nativeRawRotation;
    canvas_zoom::AdaptiveMagnet m_rotationMagnet,m_panX,m_panY;
    bool m_snapViewPan=true;
    int m_panGuideX=-1,m_panGuideY=-1;
    QVariantList m_panGuides;
    QElapsedTimer m_panVelocityClock;
    quint64 m_panSampleTime=0;
    QPointF m_navLastCenter;
    double m_navRawRotation=0.,m_navTwistOffset=0.;
    canvas_zoom::Magnet m_zoomMagnet;
    ZoomInput m_zoomInput=ZoomInput::None;
    QPointF m_zoomGestureCenter;
    double m_zoomGestureStop=0.,m_zoomRaw=1.;
    bool m_snapViewZoom=true,m_zoomGestureActive=false,m_zoomGestureLatched=false;
    QPointF m_rotationGestureCenter;
    double m_rotationGestureStart=0.;
    bool m_rotationGestureActive=false,m_rotationGestureLatched=false;
    bool m_open=false, m_drawing=false, m_tablet=false, m_navigating=false, m_fingerDraw=false, m_touchDrawing=false;
};
