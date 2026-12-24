#include "prompter.hpp"

#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDBusReply>
#include <QDBusServiceWatcher>
#include <QDBusUnixFileDescriptor>
#include <QDir>
#include <QStandardPaths>
#include <chrono>
#include <sys/socket.h>
#include <unistd.h>
#include <utility>

using namespace std::chrono_literals;

namespace {
constexpr auto requestInterface = "org.kde.secretprompter.request";
constexpr auto secretService = "org.freedesktop.secrets";
// The service answers an accepted password with one of these.
constexpr int keepOpen = 1;

// The service reads the password from a socket until the end of the stream, so
// it never appears in a D-Bus message.
QDBusUnixFileDescriptor passwordStream(const QString &password)
{
    int ends[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, ends) != 0)
        return {};
    QByteArray bytes = password.toUtf8();
    // The buffer holds far more than a password, so this never blocks.
    const auto sent = send(ends[0], bytes.constData(), bytes.size(), MSG_NOSIGNAL | MSG_DONTWAIT);
    const bool complete = sent == bytes.size();
    bytes.fill('\0');
    close(ends[0]);
    // The descriptor keeps its own duplicate.
    QDBusUnixFileDescriptor stream;
    if (complete)
        stream.setFileDescriptor(ends[1]);
    close(ends[1]);
    return stream;
}

QVariant secretProperty(const QString &path, const char *interface, const char *name)
{
    auto call = QDBusMessage::createMethodCall(QString::fromLatin1(secretService), path,
        QStringLiteral("org.freedesktop.DBus.Properties"), QStringLiteral("Get"));
    call << QString::fromLatin1(interface) << QString::fromLatin1(name);
    const QDBusReply<QDBusVariant> reply = QDBusConnection::sessionBus().call(call, QDBus::Block, 2000);
    return reply.isValid() ? reply.value().variant() : QVariant();
}

// Whether a keyring from GNOME Keyring or KWallet may be waiting to be taken
// over. It looks empty until its existing password is entered.
bool hasLegacyKeyring()
{
    const QDir data(QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation));
    return data.exists(QStringLiteral("kwalletd"))
        || !QDir(data.filePath(QStringLiteral("keyrings"))).entryList({QStringLiteral("*.keyring")}, QDir::Files).isEmpty();
}

// oo7 asks to unlock the empty keyring it makes at the first start, and takes
// any password for it. Without a second field, a typo would become the password.
bool isUnused(const QString &label)
{
    if (hasLegacyKeyring())
        return false;
    const auto paths = qdbus_cast<QList<QDBusObjectPath>>(secretProperty(
        QStringLiteral("/org/freedesktop/secrets"), "org.freedesktop.Secret.Service", "Collections"));
    constexpr auto collection = "org.freedesktop.Secret.Collection";
    for (const auto &path : paths) {
        if (secretProperty(path.path(), collection, "Label").toString() != label)
            continue;
        const auto items = secretProperty(path.path(), collection, "Items");
        return items.isValid() && qdbus_cast<QList<QDBusObjectPath>>(items).isEmpty();
    }
    return false;
}
}

SecretRequest::SecretRequest(bool creating, const QString &peer, const QString &path, const QString &collection, QObject *parent)
    : QObject(parent)
    , m_creating(creating)
    , m_peer(peer)
    , m_path(path)
    , m_collection(collection)
{
    auto bus = QDBusConnection::sessionBus();
    bus.connect(m_peer, m_path, requestInterface, QStringLiteral("Retry"), this, SLOT(onRetry(QString)));
    bus.connect(m_peer, m_path, requestInterface, QStringLiteral("Dismiss"), this, SLOT(onDismiss()));
}

