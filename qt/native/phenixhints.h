#pragma once

#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

// Metadata only: palette, state, and geometry rules live entirely in QML.
class PhenixHints : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("PhenixHints is an attached type")
    QML_ATTACHED(PhenixHints)
    Q_PROPERTY(QString accent MEMBER m_accent NOTIFY accentChanged FINAL)
    Q_PROPERTY(qreal radius MEMBER m_radius NOTIFY radiusChanged FINAL)
    Q_PROPERTY(Grouping grouping MEMBER m_grouping NOTIFY groupingChanged FINAL)

public:
    enum Grouping { None, Auto, Joined, Separate };
    Q_ENUM(Grouping)

    using QObject::QObject;

    static PhenixHints *qmlAttachedProperties(QObject *item)
    {
        return new PhenixHints(item);
    }

signals:
    void accentChanged();
    void radiusChanged();
    void groupingChanged();

private:
    QString m_accent;
    qreal m_radius = -1;
    Grouping m_grouping = None;
};
