#include "clipboard_snapshot.h"
#include "media_frame_runtime.h"

#include <QDesktopServices>
#include "source_mime.h"
#include <QRegularExpression>
#include <QUrlQuery>
#ifdef CANVAS_VIDEO_POSTER
#include "video_poster.h"
#endif
#include <algorithm>
#include <optional>

using canvas_detail::object;
using canvas_detail::payload;
using canvas_detail::viewTransform;

namespace {
constexpr qint64 mediaLimit = 64 * 1024 * 1024;
constexpr int playbackSlots = 2;

QString idText(const QVariant &value)
{
    if (!value.isValid() || value.isNull()) return {};
    return value.metaType().id() == QMetaType::QString ? value.toString() : QString::number(value.toULongLong());
}

// Allow media containers, not playlists or formats that can resolve external URLs.
QString extensionForMime(const QString &mime)
{
    static const QHash<QString, QString> extensions{
        {"audio/mpeg", "mp3"}, {"audio/mp4", "m4a"}, {"audio/x-m4a", "m4a"},
        {"audio/aac", "aac"}, {"audio/flac", "flac"}, {"audio/x-flac", "flac"},
        {"audio/vnd.wave", "wav"}, {"audio/x-wav", "wav"}, {"audio/wav", "wav"}, {"audio/ogg", "ogg"},
        {"audio/x-flac+ogg", "ogg"},
        {"audio/opus", "opus"}, {"audio/x-opus+ogg", "opus"}, {"audio/webm", "webm"},
        {"video/mp4", "mp4"}, {"video/webm", "webm"}, {"video/x-matroska", "mkv"},
        {"video/quicktime", "mov"}, {"video/mpeg", "mpg"}, {"video/ogg", "ogv"}
    };
    return extensions.value(mime);
}

bool stageMedia(const QUrl &url, const QString &path, const QString &kind, QString &mime, QString &error)
{
    if (!url.isLocalFile() && url.scheme() != QStringLiteral("content")) {
        error = QObject::tr("Choose a local file or a file from Android Files.");
        return false;
    }
    QFile input(url.isLocalFile() ? url.toLocalFile() : url.toString());
    QFile stage(path);
    if (!input.open(QIODevice::ReadOnly) || !stage.open(QIODevice::WriteOnly)) {
        error = QObject::tr("Cannot read the selected media file.");
        return false;
    }
    if (input.size() > mediaLimit) {
        error = QObject::tr("Media frames accept files up to 64 MiB.");
        return false;
    }
    qint64 total = 0;
    for (;;) {
        const auto chunk = input.read(64 * 1024);
        if (chunk.isEmpty() && input.error() != QFileDevice::NoError) {
            error = QObject::tr("Cannot read the selected media file.");
            return false;
        }
        if (chunk.isEmpty()) break;
        if (total == 0) {
            mime = canvas_source::inferMime(chunk);
            if ((!kind.isEmpty() && !mime.startsWith(kind + '/')) || extensionForMime(mime).isEmpty()) {
                error = kind.isEmpty() ? QObject::tr("This is not a supported local audio or video file.")
                                       : QObject::tr("This is not a supported local %1 file.").arg(kind);
                return false;
            }
        }
        total += chunk.size();
        if (total > mediaLimit || stage.write(chunk) != chunk.size()) {
            error = total > mediaLimit ? QObject::tr("Media frames accept files up to 64 MiB.")
                                      : QObject::tr("Cannot stage the media file. Check available storage.");
            return false;
        }
    }
    if (!total || !stage.flush()) {
        error = QObject::tr("The file is empty or could not be staged.");
        return false;
    }
    return true;
}

QVariantList placementRect(const QJsonObject &viewData, const QRectF &area, const QString &kind, qsizetype count,
                           std::optional<QPointF> anchor = {})
{
    if (!area.isValid() || !std::isfinite(area.x()) || !std::isfinite(area.y())
        || !std::isfinite(area.width()) || !std::isfinite(area.height())) return {};
    const auto view = viewTransform(viewData);
    bool valid = false;
    const auto inverse = view.inverted(&valid);
    const auto scale = canvas_detail::cameraScale(view);
    if (!valid || !std::isfinite(scale) || scale <= 0.) return {};
    const double displayWidth = std::min(area.width() * .52, kind == QStringLiteral("audio") ? 480. : 600.);
    const double displayHeight = kind == QStringLiteral("audio") ? 106. : std::min(displayWidth * 9. / 16., area.height() * .60);
    const auto center = inverse.map(anchor.value_or(area.center() + QPointF((count % 3 - 1) * 32., (count % 3 - 1) * 20.)));
    const auto w = std::clamp(displayWidth / scale, 48., 15000.);
    const auto h = std::clamp(displayHeight / scale, 32., 15000.);
    return {center.x() - w / 2., center.y() - h / 2., w, h};
}

QUrl httpsUrl(const QString &input)
{
    if (input.size() > 2048) return {};
    QUrl url(input.trimmed(), QUrl::StrictMode);
    if (!url.isValid() || url.scheme() != QStringLiteral("https") || url.host().isEmpty()
        || !url.userInfo().isEmpty() || url.authority().contains('@') || (url.port() != -1 && url.port() != 443))
        return {};
    url.setPort(-1);
    url.setFragment({});
    return url;
}

bool validVideoId(const QString &id)
{
    static const QRegularExpression pattern(QStringLiteral("\\A[A-Za-z0-9_-]{11}\\z"));
    return pattern.match(id).hasMatch();
}

QString youtubeId(const QString &input)
{
    const auto url = httpsUrl(input);
    const auto host = url.host();
    const auto path = url.path(QUrl::FullyEncoded);
    QString id;
    if (host == QStringLiteral("youtu.be")) {
        if (path.count('/') == 1) id = path.mid(1);
    } else if (host == QStringLiteral("youtube.com") || host == QStringLiteral("www.youtube.com")
            || host == QStringLiteral("m.youtube.com")) {
        if (path == QStringLiteral("/watch")) {
            const auto items = QUrlQuery(url).allQueryItemValues(QStringLiteral("v"), QUrl::FullyDecoded);
            if (items.size() == 1) id = items.front();
        } else if (path.count('/') == 2 && (path.startsWith(QStringLiteral("/shorts/"))
                   || path.startsWith(QStringLiteral("/live/")) || path.startsWith(QStringLiteral("/embed/")))) {
            id = path.section('/', 2, 2);
        }
    }
    return validVideoId(id) ? id : QString{};
}

bool directRasterLink(const QUrl &url)
{
    // Do not probe a server or infer that a general webpage is an image.
    // The existing loading path still verifies the actual response.
    if (!url.isValid() || url.isEmpty()) return false;
    static const QSet<QString> rasterSuffixes{
        QStringLiteral("png"), QStringLiteral("jpg"), QStringLiteral("jpeg"),
        QStringLiteral("gif"), QStringLiteral("webp"), QStringLiteral("avif"),
        QStringLiteral("bmp"), QStringLiteral("ico")
    };
    return rasterSuffixes.contains(QFileInfo(url.path(QUrl::FullyDecoded)).suffix().toLower());
}
} // namespace

