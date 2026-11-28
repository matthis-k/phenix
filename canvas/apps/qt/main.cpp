#include "canvas_item.h"
#include <QQuickStyle>

int main(int argc, char **argv) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setOrganizationName("Phenix");
    QCoreApplication::setApplicationName("Canvas");
    QQuickStyle::setStyle("Material");
    QQmlApplicationEngine engine;
    const bool smoke = app.arguments().contains("--smoke-test");
    const int scenarioIndex=app.arguments().indexOf("--input-scenario");
    const bool scenario=scenarioIndex>=0 && scenarioIndex+1<app.arguments().size();
    std::fprintf(stderr,"Canvas startup: loading QML\n");
    engine.loadFromModule("Phenix.Canvas", "Main");
    if (engine.rootObjects().isEmpty()) { qWarning("QML root missing"); return 1; }
    auto *canvas = engine.rootObjects().first()->findChild<CanvasItem *>("canvasSurface");
    if (!canvas) { qWarning("Canvas surface missing"); return 2; }
    if(scenario){
        QTemporaryDir dir;
        QCoreApplication::processEvents();
        const bool ok=dir.isValid() && canvas->inputScenario(app.arguments().at(scenarioIndex+1),dir.filePath("input.canvas"),qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR"));
        return ok?0:6;
    }
    if (smoke) {
        std::fprintf(stderr,"Canvas smoke: shell loaded\n");
        if (QQuickStyle::name() != QStringLiteral("Material")) { qWarning() << "Unexpected style:" << QQuickStyle::name(); return 4; }
        QTemporaryDir dir;
        if (!dir.isValid()) { qWarning() << "Temporary notebook directory failed:" << dir.errorString(); return 3; }
        std::fprintf(stderr,"Canvas smoke: document lifecycle\n");
        if (!canvas->smoke(dir.filePath("smoke.canvas"))) return 3;
        std::fprintf(stderr,"Canvas smoke: render checks\n");
        const auto artifacts = qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR");
        if (!canvas->renderChecks(artifacts)) { std::fprintf(stderr,"Canvas smoke: render checks failed\n"); return 5; }
        std::fprintf(stderr,"Canvas smoke: render checks passed\n");
        if (!artifacts.isEmpty()) {
            // Optional actual QML shell capture; pixel assertions use deterministic
            // offscreen raster rendering and do not depend on a window manager.
            QCoreApplication::processEvents();
            if (auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first())) {
                const auto screenshot = window->grabWindow();
                if (!screenshot.isNull()) screenshot.save(artifacts+"/qt-material-shell.png");
            }
        }
        return 0;
    }
    if (!canvas->openDefault()) qWarning("Could not open default notebook");
    return app.exec();
}
