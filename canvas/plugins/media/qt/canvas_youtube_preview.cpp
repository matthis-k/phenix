#include "media_frame_runtime.h"

#include <QBuffer>
#include <QDateTime>
#include <QImageReader>
#include <QNetworkAccessManager>
#include <QNetworkProxy>
#include <QNetworkReply>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSslConfiguration>
#include <QSslSocket>
#include <QStandardPaths>
#include <QTimer>
#include <QUrlQuery>
#include <algorithm>
#include <deque>
#include <functional>
#include <memory>
#include <utility>
#include <vector>

namespace {
constexpr int PreviewTimeoutMs = 9000;
constexpr int MaxVideoJobs = 2;
constexpr int MaxQueuedVideos = 24;
constexpr int CacheRecords = 32;
constexpr int MaxTitleResponse = 16 * 1024;
constexpr int MaxThumbnailResponse = 512 * 1024;
constexpr qint64 FreshSeconds = 86400;
constexpr qint64 PartialSeconds = 3600;
constexpr qint64 StaleSeconds = 30 * FreshSeconds;
constexpr auto OEmbedHost = "www.youtube.com";
constexpr auto ThumbnailHost = "i.ytimg.com";

bool previewVideoId(const QString &id) {
    static const QRegularExpression allowed(QStringLiteral("\\A[A-Za-z0-9_-]{11}\\z"));
    return allowed.match(id).hasMatch();
}

enum class PreviewPart { Title, Thumbnail };

QUrl previewEndpoint(const QString &id, PreviewPart part) {
    if (!previewVideoId(id)) return {};
    if (part == PreviewPart::Thumbnail) {
        return QUrl(QStringLiteral("https://i.ytimg.com/vi/") + id + QStringLiteral("/hqdefault.jpg"));
    }
    QUrl url(QStringLiteral("https://www.youtube.com/oembed"));
    QUrlQuery query;
    query.addQueryItem(QStringLiteral("url"), QStringLiteral("https://www.youtube.com/watch?v=") + id);
    query.addQueryItem(QStringLiteral("format"), QStringLiteral("json"));
    url.setQuery(query);
    return url;
}

QString safePreviewTitle(QString title) {
    static const QRegularExpression nonDisplay(QStringLiteral("[\\p{Cc}\\x{202A}-\\x{202E}\\x{2066}-\\x{2069}]"));
    title.remove(nonDisplay);
    title = title.simplified().left(256);
    if (!title.isEmpty() && title.back().isHighSurrogate()) title.chop(1);
    return title;
}

QString parseTitle(const QByteArray &bytes) {
    const auto object = QJsonDocument::fromJson(bytes).object();
    if (object.value(QStringLiteral("type")).toString() != QStringLiteral("video")) return {};
    return safePreviewTitle(object.value(QStringLiteral("title")).toString());
}

QByteArray safeThumbnail(QByteArray bytes) {
    if (!bytes.startsWith(QByteArrayLiteral("\xff\xd8\xff"))) return {};
    QBuffer input(&bytes);
    input.open(QIODevice::ReadOnly);
    QImageReader reader(&input, QByteArrayLiteral("jpeg"));
    reader.setAutoDetectImageFormat(false);
    const auto size = reader.size();
    if (size.isEmpty() || size.width() > 1280 || size.height() > 720) return {};
    const auto image = reader.read();
    if (image.isNull()) return {};
    // Re-encode rather than exposing the remote file and its metadata to QML.
    QByteArray sanitized;
    QBuffer output(&sanitized);
    output.open(QIODevice::WriteOnly);
    if (!image.save(&output, "JPEG", 80) || sanitized.size() > MaxThumbnailResponse) return {};
    return sanitized;
}

using BytesReady = std::function<void(QByteArray)>;

// Unconditionally restricted to the two provider-owned endpoints generated
// above. No video, arbitrary URL, redirects, cookies, or embed HTML.
class YouTubePreviewFetch final : public QObject {
public:
    YouTubePreviewFetch(QObject *parent, QUrl url, PreviewPart part, BytesReady done)
        : QObject(parent), m_url(std::move(url)),
          m_limit(part == PreviewPart::Title ? MaxTitleResponse : MaxThumbnailResponse),
          m_done(std::move(done)) {}

