#include "system_appearance.h"

#ifdef CANVAS_XDG_APPEARANCE
#include <QtDBus/QDBusConnection>
#include <QtDBus/QDBusMessage>
#include <QtDBus/QDBusPendingCallWatcher>
#include <QtDBus/QDBusPendingReply>
#include <QtDBus/QDBusServiceWatcher>

namespace {
const auto service = QStringLiteral("org.freedesktop.portal.Desktop");
const auto path = QStringLiteral("/org/freedesktop/portal/desktop");
const auto settings = QStringLiteral("org.freedesktop.portal.Settings");
const auto appearance = QStringLiteral("org.freedesktop.appearance");
const auto colorScheme = QStringLiteral("color-scheme");
}
#endif

SystemAppearance::SystemAppearance(QObject *parent) : QObject(parent)
{
    // On Windows and Android the Qt platform plugin reads the native
    // app-color preference and notifies styleHints when it changes.
    connect(qGuiApp->styleHints(), &QStyleHints::colorSchemeChanged, this, &SystemAppearance::changed);
#ifdef CANVAS_XDG_APPEARANCE
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return;
    initialReady_=false;
    bus.connect(service, path, settings, QStringLiteral("SettingChanged"),
                this, SLOT(portalChanged(QString,QString,QDBusVariant)));
    auto *watcher = new QDBusServiceWatcher(service, bus, QDBusServiceWatcher::WatchForOwnerChange, this);
    connect(watcher, &QDBusServiceWatcher::serviceOwnerChanged, this,
            [this](const QString &, const QString &, const QString &owner) {
        ++generation_;
        acceptPortal({});
        if (!owner.isEmpty())readPortal();
        else finishInitialAppearance();
    });
    readPortal();
#endif
}

void SystemAppearance::finishInitialAppearance(){
    if(initialReady_)return;
    initialReady_=true;
    emit initialAppearanceReady();
}

Qt::ColorScheme SystemAppearance::scheme() const
{
    if (testScheme_ != Qt::ColorScheme::Unknown)
        return testScheme_;
#ifdef CANVAS_XDG_APPEARANCE
    if (portalScheme_ != Qt::ColorScheme::Unknown)
        return portalScheme_;
#endif
    return qGuiApp->styleHints()->colorScheme();
}

void SystemAppearance::setTestScheme(Qt::ColorScheme scheme)
{
    if (testScheme_ == scheme)
        return;
    testScheme_ = scheme;
    emit changed();
}

#ifdef CANVAS_XDG_APPEARANCE
void SystemAppearance::readPortal()
{
    const auto revision = ++generation_;
    auto message = QDBusMessage::createMethodCall(service, path, settings, QStringLiteral("Read"));
    message << appearance << colorScheme;
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(message, 1500), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, revision](QDBusPendingCallWatcher *call) {
        const QDBusPendingReply<QDBusVariant> reply = *call;
        if(revision==generation_){
            if(!reply.isError())acceptPortal(reply.value().variant());
            finishInitialAppearance();
        }
        call->deleteLater();
    });
}

void SystemAppearance::portalChanged(const QString &group, const QString &key, const QDBusVariant &value)
{
    if (group != appearance || key != colorScheme)
        return;
    ++generation_; // A late Read result is older than this notification.
    acceptPortal(value.variant());
    finishInitialAppearance();
}

void SystemAppearance::acceptPortal(const QVariant &value)
{
    // Settings.Read historically double-wraps its uint in a variant.
    const auto data = value.userType() == qMetaTypeId<QDBusVariant>()
        ? value.value<QDBusVariant>().variant() : value;
    const auto n = data.metaType().id() == QMetaType::UInt ? data.toUInt() : 0u;
    const auto next = n == 1 ? Qt::ColorScheme::Dark
                    : n == 2 ? Qt::ColorScheme::Light : Qt::ColorScheme::Unknown;
    if (portalScheme_ == next)
        return;
    portalScheme_ = next;
    emit changed();
}
#endif
