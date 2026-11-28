#include "canvas_item.h"
#include <QQuickStyle>
#include <QQmlError>
#include <QLibraryInfo>
#include <cstdio>

// Nix/Qt logging filters may suppress qWarning. Preserve the actual QML
// component error regardless of logging configuration.
static void diagnostics(QtMsgType type,const QMessageLogContext &,const QString &message) {
    std::fprintf(stderr,"Qt[%d]: %s\n",int(type),qPrintable(message));
    std::fflush(stderr);
}
static bool loadShell(QQmlApplicationEngine &engine) {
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
    QGuiApplication app(argc,argv);
    QCoreApplication::setOrganizationName("Phenix");
    QCoreApplication::setApplicationName("Canvas");
    QQuickStyle::setStyle("Material");
    const auto args=app.arguments();
    const bool smoke=args.contains("--smoke-test");
    const bool bench=args.contains("--benchmark");
    const bool shellTest=args.contains("--shell-test");
    const bool gallery=args.contains("--plugin-gallery");
    const int scenarioIndex=args.indexOf("--input-scenario");
    const bool scenario=scenarioIndex>=0 && scenarioIndex+1<args.size();
    const auto artifacts=qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR");
    if(smoke||scenario||shellTest||bench||gallery) {
        qInstallMessageHandler(diagnostics);
        QTemporaryDir dir;
        if(!dir.isValid()){std::fprintf(stderr,"Temporary directory: %s\n",qPrintable(dir.errorString()));return 3;}
        if(QQuickStyle::name()!=QStringLiteral("Material")){
            std::fprintf(stderr,"Unexpected style: %s\n",qPrintable(QQuickStyle::name()));return 4;
        }
        // Test the actual canvas item independently of QML shell loading.
        // The shell is still a separate required test below.
        if(smoke||scenario||bench||gallery){
            QQuickWindow window;
            window.resize(640,480);
            auto *canvas=new CanvasItem(window.contentItem());
            canvas->setSize(QSizeF(640,480));
            // No event loop or window exposure is needed for direct event
            // scenarios. This avoids nondeterministic offscreen focus events.
            if(gallery)return canvas->pluginGallery(dir.filePath("gallery.canvas"),artifacts.isEmpty()?QDir::currentPath()+"/plugin-gallery":artifacts)?0:8;
            if(bench)return canvas->benchmark(dir.filePath("bench.canvas"),artifacts.isEmpty()?QDir::currentPath()+"/qt-bench":artifacts)?0:7;
            if(scenario)return canvas->inputScenario(args.at(scenarioIndex+1),dir.filePath("input.canvas"),artifacts)?0:6;
            std::fprintf(stderr,"Canvas smoke: document lifecycle\n");
            if(!canvas->smoke(dir.filePath("smoke.canvas")))return 3;
            std::fprintf(stderr,"Canvas smoke: rendering\n");
            return canvas->renderChecks(artifacts)?0:5;
        }
        QQmlApplicationEngine engine;
        if(!loadShell(engine))return 1;
        auto *canvas=engine.rootObjects().first()->findChild<CanvasItem *>("canvasSurface");
        if(!canvas){std::fprintf(stderr,"Canvas surface missing\n");return 2;}
        if(!canvas->smoke(dir.filePath("shell.canvas")))return 3;
        QCoreApplication::processEvents();
        if(!artifacts.isEmpty()){
            QDir().mkpath(artifacts);
            if(auto *window=qobject_cast<QQuickWindow *>(engine.rootObjects().first())){
                auto screenshot=window->grabWindow();
                if(!screenshot.isNull()) screenshot.save(artifacts+"/qt-material-shell.png");
                else std::fprintf(stderr,"Offscreen window capture unavailable\n");
            }
        }
        return 0;
    }
    QQmlApplicationEngine engine;
    if(!loadShell(engine))return 1;
    auto *canvas=engine.rootObjects().first()->findChild<CanvasItem *>("canvasSurface");
    if(!canvas){std::fprintf(stderr,"Canvas surface missing\n");return 2;}
    if(!canvas->openDefault()) qWarning("Could not open default notebook");
    return app.exec();
}
