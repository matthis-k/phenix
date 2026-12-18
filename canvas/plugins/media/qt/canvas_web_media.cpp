#include "media_frame_runtime.h"

#include <QBuffer>
#include <QHostInfo>
#include <QImageReader>
#include <QNetworkAccessManager>
#include <QNetworkProxy>
#include <QNetworkReply>
#include <QPointer>
#include <QSslConfiguration>
#include <QSslSocket>
#include <QTemporaryDir>
#include <QTemporaryFile>
#include <QTimer>
#include <algorithm>
#include <functional>
#include <utility>
#include <vector>

namespace {
constexpr qint64 MaxBytes = 8 * 1024 * 1024;
constexpr int TimeoutMs = 12000;
constexpr int MaxConcurrent = 2;
constexpr int MaxRetained = 4;
constexpr int MaxSide = 4096;
constexpr qint64 MaxImagePixels = 8 * 1024 * 1024;
constexpr qint64 MaxAnimationPixels = 24 * 1024 * 1024;
constexpr int MaxFrames = 120;

// Qt's isGlobal() also accepts some special-use addresses. Only permit
// ordinary IPv4 unicast. Never map IPv6, including IPv4-mapped/NAT64 forms.
bool publicIPv4(const QHostAddress &address) {
    if (address.protocol() != QAbstractSocket::IPv4Protocol) return false;
    const auto ip = address.toIPv4Address();
    const auto first = ip >> 24;
    const auto second = (ip >> 16) & 255;
    const auto third = (ip >> 8) & 255;
    if (first == 0 || first == 10 || first == 127 || first >= 224) return false;
    if (first == 100 && second >= 64 && second <= 127) return false;
    if (first == 169 && second == 254) return false;
    if (first == 172 && second >= 16 && second <= 31) return false;
    if (first == 192 && ((second == 0 && (third == 0 || third == 2)) ||
                         second == 168 || (second == 88 && third == 99))) return false;
    if (first == 198 && (second == 18 || second == 19 || (second == 51 && third == 100))) return false;
    if (first == 203 && second == 0 && third == 113) return false;
    return true;
}

QByteArray publicDnsName(const QUrl &url) {
    if (!url.isValid() || url.scheme() != QStringLiteral("https") ||
        !url.userInfo().isEmpty() || url.authority().contains(QLatin1Char('@')) ||
        url.port(443) != 443 || url.hasFragment()) return {};
    const auto name = QUrl::toAce(url.host()).toLower();
    const auto parts = name.split('.');
    if (name.size() > 253 || parts.size() < 2) return {};
    for (const auto &part : parts) {
        if (part.isEmpty() || part.size() > 63 || part.startsWith('-') || part.endsWith('-')) return {};
        for (const char c : part)
            if (!((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-')) return {};
    }
    const auto suffix = parts.last();
    if (suffix.front() < 'a' || suffix.front() > 'z' || suffix == "localhost" ||
        suffix == "local" || suffix == "localdomain" || suffix == "internal" || suffix == "lan" ||
        suffix == "test" || suffix == "example" || suffix == "invalid" || suffix == "onion" ||
        name == "home.arpa" || name.endsWith(".home.arpa")) return {};
    return name;
}

struct ImageKind {
    QByteArray format;
    QString mime;
};

// A GIF's individual frame rectangles are attacker-controlled independently
// of the logical screen. Guard each one before QML sees the animation.
bool boundedGif(const QByteArray &gif, const QSize &screen) {
    if (gif.size() < 13) return false;
    const auto at = [&gif](qsizetype i) { return static_cast<unsigned char>(gif.at(i)); };
    const auto le16 = [&at](qsizetype i) { return int(at(i)) | (int(at(i + 1)) << 8); };
    const auto colors = [](unsigned char packed) {
        return packed & 128 ? 3 * (2 << (packed & 7)) : 0;
    };
    qsizetype next = 13 + colors(at(10));
    auto subBlocks = [&] {
        while (next < gif.size()) {
            const auto length = at(next++);
            if (length == 0) return true;
            if (length > gif.size() - next) return false;
            next += length;
        }
        return false;
    };
    int frames = 0;
    const qint64 pixels = qint64(screen.width()) * screen.height();
    while (next < gif.size()) {
        const auto block = at(next++);
        if (block == 0x3b) return frames > 0;
        if (block == 0x21) {
            if (next == gif.size()) return false;
            ++next; // extension label
            if (!subBlocks()) return false;
            continue;
        }
        if (block != 0x2c || gif.size() - next < 9) return false;
        const int x = le16(next), y = le16(next + 2);
        const int w = le16(next + 4), h = le16(next + 6);
        if (w == 0 || h == 0 || x + w > screen.width() || y + h > screen.height() ||
            ++frames > MaxFrames || pixels * frames > MaxAnimationPixels) return false;
        next += 9 + colors(at(next + 8));
        if (next >= gif.size()) return false;
        const auto lzwBits = at(next++);
        if (lzwBits < 2 || lzwBits > 8 || !subBlocks()) return false;
    }
    return false;
}

ImageKind verifiedImage(QByteArray &bytes) {
    ImageKind type;
    if (bytes.startsWith(QByteArrayLiteral("\x89PNG\r\n\x1a\n")))
        type = {"png", QStringLiteral("image/png")};
    else if (bytes.startsWith(QByteArrayLiteral("\xff\xd8\xff")))
        type = {"jpeg", QStringLiteral("image/jpeg")};
    else if (bytes.startsWith("GIF87a") || bytes.startsWith("GIF89a"))
        type = {"gif", QStringLiteral("image/gif")};
    else if (bytes.size() >= 12 && bytes.startsWith("RIFF") && bytes.mid(8, 4) == "WEBP")
        type = {"webp", QStringLiteral("image/webp")};
    else return {};

    QBuffer buffer(&bytes);
    if (!buffer.open(QIODevice::ReadOnly)) return {};
    QImageReader reader(&buffer, type.format);
    reader.setAutoDetectImageFormat(false);
    if (!reader.canRead()) return {};
    const auto size = reader.size();
    const qint64 pixels = qint64(size.width()) * size.height();
    if (!size.isValid() || size.isEmpty() || size.width() > MaxSide || size.height() > MaxSide ||
        pixels <= 0 || pixels > MaxImagePixels) return {};
    if (type.format == "gif") {
        if (!boundedGif(bytes, size)) return {};
    } else if (reader.supportsAnimation()) {
        const auto count = reader.imageCount();
        if (count < 1 || count > MaxFrames || pixels * count > MaxAnimationPixels) return {};
    }
    return type;
}

using Current = std::function<bool()>;
using Complete = std::function<void(const QUrl &, const QString &, const QString &)>;

struct CacheEntry {
    QString key;
    QString file;
    QString mime;
};

class WebMediaRuntime;

class WebMediaFetch final : public QObject {
public:
    WebMediaFetch(WebMediaRuntime *runtime, QString key, QUrl url, QByteArray name,
                  Current current, Complete complete);
    void start();
    const QString &key() const { return m_key; }
private:
    void resolve(const QHostInfo &info);
    void consume();
    void metadata();
    void networkFinished();
    void finish(const QString &error, const ImageKind &type = {});
    WebMediaRuntime *m_runtime;
    const QString m_key;
    const QUrl m_url;
    const QByteArray m_name;
    const Current m_current;
    const Complete m_complete;
    QNetworkAccessManager m_manager;
    QPointer<QNetworkReply> m_reply;
    QByteArray m_bytes;
    int m_lookup = -1;
    bool m_finished = false;
};

class WebMediaRuntime final : public QObject {
public:
    explicit WebMediaRuntime(QObject *parent) : QObject(parent) {}
    bool request(QString key, QUrl url, bool allowNetwork, Current current, Complete complete) {
        for (const auto *fetch : m_pending)
            if (fetch->key() == key) return true;
        // The temporary cache is shared by identical URLs for this app run.
        // In-flight requests and replies are still guarded per placement.
        const auto cacheKey = url.toString(QUrl::FullyEncoded);
        for (const auto &entry : m_cache) {
            if (entry.key == cacheKey && QFile::exists(entry.file)) {
                QTimer::singleShot(0, this, [entry, current, complete]{
                    if (!current()) return;
                    if (QFile::exists(entry.file)) complete(QUrl::fromLocalFile(entry.file), entry.mime, {});
                    else complete({}, {}, tr("The temporary image expired. Try loading it again."));
                });
                return true;
            }
        }
        if (!allowNetwork) return false;
        const auto name = publicDnsName(url);
        QString error;
        if (name.isEmpty())
            error = tr("Web images require a public HTTPS address with no login, port, or fragment.");
        else if (!QSslSocket::supportsSsl() || !m_dir.isValid())
            error = tr("Secure web image loading is not available on this device.");
        else if (m_pending.size() >= MaxConcurrent)
            error = tr("Two web images are already loading. Try again shortly.");
        if (!error.isEmpty()) {
            QTimer::singleShot(0, this, [current, complete, error]{
                if (current()) complete({}, {}, error);
            });
            return true;
        }
        auto *fetch = new WebMediaFetch(this, key, std::move(url), name, std::move(current), std::move(complete));
        m_pending.push_back(fetch);
        fetch->start();
        return true;
    }

    void finished(WebMediaFetch *fetch) {
        m_pending.erase(std::remove(m_pending.begin(), m_pending.end(), fetch), m_pending.end());
    }
    CacheEntry store(const QString &key, const QByteArray &bytes, const ImageKind &type) {
        // A platform may keep a playing animation's file open. Do not lose
        // track of an unremovable cache file and exceed the retained byte cap.
        auto remove = [this](std::vector<CacheEntry>::iterator item) {
            if (QFile::exists(item->file) && !QFile::remove(item->file)) return false;
            m_cache.erase(item);
            return true;
        };
        const auto old = std::find_if(m_cache.begin(), m_cache.end(), [&](const CacheEntry &entry){
            return entry.key == key;
        });
        if (old != m_cache.end() && !remove(old)) return {};
        if (m_cache.size() >= MaxRetained && !remove(m_cache.begin())) return {};

        QTemporaryFile output(m_dir.filePath(QStringLiteral("media-XXXXXX.") + QString::fromLatin1(type.format)));
        if (!output.open() || output.write(bytes) != bytes.size() || !output.flush()) return {};
        output.close();
        output.setAutoRemove(false);
        CacheEntry saved{key, output.fileName(), type.mime};
        m_cache.push_back(saved);
        return saved;
    }

private:
    QTemporaryDir m_dir;
    std::vector<CacheEntry> m_cache;
    std::vector<WebMediaFetch *> m_pending;
};

WebMediaFetch::WebMediaFetch(WebMediaRuntime *runtime, QString key, QUrl url, QByteArray name,
                             Current current, Complete complete)
    : QObject(runtime), m_runtime(runtime), m_key(std::move(key)), m_url(std::move(url)),
      m_name(std::move(name)), m_current(std::move(current)), m_complete(std::move(complete)) {
    m_manager.setProxy(QNetworkProxy::NoProxy);
}

void WebMediaFetch::start() {
    // A total deadline covers DNS, TLS and slow chunked bodies, not merely inactivity.
    QTimer::singleShot(TimeoutMs, this, [this]{ finish(tr("Web image download timed out.")); });
    m_lookup = QHostInfo::lookupHost(QString::fromLatin1(m_name) + QLatin1Char('.'), this, [this](const QHostInfo &info){
        resolve(info);
    });
}

void WebMediaFetch::resolve(const QHostInfo &info) {
    m_lookup = -1;
    if (m_finished) return;
    if (!m_current()) return finish({});
    QHostAddress address;
    if (info.error() == QHostInfo::NoError) {
        for (const auto &candidate : info.addresses()) {
            if (publicIPv4(candidate)) {
                address = candidate;
                break;
            }
        }
    }
    if (address.isNull()) return finish(tr("The host did not resolve to a public IPv4 address."));

    // Pin the transport destination, but keep the original DNS name for the
    // HTTP authority and TLS hostname verification/SNI. No second DNS lookup.
    auto endpoint = m_url;
    endpoint.setHost(address.toString());
    QNetworkRequest request(endpoint);
    request.setRawHeader("Host", m_name);
    const bool webp = QImageReader::supportedImageFormats().contains("webp");
    request.setRawHeader("Accept", webp ? "image/png, image/jpeg, image/gif, image/webp"
                                        : "image/png, image/jpeg, image/gif");
    request.setRawHeader("Accept-Encoding", "identity");
    request.setRawHeader("Connection", "close");
    request.setAttribute(QNetworkRequest::Http2AllowedAttribute, false);
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    request.setAttribute(QNetworkRequest::CookieLoadControlAttribute, QNetworkRequest::Manual);
    request.setAttribute(QNetworkRequest::CookieSaveControlAttribute, QNetworkRequest::Manual);
    request.setAttribute(QNetworkRequest::AuthenticationReuseAttribute, QNetworkRequest::Manual);
    request.setAttribute(QNetworkRequest::UseCredentialsAttribute, false);
    request.setAttribute(QNetworkRequest::CacheLoadControlAttribute, QNetworkRequest::AlwaysNetwork);
    request.setAttribute(QNetworkRequest::CacheSaveControlAttribute, false);
    auto tls = QSslConfiguration::defaultConfiguration();
    tls.setProtocol(QSsl::TlsV1_2OrLater);
    tls.setPeerVerifyMode(QSslSocket::VerifyPeer);
    request.setSslConfiguration(tls);
    request.setPeerVerifyName(QString::fromLatin1(m_name));
    m_reply = m_manager.get(request);
    m_reply->setReadBufferSize(64 * 1024);
    connect(m_reply, &QNetworkReply::metaDataChanged, this, [this]{ metadata(); });
    connect(m_reply, &QIODevice::readyRead, this, [this]{ consume(); });
    connect(m_reply, &QNetworkReply::finished, this, [this]{ networkFinished(); });
}

void WebMediaFetch::metadata() {
    if (m_finished || !m_reply) return;
    if (!m_current()) return finish({});
    const auto status = m_reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (status && status != 200)
        return finish(status >= 300 && status < 400 ? tr("Web image redirects are not followed.")
                                                   : tr("The image server rejected the download."));
    const auto contentEncoding = m_reply->rawHeader("Content-Encoding").trimmed().toLower();
    if (!contentEncoding.isEmpty() && contentEncoding != "identity")
        return finish(tr("Compressed HTTP transfers are not accepted for web images."));
    const auto declared = m_reply->header(QNetworkRequest::ContentLengthHeader);
    if (declared.isValid() && declared.toLongLong() > MaxBytes)
        return finish(tr("The web image exceeds the 8 MiB limit."));
}

void WebMediaFetch::consume() {
    if (m_finished || !m_reply) return;
    if (!m_current()) return finish({});
    m_bytes += m_reply->read(MaxBytes + 1 - m_bytes.size());
    if (m_bytes.size() > MaxBytes) finish(tr("The web image exceeds the 8 MiB limit."));
}

void WebMediaFetch::networkFinished() {
    if (m_finished || !m_reply) return;
    metadata();
    if (m_finished) return;
    if (m_reply->error() != QNetworkReply::NoError ||
        m_reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt() != 200)
        return finish(tr("Couldn't download the image over a verified HTTPS connection."));
    consume();
    if (m_finished) return;
    const auto type = verifiedImage(m_bytes);
    if (type.mime.isEmpty())
        return finish(tr("This is not a supported image, or it exceeds the image or animation limits."));
    finish({}, type);
}

void WebMediaFetch::finish(const QString &error, const ImageKind &type) {
    if (std::exchange(m_finished, true)) return;
    if (m_lookup >= 0) QHostInfo::abortHostLookup(m_lookup);
    if (m_reply && !m_reply->isFinished()) m_reply->abort();
    m_runtime->finished(this);
    if (m_current()) {
        if (!type.mime.isEmpty()) {
            const auto entry = m_runtime->store(m_url.toString(QUrl::FullyEncoded), m_bytes, type);
            if (entry.file.isEmpty()) m_complete({}, {}, tr("Couldn't store the temporary image."));
            else m_complete(QUrl::fromLocalFile(entry.file), entry.mime, {});
        } else if (!error.isEmpty()) {
            m_complete({}, {}, error);
        }
    }
    deleteLater();
}

} // namespace

bool MediaFrameRuntime::requestWebMediaFrame(const QString &id, bool allowNetwork) {
    const auto row = multimediaFrame(id);
    if (row.value(QStringLiteral("kind")).toString() != QStringLiteral("web_image")) return false;
    const auto source = row.value(QStringLiteral("url")).toString();
    const auto context = pdfContextKey();
    WebMediaRuntime *runtime = nullptr;
    for (auto *child : children()) {
        if ((runtime = dynamic_cast<WebMediaRuntime *>(child))) break;
    }
    if (!runtime) {
        if (!allowNetwork) return false;
        runtime = new WebMediaRuntime(this);
    }
    const QUrl url = source.size() <= 4096 ? QUrl(source, QUrl::StrictMode) : QUrl();
    const QPointer<MediaFrameRuntime> self(this);
    return runtime->request(context + QLatin1Char('/') + id + QLatin1Char('/') + source, url, allowNetwork,
        [self, id, context, source]{
            if (!self || self->pdfContextKey() != context) return false;
            const auto item = self->multimediaFrame(id);
            return item.value(QStringLiteral("kind")).toString() == QStringLiteral("web_image") &&
                   item.value(QStringLiteral("url")).toString() == source;
        },
        [self, id](const QUrl &local, const QString &mime, const QString &error){
            if (self) emit self->webMediaFrameReady(id, local, mime, error);
        });
}
