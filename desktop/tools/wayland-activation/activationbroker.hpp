#pragma once

#include <QJSValue>
#include <QObject>
#include <QWindow>
#include <QtQmlIntegration/qqmlintegration.h>

class ActivationBroker final : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

public:
    using QObject::QObject;

    Q_INVOKABLE void request(QWindow *window, const QString &appId, QJSValue callback);
};
