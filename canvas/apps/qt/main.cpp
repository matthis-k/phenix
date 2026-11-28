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
    if (engine.rootObjects().isEmpty()) return 1;
    auto *canvas = engine.rootObjects().first()->findChild<CanvasItem *>("canvasSurface");
    if (!canvas) return 2;
    if (smoke) {
        if (QQuickStyle::name() != QStringLiteral("Material")) return 4;
        QTemporaryDir dir;
        return dir.isValid() && canvas->smoke(dir.filePath("smoke.canvas")) ? 0 : 3;
    }
    if (!canvas->openDefault()) qWarning("Could not open default notebook");
    return app.exec();
}