    void start() {
        const auto host = m_url.host();
        if (host != QString::fromLatin1(OEmbedHost) && host != QString::fromLatin1(ThumbnailHost)) {
            QTimer::singleShot(0, this, [this] { finish(false); });
            return;
        }
        QTimer::singleShot(PreviewTimeoutMs, this, [this] { finish(false); });
        send();
    }

private:
    void send() {
        // Unlike arbitrary image links, both endpoints are fixed provider
        // origins. Respect the system HTTPS proxy and IPv6; hostname and
        // certificate still have to verify against the exact YouTube host.
        const auto proxies = QNetworkProxyFactory::systemProxyForQuery(QNetworkProxyQuery(m_url));
        if (!proxies.isEmpty()) m_manager.setProxy(proxies.first());
        QNetworkRequest request(m_url);
        const QByteArray host = m_url.host().toLatin1();
        request.setRawHeader("Accept", host == OEmbedHost ? "application/json" : "image/jpeg");
        request.setRawHeader("Accept-Encoding", "identity");
        request.setRawHeader("Connection", "close");
        request.setAttribute(QNetworkRequest::Http2AllowedAttribute, false);
        request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
        request.setAttribute(QNetworkRequest::CookieLoadControlAttribute, QNetworkRequest::Manual);
        request.setAttribute(QNetworkRequest::CookieSaveControlAttribute, QNetworkRequest::Manual);
        request.setAttribute(QNetworkRequest::AuthenticationReuseAttribute, QNetworkRequest::Manual);
        request.setAttribute(QNetworkRequest::UseCredentialsAttribute, false);
        request.setAttribute(QNetworkRequest::CacheSaveControlAttribute, false);
        auto tls = QSslConfiguration::defaultConfiguration();
        tls.setProtocol(QSsl::TlsV1_2OrLater);
        tls.setPeerVerifyMode(QSslSocket::VerifyPeer);
        request.setSslConfiguration(tls);
        m_reply = m_manager.get(request);
        m_reply->setReadBufferSize(16 * 1024);
        connect(m_reply, &QNetworkReply::metaDataChanged, this, [this] { checkHeaders(); });
        connect(m_reply, &QIODevice::readyRead, this, [this] { readBody(); });
        connect(m_reply, &QNetworkReply::finished, this, [this] {
            checkHeaders();
            if (m_finished) return;
            readBody();
            if (!m_finished)
                finish(m_reply->error() == QNetworkReply::NoError
                    && m_reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt() == 200);
        });
    }

    void checkHeaders() {
        if (m_finished) return;
        const int status = m_reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        const auto coding = m_reply->rawHeader("Content-Encoding").trimmed().toLower();
        if ((status != 0 && status != 200) || (!coding.isEmpty() && coding != "identity")
            || m_reply->header(QNetworkRequest::ContentLengthHeader).toLongLong() > m_limit) finish(false);
    }

    void readBody() {
        if (m_finished) return;
        m_bytes += m_reply->read(m_limit + 1 - m_bytes.size());
        if (m_bytes.size() > m_limit) finish(false);
    }

    void finish(bool ok) {
        if (std::exchange(m_finished, true)) return;
        if (m_reply && !m_reply->isFinished()) m_reply->abort();
        m_done(ok ? std::move(m_bytes) : QByteArray());
        deleteLater();
    }

    QUrl m_url;
    int m_limit;
    BytesReady m_done;
    QNetworkAccessManager m_manager;
    QPointer<QNetworkReply> m_reply;
    QByteArray m_bytes;
    bool m_finished = false;
};

struct CachedPreview {
    QString title;
    QUrl image;
    qint64 time = 0;
    bool hasValue() const { return !title.isEmpty() || !image.isEmpty(); }
    bool fresh(qint64 now) const {
        return hasValue() && now - time <= (title.isEmpty() || image.isEmpty() ? PartialSeconds : FreshSeconds);
    }
};

class PreviewCache {
public:
    explicit PreviewCache() {
        const auto base = QStandardPaths::writableLocation(QStandardPaths::CacheLocation);
        if (base.isEmpty()) return;
        const auto directory = QDir(base).filePath(QStringLiteral("youtube-preview-v1"));
        if (QDir().mkpath(directory)) {
            m_dir = directory;
            pruneExpired();
        }
    }

    CachedPreview read(const QString &id) const {
        if (m_dir.isEmpty() || !previewVideoId(id)) return {};
        QFile metadata(file(id, ".json"));
        if (QFileInfo(metadata).isSymLink() || !metadata.open(QIODevice::ReadOnly) || metadata.size() > MaxTitleResponse) return {};
        const auto row = QJsonDocument::fromJson(metadata.read(MaxTitleResponse)).object();
        const auto time = row.value(QStringLiteral("time")).toInteger();
        const auto now = QDateTime::currentSecsSinceEpoch();
        if (time <= 0 || time > now || now - time > StaleSeconds) {
            metadata.close();
            remove(id);
            return {};
        }
        const auto jpg = file(id, ".jpg");
        const QFileInfo jpegInfo(jpg);
        const auto picture = row.value(QStringLiteral("image")).toBool() && jpegInfo.isFile()
            && !jpegInfo.isSymLink() && jpegInfo.size() > 0 && jpegInfo.size() <= MaxThumbnailResponse
            ? QUrl::fromLocalFile(jpg) : QUrl();
        return {safePreviewTitle(row.value(QStringLiteral("title")).toString()), picture, time};
    }