QVariantMap MediaFrameRuntime::multimediaFrame(const QString &id) const
{
    for (const auto &candidate : m_multimediaFrames) {
        const auto row = candidate.toMap();
        if (row.value("id").toString() == id) return row;
    }
    return {};
}

void MediaFrameRuntime::refreshMultimediaFrames()
{
    const auto context = pdfContextKey();
    QVariantList frames;
    if (char *raw = canvas_media_frames()) {
        frames = QJsonDocument::fromJson(QByteArray(raw)).array().toVariantList();
        canvas_free_string(raw);
    }
    QSet<QString> ids;
    for (auto &entry : frames) {
        auto row = entry.toMap();
        row["id"] = idText(row.value("id"));
        ids.insert(row.value("id").toString());
        const auto source = idText(row.value("source"));
        if (!source.isEmpty()) row["source"] = source;
        row["context"] = context;
        entry = row;
    }
    if (m_multimediaContext != context) {
        m_multimediaContext = context;
        m_multimediaPlayback.clear();
    } else {
        for (auto it = m_multimediaPlayback.begin(); it != m_multimediaPlayback.end();)
            if (!ids.contains(it.key())) it = m_multimediaPlayback.erase(it);
            else ++it;
    }
    if (m_multimediaFrames != frames) {
        m_multimediaFrames = std::move(frames);
        emit multimediaFramesChanged();
    }
}

