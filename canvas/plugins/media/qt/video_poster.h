#pragma once

#include <QImage>
#include <QMediaPlayer>
#include <QTimer>
#include <QVideoSink>
#include <QVideoFrame>
#include <functional>
#include <utility>

// Use the same native decoder as playback, but with a private offscreen
// sink and no audio output. Decode just enough to obtain a still frame.
class CanvasVideoPoster final : public QObject {
public:
    using Result = std::function<void(QImage)>;

    CanvasVideoPoster(const QUrl &localSource, QObject *parent, Result done)
        : QObject(parent), m_done(std::move(done))
    {
        m_player.setVideoSink(&m_sink);
        QObject::connect(&m_sink, &QVideoSink::videoFrameChanged, this, [this](const QVideoFrame &frame) {
            if (!m_done || !frame.isValid()) return;
            const auto size = frame.size();
            if (size.isEmpty() || qint64(size.width()) * size.height() > 9000000) {
                finish({});
                return;
            }
            auto image = frame.toImage();
            if (image.isNull()) return;
            if (image.width() > 512 || image.height() > 512)
                image = image.scaled(512, 512, Qt::KeepAspectRatio, Qt::SmoothTransformation);
            finish(std::move(image));
        });
        QObject::connect(&m_player, &QMediaPlayer::errorOccurred, this, [this]{ finish({}); });
        QObject::connect(&m_player, &QMediaPlayer::mediaStatusChanged, this, [this](QMediaPlayer::MediaStatus status){
            if (status == QMediaPlayer::InvalidMedia || status == QMediaPlayer::EndOfMedia) finish({});
        });
        QTimer::singleShot(4500, this, [this]{ finish({}); });
        QTimer::singleShot(0, this, [this,localSource]{
            if (!localSource.isLocalFile()) { finish({}); return; }
            m_player.setSource(localSource);
            if (m_done) m_player.play();
        });
    }

    ~CanvasVideoPoster() override {
        QObject::disconnect(&m_sink, nullptr, this, nullptr);
        QObject::disconnect(&m_player, nullptr, this, nullptr);
        m_player.stop();
    }

private:
    void finish(QImage image) {
        auto done = std::exchange(m_done, {});
        if (!done) return;
        // Don't stop the decoder from inside its frame delivery callback.
        QTimer::singleShot(0, this, [this, done=std::move(done), image=std::move(image)]() mutable {
            m_player.stop();
            m_player.setSource({});
            done(std::move(image));
            deleteLater();
        });
    }

    QVideoSink m_sink;
    QMediaPlayer m_player;
    Result m_done;
};
