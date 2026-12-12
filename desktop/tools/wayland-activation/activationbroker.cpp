#include "activationbroker.hpp"

#include <KWaylandExtras>
#include <KWindowSystem>
#include <QFutureWatcher>
#include <QTimer>
#include <memory>
#include <utility>

void ActivationBroker::request(QWindow *window, const QString &appId, QJSValue callback)
{
    if (!callback.isCallable())
        return;

    if (!window || !window->isExposed() || !KWindowSystem::isPlatformWayland()) {
        callback.call({QJSValue(QString())});
        return;
    }

    auto *watcher = new QFutureWatcher<QString>(this);
    auto resolved = std::make_shared<bool>(false);
    auto finish = [watcher, callback, resolved](const QString &token) mutable {
        if (std::exchange(*resolved, true))
            return;
        watcher->deleteLater();
        callback.call({QJSValue(token)});
    };

    connect(watcher, &QFutureWatcher<QString>::finished, watcher, [watcher, finish]() mutable {
        const auto future = watcher->future();
        finish(future.resultCount() > 0 ? future.result() : QString());
    });
    QTimer::singleShot(350, watcher, [finish]() mutable { finish(QString()); });

    // KWaylandExtras uses the source window and the seat's last input serial.
    // The compositor alone decides whether to issue and honor the token.
    watcher->setFuture(KWaylandExtras::xdgActivationToken(window, appId));
}