    CachedPreview write(const QString &id, QString title, const QByteArray &image, const CachedPreview &previous) {
        const auto now = QDateTime::currentSecsSinceEpoch();
        if (m_dir.isEmpty() || !previewVideoId(id) || !makeRoom(id)) {
            if (title.isEmpty()) title = previous.title;
            return {title, previous.image, previous.time};
        }
        const bool gotTitle = !title.isEmpty();
        if (title.isEmpty()) title = previous.title;
        QUrl picture = previous.image;
        const bool gotImage = !image.isEmpty() && persist(file(id, ".jpg"), image);
        if (gotImage) picture = QUrl::fromLocalFile(file(id, ".jpg"));
        // A partial refresh cannot make expired data from the other endpoint
        // live forever. Keep its old clock and rate-limit retries in memory.
        const bool keptOld = (!gotTitle && !previous.title.isEmpty()) || (!gotImage && !previous.image.isEmpty());
        const auto timestamp = keptOld ? previous.time : now;
        if (!title.isEmpty() || !picture.isEmpty()) {
            const auto body = QJsonDocument(QJsonObject{{"time",timestamp},{"title",title},{"image",!picture.isEmpty()}})
                .toJson(QJsonDocument::Compact);
            if (!persist(file(id, ".json"), body) && gotImage && previous.image.isEmpty()) {
                QFile::remove(file(id, ".jpg"));
                picture = QUrl();
            }
        }
        return {title, picture, timestamp};
    }

private:
    QString file(const QString &id, const QString &suffix) const {
        return QDir(m_dir).filePath(id + suffix);
    }
    static bool persist(const QString &path, const QByteArray &bytes) {
        QSaveFile output(path);
        return output.open(QIODevice::WriteOnly) && output.write(bytes) == bytes.size() && output.commit();
    }
    bool remove(const QString &id) const {
        bool ok = true;
        for (const auto &suffix : {QStringLiteral(".json"),QStringLiteral(".jpg")}) {
            const auto path = file(id, suffix);
            if (QFile::exists(path) && !QFile::remove(path)) ok = false;
        }
        return ok;
    }
    void pruneExpired() const {
        const auto files = QDir(m_dir).entryInfoList({QStringLiteral("*.json"),QStringLiteral("*.jpg")},
            QDir::Files | QDir::NoSymLinks);
        for (const auto &entry : files) {
            const auto id = entry.completeBaseName();
            if (!previewVideoId(id)) continue;
            if (entry.suffix() == QStringLiteral("json")) {
                (void) read(id);
            } else if (!QFile::exists(file(id, ".json")) &&
                       entry.lastModified().secsTo(QDateTime::currentDateTime()) > StaleSeconds) {
                QFile::remove(entry.absoluteFilePath());
            }
        }
    }
    bool makeRoom(const QString &id) const {
        // Count both halves, including orphans after a process interruption.
        const auto files = QDir(m_dir).entryInfoList({QStringLiteral("*.json"),QStringLiteral("*.jpg")},
            QDir::Files | QDir::NoSymLinks, QDir::Time);
        QStringList keys;
        for (const auto &entry : files) {
            const auto key = entry.completeBaseName();
            if (previewVideoId(key) && key != id && !keys.contains(key)) keys.push_back(key);
        }
        while (keys.size() >= CacheRecords) {
            if (!remove(keys.takeLast())) return false;
        }
        return true;
    }

