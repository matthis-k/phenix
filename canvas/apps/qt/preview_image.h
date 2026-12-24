#pragma once

#include <QImage>
#include <QPainter>
#include <QQuickPaintedItem>
#include <QtQml/qqmlregistration.h>

// Display the raster worker's immutable pixel buffer directly. QImage is
// implicitly shared across the worker, cache, QML, and this item; no file
// encoding, decoding, or application-wide image-provider registry is needed.
class CanvasPreviewImage : public QQuickPaintedItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QImage frame READ frame WRITE setFrame RESET clearFrame NOTIFY frameChanged)
    Q_PROPERTY(bool hasFrame READ hasFrame NOTIFY frameChanged)
public:
    using QQuickPaintedItem::QQuickPaintedItem;
    QImage frame() const { return m_frame; }
    bool hasFrame() const { return !m_frame.isNull(); }
    void setFrame(const QImage &frame) {
        if (m_frame.cacheKey() == frame.cacheKey()) return;
        m_frame = frame;
        update();
        emit frameChanged();
    }
    void clearFrame() { setFrame(QImage{}); }
    void paint(QPainter *painter) override {
        if (!hasFrame() || width() <= 0 || height() <= 0) return;
        QSizeF fit = m_frame.deviceIndependentSize();
        fit.scale(QSizeF(width(), height()), Qt::KeepAspectRatio);
        const QRectF target((width()-fit.width())/2., (height()-fit.height())/2., fit.width(), fit.height());
        painter->setRenderHint(QPainter::SmoothPixmapTransform);
        painter->drawImage(target, m_frame);
    }
signals:
    void frameChanged();
private:
    QImage m_frame;
};