bool MediaFrameRuntime::addMultimediaFile(const QUrl &url, const QString &kind, const QRectF &area, const QVariant &position)
{
    return placeMultimediaSource(url,kind,area,position,{});
}

bool MediaFrameRuntime::placeMultimediaSource(const QUrl &url,const QString &kind,const QRectF &area,
                                               const QVariant &position,std::shared_ptr<QTemporaryDir> inputStage)
{
    if (busy() || m_multimediaImportPending)
        return fail(tr("Finish the current operation before adding media."));
    if (!kind.isEmpty() && kind != QStringLiteral("audio") && kind != QStringLiteral("video"))
        return fail(tr("Choose Audio or Video."));
    const std::optional<QPointF> anchor = position.canConvert<QPointF>() ? std::optional<QPointF>(position.toPointF()) : std::nullopt;
    const auto rect = placementRect(m_surface->extensionView(), area, kind, m_multimediaFrames.size(),anchor);
    if (rect.isEmpty()) return false;
    const auto audioRect = kind.isEmpty() ? placementRect(m_surface->extensionView(), area, QStringLiteral("audio"), m_multimediaFrames.size(),anchor) : rect;
    const auto context = pdfContextKey();
    const auto layer=m_surface->contextPlacement({},true).value("layer");
    m_multimediaImportPending = true;
    m_pdfWorkers.setMaxThreadCount(2);
    QPointer<MediaFrameRuntime> self(this);
    m_pdfWorkers.start([self, url, kind, rect, audioRect, context,layer,inputStage=std::move(inputStage)] {
        const auto stage = std::make_shared<QTemporaryDir>();
        const auto path = stage->filePath(QStringLiteral("source-media"));
        QString mime, error;
        if (!stage->isValid()) error = tr("Cannot make a temporary media workspace.");
        else stageMedia(url, path, kind, mime, error);
        auto title = url.isLocalFile() ? QFileInfo(url.toLocalFile()).completeBaseName() : QString{};
        static const QRegularExpression controls(QStringLiteral("[\\p{Cc}\\p{Cf}]"));
        title = title.remove(controls).trimmed().left(100);
        if (!title.isEmpty() && title.back().isHighSurrogate()) title.chop(1);
        if (!self) return;
        const auto detectedKind = mime.section('/', 0, 0);
        const auto placement = detectedKind == QStringLiteral("audio") ? audioRect : rect;
        QMetaObject::invokeMethod(self, [self, stage, context, path, title, mime, error, detectedKind, placement,layer] {
            if (!self) return;
            self->m_multimediaImportPending = false;
            if (self->pdfContextKey() != context || self->busy()) return;
            if(self->m_surface->contextPlacement({},true).value("layer")!=layer)return;
            if (!error.isEmpty()) { self->fail(error); return; }
            const auto result = object(canvas_media_frame_create(path.toUtf8().constData(), payload(QVariantMap{
                {"kind", detectedKind}, {"mime", mime}, {"rect", placement}, {"label", title}}).constData()));
            if (!result.value("ok").toBool()) {
                self->fail(result.value("error").toString(tr("Could not place the media.")));
                return;
            }
            self->changed();
        }, Qt::QueuedConnection);
    });
    return true;
}

bool MediaFrameRuntime::addYouTubeFrame(const QString &url, const QRectF &area, const QVariant &position)
{
    if (busy()) return false;
    const auto id = youtubeId(url);
    if (id.isEmpty())
        return fail(tr("Use an HTTPS YouTube watch, short, live, or share link."));
    const auto anchor=position.canConvert<QPointF>()?std::optional<QPointF>(position.toPointF()):std::nullopt;
    const auto rect = placementRect(m_surface->extensionView(), area, QStringLiteral("youtube"), m_multimediaFrames.size(),anchor);
    if (rect.isEmpty()) return false;
    const auto result = object(canvas_media_frame_create("", payload(QVariantMap{
        {"kind", "youtube"}, {"video_id", id}, {"rect", rect}}).constData()));
    if (!result.value("ok").toBool())
        return fail(result.value("error").toString(tr("Could not place the YouTube link.")));
    changed();
    requestYouTubePreview(idText(result.value("id")), true);
    return true;
}

