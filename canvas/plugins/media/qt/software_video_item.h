#pragma once

#include <QImage>
#include <QMutex>
#include <QPainter>
#include <QQuickPaintedItem>
#include <QTimer>
#include <QTransform>
#include <QVideoFrame>
#include <QVideoSink>
#include <QtQml/qqmlregistration.h>
#include <utility>

// VideoOutput uses scene-graph texture paths that some Qt Quick software
// backends cannot draw. Decode through the same MediaPlayer, but paint
// its latest frame explicitly when the host has no GPU scene graph.
class CanvasSoftwareVideo : public QQuickPaintedItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QVideoSink* videoSink READ videoSink CONSTANT)
    Q_PROPERTY(bool frameTooLarge READ frameTooLarge NOTIFY frameTooLargeChanged)

public:
    explicit CanvasSoftwareVideo(QQuickItem *parent = nullptr)
        : QQuickPaintedItem(parent)
    {
        m_present.setSingleShot(true);
        m_present.setInterval(33);
        connect(&m_sink, &QVideoSink::videoFrameChanged, this, [this](const QVideoFrame &frame) {
            if (!frame.isValid())
                return; // Hold the final frame until its playback view is closed.
            m_pending = frame;
            if (!m_present.isActive())
                m_present.start();
        });
        connect(&m_present, &QTimer::timeout, this, &CanvasSoftwareVideo::presentLatest);
    }

    QVideoSink *videoSink() { return &m_sink; }
    bool frameTooLarge() const { return m_frameTooLarge; }

    void paint(QPainter *painter) override
    {
        QImage image;
        {
            const QMutexLocker lock(&m_imageMutex);
            image = m_image;
        }
        if (image.isNull() || width() <= 0 || height() <= 0)
            return;

        const QSizeF itemSize(width(), height());
        const QSizeF imageSize = QSizeF(image.size()).scaled(itemSize, Qt::KeepAspectRatio);
        const QRectF centered(
            (itemSize.width() - imageSize.width()) / 2,
            (itemSize.height() - imageSize.height()) / 2,
            imageSize.width(), imageSize.height());
        painter->setRenderHint(QPainter::SmoothPixmapTransform);
        painter->drawImage(centered, image);
    }

signals:
    void frameTooLargeChanged();

private:
    void presentLatest()
    {
        auto frame = std::exchange(m_pending, {});
        if (!frame.isValid())
            return;

        // An imported clip can advertise very large frames despite a small
        // encoded size. Bound RGB conversion separately from paint resolution.
        constexpr qint64 maxConversionPixels = 16'777'216;
        const QSize size = frame.size();
        const bool tooLarge = qint64(size.width()) * size.height() > maxConversionPixels;
        if (m_frameTooLarge != tooLarge) {
            m_frameTooLarge = tooLarge;
            emit frameTooLargeChanged();
        }
        if (size.isEmpty() || tooLarge)
            return;
        QImage image = frame.toImage();
        if (image.isNull())
            return;

        const QRect crop = frame.surfaceFormat().viewport().intersected(image.rect());
        if (!crop.isEmpty() && crop != image.rect())
            image = image.copy(crop);

        constexpr int maxPreviewEdge = 1920;
        if (image.width() > maxPreviewEdge || image.height() > maxPreviewEdge)
            image = image.scaled(maxPreviewEdge, maxPreviewEdge, Qt::KeepAspectRatio, Qt::SmoothTransformation);

        if (frame.rotation() != QtVideo::Rotation::None)
            image = image.transformed(QTransform().rotate(int(frame.rotation())));
        if (frame.mirrored())
            image = image.mirrored(true, false);

        {
            const QMutexLocker lock(&m_imageMutex);
            m_image = std::move(image);
        }
        update();
    }

    QVideoSink m_sink;
    QTimer m_present;
    QVideoFrame m_pending;
    QMutex m_imageMutex;
    QImage m_image;
    bool m_frameTooLarge = false;
};
