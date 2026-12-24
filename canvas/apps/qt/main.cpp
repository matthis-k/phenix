#include <QScopeGuard>
#include "canvas_item.h"
#include "frontend_startup.h"
#include "textured_mesh_item.h"
#include "construction_icon_provider.h"
#include "system_appearance.h"
#include <QQuickStyle>
#include <QQmlEngine>
#include <QIcon>
#include <QJsonArray>
#include <QQmlError>
#include <QQmlExpression>
#include <QtQml/qqmlextensionplugin.h>
Q_IMPORT_QML_PLUGIN(Phenix_UiPlugin)
#include <QLibraryInfo>
#include <cstdio>
#include <QEventLoop>
#include <QTimer>
#include <QtMath>
#include <QPdfWriter>
#include <QMouseEvent>
#include <QClipboard>
#include <QMimeData>
#include <QAccessible>
#include <qpa/qwindowsysteminterface.h>
#include <initializer_list>
#include "canvas_shell.h"
#if defined(CANVAS_BUILD_VERIFICATION)
#include "canvas_control.h"
#endif
#ifdef Q_OS_ANDROID
#include <QJniEnvironment>
namespace {
QPointer<CanvasItem> androidCanvas;
void JNICALL nativeBarrelState(JNIEnv *,jclass,jfloat x,jfloat y,jboolean down,jboolean contact,jboolean reset){
    // Activity callbacks run on Android's UI thread, not Qt's GUI thread.
    // Forward normalized state, not a platform-specific menu decision.
    if(auto *app=QCoreApplication::instance()){
        QMetaObject::invokeMethod(app,[x,y,down,contact,reset]{
            if(androidCanvas)androidCanvas->observeNativeBarrel({x,y},down,contact,reset);
        },Qt::QueuedConnection);
    }
}
void JNICALL nativeBottomInset(JNIEnv *,jclass,jint pixels) {
    if(auto *app=QCoreApplication::instance())
        QMetaObject::invokeMethod(app,[pixels]{
            if(androidCanvas)androidCanvas->setSystemBottomInsetPixels(pixels);
        },Qt::QueuedConnection);
}
void JNICALL nativeNotebookResult(JNIEnv *, jclass, jstring id, jstring uri) {
    const auto token = QJniObject(id).toString();
    const auto destination = uri ? QJniObject(uri).toString() : QString();
    if (auto *app = QCoreApplication::instance()) {
        QMetaObject::invokeMethod(app, [token, destination] {
            if (androidCanvas) androidCanvas->resumeNotebookCopy(token, destination);
        }, Qt::QueuedConnection);
    }
}
void installAndroidBridges(CanvasItem *canvas){
    constexpr auto activity="dev/phenix/canvas/qtpreview/CanvasActivity";
    androidCanvas=canvas;
    QJniEnvironment env;
    constexpr auto picker = "dev/phenix/canvas/qtpreview/NotebookCopyPicker";
    if (env.registerNativeMethods(picker, {{"nativeResult", "(Ljava/lang/String;Ljava/lang/String;)V",
                                             reinterpret_cast<void*>(&nativeNotebookResult)}}))
        QJniObject::callStaticMethod<void>(picker, "connect", "()V");
    else qWarning("Android notebook result registration failed");
    constexpr auto dock="dev/phenix/canvas/qtpreview/DockGestures";
    if(env.registerNativeMethods(dock,{{"nativeBottomInset","(I)V",reinterpret_cast<void*>(&nativeBottomInset)}}))
        QJniObject::callStaticMethod<void>(dock,"setBottomInsetBridgeReady","()V");
    else qWarning("Android bottom inset bridge registration failed");
    if(env.registerNativeMethods(activity,{{"nativeBarrelState","(FFZZZ)V",reinterpret_cast<void*>(&nativeBarrelState)}})){
        canvas->setNativeBarrelBridge(true);
        QJniObject::callStaticMethod<void>(activity,"setHoverBridgeReady","(Z)V",jboolean(true));
    }else{
        qWarning("Android native stylus hover bridge registration failed");
    }
}
}
#endif