bool MediaFrameRuntime::addWebImageFrame(const QString &url, const QRectF &area, const QVariant &position)
{
    if (busy()) return false;
    const auto link = httpsUrl(url);
    if (!link.isValid() || link.isEmpty())
        return fail(tr("Use an HTTPS image address without credentials or a nonstandard port."));
    const auto anchor=position.canConvert<QPointF>()?std::optional<QPointF>(position.toPointF()):std::nullopt;
    const auto rect = placementRect(m_surface->extensionView(), area, QStringLiteral("web_image"), m_multimediaFrames.size(),anchor);
    if (rect.isEmpty()) return false;
    const auto result = object(canvas_media_frame_create("", payload(QVariantMap{
        {"kind", "web_image"}, {"url", link.toString(QUrl::FullyEncoded)}, {"rect", rect}}).constData()));
    if (!result.value("ok").toBool())
        return fail(result.value("error").toString(tr("Could not place the image link.")));
    changed();
    return true;
}

QString MediaFrameRuntime::clipboardFileKind(const QString &mime)const {
    if(mime=="application/pdf")return QStringLiteral("pdf");
    if(mime.startsWith("image/")&&QImageReader::supportedMimeTypes().contains(mime.toLatin1()))
        return QStringLiteral("image");
    if(!extensionForMime(mime).isEmpty())return QStringLiteral("media");
    return {};
}

QString MediaFrameRuntime::clipboardLinkKind(const QString &text) const
{
    if (text.isEmpty() || text.size() > 4096 ||
        std::any_of(text.begin(), text.end(), [](QChar c) {
            return c.isSpace() || c.category() == QChar::Other_Control;
        })) return {};
    if (!youtubeId(text).isEmpty()) return QStringLiteral("youtube");
    return directRasterLink(httpsUrl(text)) ? QStringLiteral("web_image") : QString{};
}

bool MediaFrameRuntime::placeImageFile(const QUrl &url,const QVariant &position)
{
    if (busy()) return false;
    std::optional<QPointF> anchor;
    if (position.canConvert<QPointF>()) anchor=position.toPointF();
    return m_surface->importFileAt(QStringLiteral("phenix.media.import"),url,anchor);
}

bool MediaFrameRuntime::pasteClipboardImageAt(const QPointF &scenePosition,const QString &imageKey,const QUrl &uri)
{
    if (busy()) return false;
    const auto local = m_surface->mapFromScene(scenePosition);
    if (!std::isfinite(local.x()) || !std::isfinite(local.y()) || !m_surface->contains(local)) return false;
    const auto importer = QStringLiteral("phenix.media.import");
    if (uri.scheme() == QStringLiteral("content") && uri.isValid() && !uri.authority().isEmpty())
        return m_surface->importFileAt(importer,uri,local);
    const auto image = ClipboardSnapshot::takeImage(imageKey);
    if (image.isNull() || image.sizeInBytes() > 64 * 1024 * 1024)
        return fail(tr("The clipboard image is empty or too large."));
    QTemporaryDir scratch;
    if (!scratch.isValid()) return fail(tr("Cannot create a workspace for the clipboard image."));
    const auto path = scratch.filePath(QStringLiteral("clipboard.png"));
    if (!image.save(path,"PNG")) return fail(tr("Cannot stage the clipboard image."));
    return m_surface->importFileAt(importer,QUrl::fromLocalFile(path),local);
}

bool MediaFrameRuntime::pasteMediaLinkAt(const QPointF &scenePosition, const QString &text)
{
    if (busy()) return false;
    const auto local = m_surface->mapFromScene(scenePosition);
    if (!std::isfinite(local.x()) || !std::isfinite(local.y()) || !m_surface->contains(local)) return false;
    const auto kind = clipboardLinkKind(text);
    if (kind.isEmpty())
        return fail(tr("Copy one HTTPS YouTube or direct image link, then try again."));
    const auto id = youtubeId(text);
    const auto link = id.isEmpty() ? httpsUrl(text) : QUrl{};
    const auto rect = placementRect(m_surface->extensionView(), m_surface->boundingRect(), kind, 0, local);
    if (rect.isEmpty()) return false;
    QVariantMap request{{"kind", kind}, {"rect", rect}};
    if (id.isEmpty()) request["url"] = link.toString(QUrl::FullyEncoded);
    else request["video_id"] = id;
    const auto result = object(canvas_media_frame_create("", payload(request).constData()));
    if (!result.value("ok").toBool())
        return fail(result.value("error").toString(tr("Could not paste this media link.")));
    changed();
    const auto placement = idText(result.value("id"));
    if (id.isEmpty()) requestWebMediaFrame(placement, true);
    else requestYouTubePreview(placement, true);
    return true;
}

