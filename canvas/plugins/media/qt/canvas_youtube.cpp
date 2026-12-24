#include "media_frame_runtime.h"
#include "youtube_android.h"

#include <QRegularExpression>

namespace {
bool visiblePlayer(const QQuickWindow *window, const QRectF &rect) {
    return window && window->isVisible() && std::isfinite(rect.x()) && std::isfinite(rect.y()) &&
        std::isfinite(rect.width()) && std::isfinite(rect.height()) &&
        rect.width() >= 200 && rect.height() >= 200 &&
        QRectF(0, 0, window->width(), window->height()).contains(rect);
}
}

bool MediaFrameRuntime::youTubeInlineSupported() const {
#ifdef Q_OS_ANDROID
    return true;
#else
    return youTubeDesktopSupported();
#endif
}

bool MediaFrameRuntime::youTubeDesktopSupported() const {
#ifdef CANVAS_DESKTOP_YOUTUBE
    return true;
#else
    return false;
#endif
}

QString MediaFrameRuntime::youTubeInlineVideoId(const QString &id)const {
    if (!youTubeDesktopSupported() || m_youTubeInlineFrame != id || pdfContextKey() != m_youTubeInlineContext)
        return {};
    return multimediaFrame(id).value("video_id").toString();
}

bool MediaFrameRuntime::startYouTubeInline(const QString &id,const QRectF &rect) {
    if (!youTubeInlineSupported() || busy() ||
        QGuiApplication::applicationState() != Qt::ApplicationActive || !visiblePlayer((m_surface ? m_surface->window() : nullptr), rect))
        return false;
    const auto frame = multimediaFrame(id);
    const auto video = frame.value("video_id").toString();
    static const QRegularExpression allowed(QStringLiteral("\\A[A-Za-z0-9_-]{11}\\z"));
    if (frame.value("kind").toString() != QStringLiteral("youtube") || !allowed.match(video).hasMatch()) return false;
    if (!m_youTubeInlineFrame.isEmpty()) stopYouTubeInline(m_youTubeInlineFrame);
    const bool desktop = youTubeDesktopSupported();
    if (!desktop && !canvas_youtube_android::show(video, rect, (m_surface ? m_surface->window() : nullptr)->devicePixelRatio())) return false;
    m_youTubeInlineFrame = id;
    m_youTubeInlineContext = pdfContextKey();
    m_youTubeInlineRect = rect;
    m_youTubeInlineAge.start();
    m_youTubeInlineStatus = 1;
    if (desktop) return true; // Qt Quick owns the desktop WebEngineView.
    if (!m_youTubeInlinePoll.interval()) {
        m_youTubeInlinePoll.setInterval(260);
        connect(&m_youTubeInlinePoll, &QTimer::timeout, this, [this] {
            const auto id = m_youTubeInlineFrame;
            if (id.isEmpty()) return;
            if (pdfContextKey() != m_youTubeInlineContext || multimediaFrame(id).isEmpty()) {
                stopYouTubeInline(id);
                return;
            }
            auto state = canvas_youtube_android::status();
            if (state == 1 && m_youTubeInlineAge.elapsed() > 25'000) state = 3;
            if (state == 0 && m_youTubeInlineStatus == 1 && m_youTubeInlineAge.elapsed() < 1300) return;
            if (state == m_youTubeInlineStatus) return;
            m_youTubeInlineStatus = state;
            if (state == 0 || state == 3) {
                m_youTubeInlinePoll.stop();
                m_youTubeInlineFrame.clear();
                // The Qt card (outside the player bounds) provides the external fallback.
                canvas_youtube_android::close();
                emit youTubeInlineStatus(id,
                    state == 0 ? QStringLiteral("closed") : QStringLiteral("error"),
                    state == 0 ? QString{} : tr("Could not load the YouTube player."));
            } else {
                emit youTubeInlineStatus(id, state == 2 ? QStringLiteral("ready") : QStringLiteral("loading"), {});
            }
        });
    }
    m_youTubeInlinePoll.start();
    emit youTubeInlineStatus(id, QStringLiteral("loading"), {});
    return true;
}

bool MediaFrameRuntime::updateYouTubeInlineGeometry(const QString &id,const QRectF &rect) {
    if (m_youTubeInlineFrame != id || id.isEmpty()) return false;
    if (!visiblePlayer((m_surface ? m_surface->window() : nullptr), rect) || pdfContextKey() != m_youTubeInlineContext) {
        stopYouTubeInline(id);
        return false;
    }
    if (m_youTubeInlineRect == rect) return true;
    if (!youTubeDesktopSupported() && !canvas_youtube_android::reposition(rect, (m_surface ? m_surface->window() : nullptr)->devicePixelRatio())) {
        stopYouTubeInline(id);
        return false;
    }
    m_youTubeInlineRect = rect;
    return true;
}

void MediaFrameRuntime::stopYouTubeInline(const QString &id) {
    if (id.isEmpty() || m_youTubeInlineFrame != id) return;
    m_youTubeInlineFrame.clear();
    m_youTubeInlineStatus = 0;
    m_youTubeInlinePoll.stop();
    canvas_youtube_android::close();
    emit youTubeInlineStatus(id, QStringLiteral("closed"), {});
}