    QString m_dir;
};

using PreviewReady = std::function<void(const CachedPreview &, const QString &)>;
using IsCurrent = std::function<bool()>;
struct PreviewSubscriber { IsCurrent isCurrent; PreviewReady ready; };
struct PreviewJob {
    QString video;
    CachedPreview previous;
    std::vector<PreviewSubscriber> subscribers;
    QString title;
    QByteArray thumbnail;
    int waiting = 2;
    bool running = false;
};

class YouTubePreviewRuntime final : public QObject {
public:
    explicit YouTubePreviewRuntime(QObject *parent) : QObject(parent) {}
    void request(const QString &video, bool allowNetwork, IsCurrent isCurrent, PreviewReady ready) {
        const auto now = QDateTime::currentSecsSinceEpoch();
        const auto cached = m_cache.read(video);
        if (cached.hasValue()) deliverSoon(cached, {}, isCurrent, ready);
        if (cached.fresh(now)) return;
        for (auto &job : m_jobs) {
            if (job->video == video) {
                if (job->subscribers.size() < 64)
                    job->subscribers.push_back({std::move(isCurrent),std::move(ready)});
                return;
            }
        }
        // Opening a notebook must not contact YouTube. Only deliberate
        // additions and explicit preview requests opt into the network.
        if (!allowNetwork) {
            if (!cached.hasValue()) deliverSoon({}, {}, isCurrent, ready);
            return;
        }
        if (!QSslSocket::supportsSsl() || (m_backoff.value(video) > now)) {
            if (!cached.hasValue()) deliverSoon({}, tr("YouTube preview unavailable."), isCurrent, ready);
            return;
        }
        if (m_jobs.size() >= MaxVideoJobs + MaxQueuedVideos) {
            if (!cached.hasValue()) deliverSoon({}, tr("YouTube preview queue is full."), isCurrent, ready);
            return;
        }
        auto job = std::make_shared<PreviewJob>();
        job->video = video;
        job->previous = cached;
        job->subscribers.push_back({std::move(isCurrent),std::move(ready)});
        m_jobs.push_back(std::move(job));
        pump();
    }

private:
    void deliverSoon(CachedPreview cached, QString error, IsCurrent isCurrent, PreviewReady ready) {
        QTimer::singleShot(0, this, [cached, error, isCurrent, ready] {
            if (isCurrent()) ready(cached, error);
        });
    }
    void pump() {
        while (m_active < MaxVideoJobs) {
            const auto next = std::find_if(m_jobs.begin(), m_jobs.end(), [](const auto &job) { return !job->running; });
            if (next == m_jobs.end()) return;
            const auto job = *next;
            if (std::none_of(job->subscribers.begin(), job->subscribers.end(),
                             [](const auto &s) { return s.isCurrent(); })) {
                m_jobs.erase(next);
                continue;
            }
            job->running = true;
            ++m_active;
            for (const auto part : {PreviewPart::Title, PreviewPart::Thumbnail}) {
                auto *fetch = new YouTubePreviewFetch(this, previewEndpoint(job->video, part), part,
                    [this,job,part](QByteArray bytes) {
                        if (part == PreviewPart::Title) job->title = parseTitle(bytes);
                        else job->thumbnail = safeThumbnail(std::move(bytes));
                        if (--job->waiting == 0) complete(job);
                    });
                fetch->start();
            }
        }
    }
    void complete(const std::shared_ptr<PreviewJob> &job) {
        --m_active;
        m_jobs.erase(std::find(m_jobs.begin(), m_jobs.end(), job));
        CachedPreview result = job->previous;
        if (!job->title.isEmpty() || !job->thumbnail.isEmpty())
            result = m_cache.write(job->video, job->title, job->thumbnail, job->previous);
        if (m_backoff.size() >= CacheRecords * 2) m_backoff.clear();
        m_backoff.insert(job->video, QDateTime::currentSecsSinceEpoch() + (result.hasValue() ? 3600 : 300));
        for (const auto &subscriber : job->subscribers)
            deliverSoon(result, result.hasValue() ? QString() : tr("YouTube preview unavailable."),
                        subscriber.isCurrent, subscriber.ready);
        pump();
    }

    PreviewCache m_cache;
    std::deque<std::shared_ptr<PreviewJob>> m_jobs;
    QHash<QString,qint64> m_backoff;
    int m_active = 0;
};
} // namespace

bool MediaFrameRuntime::requestYouTubePreview(const QString &id, bool allowNetwork) {
    const auto row = multimediaFrame(id);
    const auto video = row.value(QStringLiteral("video_id")).toString();
    if (row.value(QStringLiteral("kind")).toString() != QStringLiteral("youtube") || !previewVideoId(video)) return false;
    const auto context = pdfContextKey();
    YouTubePreviewRuntime *runtime = nullptr;
    for (auto *child : children()) {
        if ((runtime = dynamic_cast<YouTubePreviewRuntime *>(child))) break;
    }
    if (!runtime) runtime = new YouTubePreviewRuntime(this);
    const QPointer<MediaFrameRuntime> self(this);
    runtime->request(video, allowNetwork,
        [self, id, context, video] {
            if (!self || self->pdfContextKey() != context) return false;
            const auto frame = self->multimediaFrame(id);
            return frame.value(QStringLiteral("kind")).toString() == QStringLiteral("youtube")
                && frame.value(QStringLiteral("video_id")).toString() == video;
        },
        [self,id](const CachedPreview &value, const QString &error) {
            if (self) emit self->youTubePreviewReady(id, value.title, value.image, error);
        });
    return true;
}