void SecretRequest::accept(const QString &password)
{
    if (m_busy || m_ended)
        return;
    const auto stream = passwordStream(password);
    if (!stream.isValid()) {
        setState(false, tr("Could not hand over the password. Try again."));
        return;
    }
    setState(true, {});

    auto call = QDBusMessage::createMethodCall(m_peer, m_path, requestInterface, QStringLiteral("Accepted"));
    call << QVariant::fromValue(stream);
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(call), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, watcher] {
        watcher->deleteLater();
        const QDBusPendingReply<int> reply = *watcher;
        if (reply.isError()) {
            qWarning("The keyring service failed: %s", qPrintable(reply.error().message()));
            end();
        } else if (reply.value() == keepOpen) {
            // Retry normally arrived first and carries the reason.
            setState(false, m_error.isEmpty() ? tr("That password did not work.") : m_error);
        } else {
            end();
        }
    });
}

void SecretRequest::reject()
{
    if (m_busy || m_ended)
        return;
    setState(true, {});
    // Dismissing at the same time could overtake this and leave the caller waiting.
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(
        QDBusMessage::createMethodCall(m_peer, m_path, requestInterface, QStringLiteral("Rejected"))), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, &SecretRequest::end);
}

void SecretRequest::abandon()
{
    if (!std::exchange(m_ended, true))
        Q_EMIT finished();
}

void SecretRequest::onRetry(const QString &reason)
{
    setState(m_busy, reason);
}

void SecretRequest::onDismiss()
{
    end();
}

void SecretRequest::setState(bool busy, const QString &error)
{
    m_busy = busy;
    m_error = error;
    Q_EMIT changed();
}

void SecretRequest::end()
{
    if (m_ended)
        return;
    // Lets the service drop its side of the question.
    QDBusConnection::sessionBus().asyncCall(
        QDBusMessage::createMethodCall(m_peer, m_path, requestInterface, QStringLiteral("Dismissed")));
    abandon();
}

SecretPrompter::SecretPrompter(QObject *parent)
    : QObject(parent)
{
    m_idle.setSingleShot(true);
    m_idle.setInterval(30s);
    connect(&m_idle, &QTimer::timeout, this, &SecretPrompter::idle);
    m_idle.start();

    auto *watcher = new QDBusServiceWatcher(QString::fromLatin1(secretService), QDBusConnection::sessionBus(),
        QDBusServiceWatcher::WatchForOwnerChange, this);
    connect(watcher, &QDBusServiceWatcher::serviceOwnerChanged, this,
        [this](const QString &, const QString &oldOwner, const QString &) {
            const auto open = m_queue;
            for (auto *request : open) {
                if (request->peer() == oldOwner)
                    request->abandon();
            }
        });
}

void SecretPrompter::UnlockCollectionPrompt(const QDBusObjectPath &request, const QString &, const QString &, const QString &collection)
{
    ask(false, request, collection);
}

void SecretPrompter::CreateCollectionPrompt(const QDBusObjectPath &request, const QString &, const QString &, const QString &collection)
{
    ask(true, request, collection);
}

void SecretPrompter::ask(bool creating, const QDBusObjectPath &path, const QString &collection)
{
    // Only the keyring service may ask. Anything else could use this familiar
    // dialog to collect the password.
    const auto peer = message().service();
    if (connection().interface()->serviceOwner(QString::fromLatin1(secretService)).value() != peer) {
        sendErrorReply(QDBusError::AccessDenied, QStringLiteral("Only the secret service may ask for a password"));
        return;
    }

    m_idle.stop();
    auto *request = new SecretRequest(creating || isUnused(collection), peer, path.path(), collection, this);
    connect(request, &SecretRequest::finished, this, [this, request] { remove(request); });
    m_queue.enqueue(request);
    if (m_queue.size() == 1)
        Q_EMIT currentChanged();
}

void SecretPrompter::remove(SecretRequest *request)
{
    const bool wasCurrent = current() == request;
    m_queue.removeOne(request);
    if (wasCurrent)
        Q_EMIT currentChanged();
    request->deleteLater();
    if (m_queue.isEmpty())
        m_idle.start();
}