void MediaFrameRuntime::requestVideoPoster(const QString &id)
{
#ifdef CANVAS_VIDEO_POSTER
    const auto frame = multimediaFrame(id);
    const auto context = pdfContextKey();
    if (frame.value("kind").toString() != QStringLiteral("video") || context.isEmpty()) return;
    const auto source = frame.value("source").toString();
    if (source.isEmpty()) return;
    const auto key = context + '/' + source;
    if (const auto *cached = m_videoPosterCache.object(key)) {
        const auto path = cached->filePath(QStringLiteral("poster.png"));
        if (cached->isValid() && QFile::exists(path)) emit videoPosterReady(id,QUrl::fromLocalFile(path));
        return; // A cached failed decode also avoids repeated attempts while scrolling.
    }
    const auto job = qMakePair(context,source);
    if (m_videoPosterActive == key || m_videoPosterQueue.contains(job)) return;
    if (m_videoPosterQueue.size() >= 128) return;
    m_videoPosterQueue.append(job);
    pumpVideoPosters();
#else
    Q_UNUSED(id);
#endif
}

void MediaFrameRuntime::pumpVideoPosters()
{
#ifdef CANVAS_VIDEO_POSTER
    if (!m_videoPosterActive.isEmpty()) return;
    while (!m_videoPosterQueue.isEmpty()) {
        const auto job = m_videoPosterQueue.takeFirst();
        if (job.first != pdfContextKey()) continue;
        const auto it = std::find_if(m_multimediaFrames.cbegin(),m_multimediaFrames.cend(),[&](const auto &item){
            const auto frame = item.toMap();
            return frame.value("kind").toString() == QStringLiteral("video") && frame.value("source").toString() == job.second;
        });
        if (it == m_multimediaFrames.cend()) continue;
        const auto extension = extensionForMime(it->toMap().value("mime").toString());
        bool valid = false;
        const auto asset = job.second.toULongLong(&valid);
        if (!valid || !asset || extension.isEmpty()) continue;
        m_videoPosterActive = job.first + '/' + job.second;
        m_pdfWorkers.setMaxThreadCount(2);
        const QPointer<MediaFrameRuntime> self(this);
        m_pdfWorkers.start([self,job,asset,extension]{
            const auto stage = std::make_shared<QTemporaryDir>();
            const auto path = stage->filePath(QStringLiteral("preview.") + extension);
            const auto size = canvas_asset_len(asset);
            bool ready = false;
            if (stage->isValid() && size > 0 && size <= size_t(mediaLimit)) {
                QByteArray bytes(qsizetype(size),Qt::Uninitialized);
                if (canvas_asset_copy(asset,reinterpret_cast<uint8_t *>(bytes.data()),size)) {
                    // Verify the contents before automatic decoding. Do not
                    // let a mislabeled playlist launch URL resolution.
                    const auto mime = QMimeDatabase().mimeTypeForData(bytes).name();
                    if (mime.startsWith(QStringLiteral("video/")) && !extensionForMime(mime).isEmpty()) {
                        QSaveFile file(path);
                        ready = file.open(QIODevice::WriteOnly) && file.write(bytes) == bytes.size() && file.commit();
                    }
                }
            }
            if (!self) return;
            QMetaObject::invokeMethod(self,[self,job,stage,path,ready]{
                if (!self) return;
                if (!ready || self->pdfContextKey() != job.first) {
                    self->completeVideoPoster(job.first,job.second,{});
                    return;
                }
                new CanvasVideoPoster(QUrl::fromLocalFile(path),self,[self,job,stage](QImage image){
                    if (self) self->completeVideoPoster(job.first,job.second,image);
                });
            },Qt::QueuedConnection);
        });
        return;
    }
#endif
}

