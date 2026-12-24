#pragma once

#include <QDBusConnection>
#include <QDBusContext>
#include <QDBusObjectPath>
#include <QObject>
#include <QQueue>
#include <QTimer>
#include <QtQmlIntegration/qqmlintegration.h>

// One password question from the keyring service. It ends exactly once, with
// `finished`, whoever ends it: the user, the service, or the service exiting.
class SecretRequest final : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Requests come from the keyring service")
    Q_PROPERTY(bool creating READ creating CONSTANT)
    Q_PROPERTY(QString collection READ collection CONSTANT)
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    Q_PROPERTY(QString error READ error NOTIFY changed)

public:
    SecretRequest(bool creating, const QString &peer, const QString &path, const QString &collection, QObject *parent);

    bool creating() const { return m_creating; }
    QString collection() const { return m_collection; }
    bool busy() const { return m_busy; }
    QString error() const { return m_error; }
    QString peer() const { return m_peer; }

    // While creating, an empty password makes a keyring without encryption.
    Q_INVOKABLE void accept(const QString &password);
    Q_INVOKABLE void reject();
    // Stop asking without answering.
    void abandon();

Q_SIGNALS:
    void changed();
    void finished();

private Q_SLOTS:
    void onRetry(const QString &reason);
    void onDismiss();

private:
    void setState(bool busy, const QString &error);
    void end();

    const bool m_creating;
    const QString m_peer;
    const QString m_path;
    const QString m_collection;
    QString m_error;
    bool m_busy = false;
    bool m_ended = false;
};

// Serves org.kde.secretprompter, the interface oo7 uses for native dialogs.
// Asks one question at a time and emits `idle` when none has been open for a while.
class SecretPrompter final : public QObject, protected QDBusContext {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.kde.secretprompter")
    QML_ELEMENT
    QML_UNCREATABLE("Created by main")
    Q_PROPERTY(SecretRequest *current READ current NOTIFY currentChanged)

public:
    explicit SecretPrompter(QObject *parent = nullptr);

    SecretRequest *current() const { return m_queue.isEmpty() ? nullptr : m_queue.head(); }

public Q_SLOTS:
    Q_SCRIPTABLE void UnlockCollectionPrompt(const QDBusObjectPath &request, const QString &windowId,
        const QString &activationToken, const QString &collection);
    Q_SCRIPTABLE void CreateCollectionPrompt(const QDBusObjectPath &request, const QString &windowId,
        const QString &activationToken, const QString &collection);

Q_SIGNALS:
    void currentChanged();
    void idle();

private:
    void ask(bool creating, const QDBusObjectPath &request, const QString &collection);
    void remove(SecretRequest *request);

    QQueue<SecretRequest *> m_queue;
    QTimer m_idle;
};
