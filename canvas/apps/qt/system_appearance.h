#pragma once

#include <QGuiApplication>
#include <QObject>
#include <QStyleHints>
#ifdef CANVAS_XDG_APPEARANCE
#include <QtDBus/QDBusVariant>
#endif

class SystemAppearance final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool dark READ dark NOTIFY changed)
public:
    explicit SystemAppearance(QObject *parent = nullptr);
    bool dark() const { return scheme() != Qt::ColorScheme::Light; }
    bool initialReady() const { return initialReady_; }
    void setTestScheme(Qt::ColorScheme scheme);
signals:
    void changed();
    void initialAppearanceReady();
private:
    bool initialReady_ = true;
    void finishInitialAppearance();
    Qt::ColorScheme scheme() const;
    Qt::ColorScheme testScheme_ = Qt::ColorScheme::Unknown;
#ifdef CANVAS_XDG_APPEARANCE
private slots:
    void portalChanged(const QString &group, const QString &key, const QDBusVariant &value);
private:
    void readPortal();
    void acceptPortal(const QVariant &value);
    Qt::ColorScheme portalScheme_ = Qt::ColorScheme::Unknown;
    quint64 generation_ = 0;
#endif
};