void MediaFrameRuntime::completeVideoPoster(const QString &context,const QString &source,const QImage &image)
{
#ifdef CANVAS_VIDEO_POSTER
    m_videoPosterActive.clear();
    if (pdfContextKey() == context) {
        auto cache = std::make_unique<QTemporaryDir>();
        const auto path = cache->filePath(QStringLiteral("poster.png"));
        const bool stored = !image.isNull() && cache->isValid() && image.save(path,"PNG");
        m_videoPosterCache.insert(context + '/' + source,cache.release());
        if (stored) {
            for (const auto &entry : m_multimediaFrames) {
                const auto frame = entry.toMap();
                if (frame.value("kind").toString() == QStringLiteral("video") && frame.value("source").toString() == source)
                    emit videoPosterReady(frame.value("id").toString(),QUrl::fromLocalFile(path));
            }
        }
    }
    pumpVideoPosters();
#else
    Q_UNUSED(context);
    Q_UNUSED(source);
    Q_UNUSED(image);
#endif
}

void MediaFrameRuntime::requestMultimediaPlayback(const QString &id)
{
    const auto frame = multimediaFrame(id);
    const auto kind = frame.value("kind").toString();
    const auto source = frame.value("source").toString();
    const auto context = pdfContextKey();
    const auto extension = extensionForMime(frame.value("mime").toString());
    bool valid = false;
    const auto asset = source.toULongLong(&valid);
    if ((kind != QStringLiteral("audio") && kind != QStringLiteral("video")) || !valid || !asset || extension.isEmpty()) {
        emit multimediaPlaybackReady(id, {}, tr("This media cannot be played here."));
        return;
    }
    const auto fileName = QStringLiteral("media.") + extension;
    if (const auto stage = m_multimediaPlayback.value(id)) {
        emit multimediaPlaybackReady(id, QUrl::fromLocalFile(stage->filePath(fileName)), {});
        return;
    }
    const auto pendingKey = context + '/' + id;
    if (m_multimediaPendingPlayback.contains(pendingKey)) {
        m_multimediaCanceledPlayback.remove(pendingKey);
        return;
    }
    if (m_multimediaPendingPlayback.size() + m_multimediaPlayback.size() >= playbackSlots) {
        emit multimediaPlaybackReady(id, {}, tr("Only two clips can be open at once. Close one to play this clip."));
        return;
    }
    m_multimediaPendingPlayback.insert(pendingKey);
    m_pdfWorkers.setMaxThreadCount(2);
    QPointer<MediaFrameRuntime> self(this);
    m_pdfWorkers.start([self, id, context, pendingKey, source, asset, fileName] {
        auto stage = std::make_shared<QTemporaryDir>();
        auto path = stage->filePath(fileName);
        QString error;
        const auto size = canvas_asset_len(asset);
        if (!size || size > size_t(mediaLimit))
            error = tr("The attached media is unavailable or too large.");
        else if (!stage->isValid())
            error = tr("Cannot prepare the media for playback.");
        else {
            QByteArray bytes(qsizetype(size), Qt::Uninitialized);
            QSaveFile file(path);
            if (!canvas_asset_copy(asset, reinterpret_cast<uint8_t *>(bytes.data()), size)
                || !file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit())
                error = tr("Cannot prepare the media for playback.");
        }
        if (!self) return;
        QMetaObject::invokeMethod(self, [self, id, context, pendingKey, source, fileName, stage, error] {
            if (!self) return;
            self->m_multimediaPendingPlayback.remove(pendingKey);
            if (self->m_multimediaCanceledPlayback.remove(pendingKey)) return;
            if (self->pdfContextKey() != context || self->multimediaFrame(id).value("source").toString() != source) return;
            if (error.isEmpty()) self->m_multimediaPlayback.insert(id, stage);
            emit self->multimediaPlaybackReady(id, error.isEmpty() ? QUrl::fromLocalFile(stage->filePath(fileName)) : QUrl{}, error);
        }, Qt::QueuedConnection);
    });
}

void MediaFrameRuntime::releaseMultimediaPlayback(const QString &id)
{
    const auto pendingKey = pdfContextKey() + '/' + id;
    if (m_multimediaPendingPlayback.contains(pendingKey))
        m_multimediaCanceledPlayback.insert(pendingKey);
    m_multimediaPlayback.remove(id);
}

bool MediaFrameRuntime::openMultimediaExternal(const QString &id)
{
    const auto frame = multimediaFrame(id);
    const auto video = frame.value("video_id").toString();
    if (frame.value("kind").toString() != QStringLiteral("youtube") || !validVideoId(video)) return false;
    const QUrl url(QStringLiteral("https://www.youtube.com/watch?v=") + video);
    if (!QDesktopServices::openUrl(url)) return fail(tr("Could not open YouTube."));
    return true;
}
