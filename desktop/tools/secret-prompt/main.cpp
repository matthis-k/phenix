#include "prompter.hpp"

#include <QDBusConnection>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <sys/prctl.h>

int main(int argc, char **argv)
{
    // Passwords pass through this process: no core dumps, no debugger.
    prctl(PR_SET_DUMPABLE, 0);

    QGuiApplication app(argc, argv);
    QGuiApplication::setDesktopFileName(QStringLiteral("dev.phenix.SecretPrompt"));
    QGuiApplication::setQuitOnLastWindowClosed(false);

    SecretPrompter prompter;
    QObject::connect(&prompter, &SecretPrompter::idle, &app, &QCoreApplication::quit);

    QQmlApplicationEngine engine;
    QObject::connect(&engine, &QQmlApplicationEngine::objectCreationFailed, &app,
        [] { QCoreApplication::exit(1); }, Qt::QueuedConnection);
    engine.setInitialProperties({{QStringLiteral("prompter"), QVariant::fromValue(&prompter)}});
    engine.loadFromModule("Phenix.SecretPrompt", "Main");

    // Take the name last: the first question arrives as soon as it is ours.
    auto bus = QDBusConnection::sessionBus();
    if (!bus.registerObject(QStringLiteral("/SecretPrompter"), &prompter, QDBusConnection::ExportScriptableSlots)
        || !bus.registerService(QStringLiteral("org.kde.secretprompter"))) {
        qCritical("Another password prompter is already running");
        return 1;
    }
    return QGuiApplication::exec();
}
