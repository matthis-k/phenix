#include "canvas_item.h"
#include <QQuickStyle>

int main(int argc, char **argv) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setOrganizationName("Phenix");
    QCoreApplication::setApplicationName("Canvas");
    QQuickStyle::setStyle("Material");
    QQmlApplicationEngine engine;
    const bool smoke = app.arguments().contains("--smoke-test");
    engine.loadFromModule("Phenix.Canvas", "Main");
    if (engine.rootObjects().isEmpty()) { qWarning("QML root missing"); return 1; }
    auto *canvas = engine.rootObjects().first()->findChild<CanvasItem *>("canvasSurface");
    if (!canvas) { qWarning("Canvas surface missing"); return 2; }
    if (smoke) {
        if (QQuickStyle::name() != QStringLiteral("Material")) { qWarning() << "Unexpected style:" << QQuickStyle::name(); return 4; }
        QTemporaryDir dir;
        if (!dir.isValid()) { qWarning() << "Temporary notebook directory failed:" << dir.errorString(); return 3; }
        if (!canvas->smoke(dir.filePath("smoke.canvas"))) return 3;
        const auto artifacts = qEnvironmentVariable("CANVAS_RENDER_ARTIFACT_DIR");
        if (!canvas->renderChecks(artifacts)) return 5;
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