bool loadShell(QQmlApplicationEngine &engine, SystemAppearance &appearance,
                      std::optional<QByteArray> explicitProfile) {
    QByteArray manifest;
    if(explicitProfile) manifest=*explicitProfile;
    else {
        const auto args=QCoreApplication::arguments();
        const int overrideIndex=args.indexOf("--frontend-presenters");
        if(overrideIndex>=0&&overrideIndex+1>=args.size()){
            std::fprintf(stderr,"--frontend-presenters needs a trusted local manifest path\n");return false;
        }
        QFile profile(overrideIndex<0?":/qt/qml/Phenix/Canvas/presenters.json":args.at(overrideIndex+1));
        if(!profile.open(QIODevice::ReadOnly)){
            std::fprintf(stderr,"Cannot open frontend presenter profile: %s\n",qPrintable(profile.fileName()));return false;
        }
        manifest=profile.read(65537);
    }
    if(manifest.isEmpty()||manifest.size()>65536||manifest.contains('\0')){
        std::fprintf(stderr,"Invalid frontend presenter profile size or encoding\n");return false;
    }
    auto *registered=canvas_frontend_presenters(manifest.constData());
    if(!registered){
        auto *reason=canvas_take_error();
        std::fprintf(stderr,"Invalid frontend presenter profile: %s\n",reason?reason:"invalid registry");
        if(reason)canvas_free_string(reason);
        return false;
    }
    const auto presentations=QJsonDocument::fromJson(registered).object().toVariantMap();
    canvas_free_string(registered);
    engine.setInitialProperties({{QStringLiteral("systemAppearance"), QVariant::fromValue(&appearance)},
                                 {QStringLiteral("frontendPresenters"), presentations}});
    auto *icons=new ConstructionIconProvider;
    engine.addImageProvider("construction-icons",icons);
#if defined(CANVAS_BUILD_VERIFICATION)
    // Exercise the actual provider when running the shell/visual tests.
    if(QCoreApplication::arguments().contains("--shell-test")||QCoreApplication::arguments().contains("--icon-test")){
        const auto id=QJsonDocument(QJsonArray{QStringLiteral("M 3 12 H 21"),QStringLiteral("M 12 12 V 3")}).toJson(QJsonDocument::Compact).toBase64(QByteArray::Base64UrlEncoding|QByteArray::OmitTrailingEquals);
        QSize extent;
        const auto first=icons->requestImage(QString::fromLatin1(id),&extent,QSize(144,144));
        const auto second=icons->requestImage(QString::fromLatin1(id),nullptr,QSize(144,144));
        if(first.isNull()||extent!=QSize(144,144)||first.cacheKey()!=second.cacheKey()){
            std::fprintf(stderr,"Construction icon asset cache failed\n");return false;
        }
    }
#endif
    QObject::connect(&engine,&QQmlApplicationEngine::warnings, &engine,
        [](const QList<QQmlError> &errors){
            for(const auto &error:errors)std::fprintf(stderr,"QML: %s\n",qPrintable(error.toString()));
        });
    std::fprintf(stderr,"QML imports: %s\n",qPrintable(engine.importPathList().join("; ")));
    engine.loadFromModule("Phenix.Canvas","Main");
    if(engine.rootObjects().isEmpty()){
        std::fprintf(stderr,"QML root missing\n");return false;
    }
    return true;
}
int main(int argc,char **argv) {
    // Use Qt's normal synthesized pointer stream for controls that do not
    // consume raw tablet events. Ink accepts its native pressure/tilt stream.
    QCoreApplication::setAttribute(Qt::AA_SynthesizeMouseForUnhandledTabletEvents,true);
    initializeFrontendAddons();
    QGuiApplication app(argc,argv);
#ifndef Q_OS_ANDROID
    app.setWindowIcon(QIcon(QStringLiteral(":/canvas/brand/phenix-canvas.png")));
#ifdef Q_OS_LINUX
    app.setDesktopFileName(QStringLiteral("dev.phenix.Canvas"));
#endif
#endif
    QCoreApplication::setOrganizationName("Phenix");
    QCoreApplication::setApplicationName("Canvas");
    QCoreApplication::setApplicationVersion(QString::fromLatin1(canvas_build::revision()));
    QQuickStyle::setStyle("Material");
    SystemAppearance appearance;
    const auto args=app.arguments();
    // Diagnostic opt-in only: keep the default accelerated backend on real
    // devices. Compare emulator screenshots using the software scenegraph.
    if(args.contains("--software-scenegraph")){
        QQuickWindow::setSceneGraphBackend(QStringLiteral("software"));
        qWarning("Canvas diagnostic: software scenegraph requested");
    }
#if defined(CANVAS_BUILD_VERIFICATION)
    if(const auto status=runCanvasControl(args,appearance))return *status;
    if(const auto status=runCanvasVerification(args,appearance))return *status;
#endif
    const auto artifacts=qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR");
    QQmlApplicationEngine engine;
    if(!loadShell(engine,appearance))return 1;
    auto *canvas=engine.rootObjects().first()->findChild<CanvasItem *>("canvasSurface");
    if(!canvas){std::fprintf(stderr,"Canvas surface missing\n");return 2;}
    if(args.contains("--appearance-watch")){
        QTimer debounce;
        debounce.setSingleShot(true);
        debounce.setInterval(180);
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        if (!window) return 8;
        QObject::connect(&appearance, &SystemAppearance::changed, &debounce, qOverload<>(&QTimer::start));
        QString last;
        QObject::connect(&debounce, &QTimer::timeout, window, [&] {
            const auto variant=window->property("currentThemeVariant").toString();
            const auto surface=window->property("uiSurface").value<QColor>().name();
            const auto mode=window->property("systemDark").toBool()?QStringLiteral("dark"):QStringLiteral("light");
            const auto line=mode+"|"+variant+"|"+surface;
            if(last==line)return;
            last=line;
            std::fprintf(stdout,"Appearance %s\n",qPrintable(line));std::fflush(stdout);
            if(!artifacts.isEmpty()){
                QDir().mkpath(artifacts);
                window->grabWindow().save(artifacts+"/qt-system-appearance-"+mode+".png");
            }
        });
        debounce.start();
        QTimer::singleShot(6500,&app,&QCoreApplication::quit);
        return app.exec();
    }
    canvas->enablePaletteDrawingDefaults();
    auto openDefault=[canvas] {
        if(!canvas->hasOpenNotebook()&&!canvas->openDefault())qWarning("Could not open default notebook");
#ifdef Q_OS_ANDROID
        installAndroidBridges(canvas);
#endif
    };
    if(QFileInfo::exists(canvas->defaultNotebookPath())||appearance.initialReady())openDefault();
    else {
        // Only a new notebook needs the first portal answer before it can
        // persist default paper. Do not delay opening an existing notebook.
        auto start=std::make_shared<bool>(false);
        auto openOnce=[start,openDefault]{if(!std::exchange(*start,true))openDefault();};
        QObject::connect(&appearance,&SystemAppearance::initialAppearanceReady,canvas,openOnce);
        QTimer::singleShot(1550,canvas,openOnce);
    }
    return app.exec();
}
