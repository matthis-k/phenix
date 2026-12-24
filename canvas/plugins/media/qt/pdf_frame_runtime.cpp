#include "pdf_frame_runtime.h"

#include <QBuffer>
#include <QImage>
#include <QPainter>
#include <algorithm>
#include <cmath>

#ifdef Q_OS_ANDROID
#include <QJniObject>
#include <QJsonDocument>
#include <QTemporaryDir>
#include <QFile>
#else
#include <QPdfDocument>
#endif

namespace canvas_pdf_runtime {
namespace {
constexpr qsizetype maxSourceBytes = 32 * 1024 * 1024;
constexpr int maxPages = 4096;
constexpr int maxSearchPages = 128;
constexpr int maxMatches = 256;
constexpr int maxRects = 512;
constexpr int maxSelectedText = 32 * 1024;
constexpr int maxRasterEdge = 2048;

QVariantMap fail(const QString &error)
{
    return {{QStringLiteral("ok"), false}, {QStringLiteral("error"), error}};
}

QVariantMap invalidSource()
{
    return fail(QStringLiteral("Choose a non-empty PDF no larger than 32 MiB."));
}

bool validSource(const QByteArray &bytes)
{
    return !bytes.isEmpty() && bytes.size() <= maxSourceBytes;
}

bool validPageSize(QSizeF size)
{
    return size.width() >= 1 && size.height() >= 1
        && size.width() <= 15000 && size.height() <= 15000;
}

QVariantMap rasterResult(const QByteArray &png, QSize raster, QSizeF page)
{
    if (png.isEmpty())
        return fail(QStringLiteral("Cannot encode this PDF page."));
    return {{QStringLiteral("ok"), true},
            {QStringLiteral("image"), QStringLiteral("data:image/png;base64,") + QString::fromLatin1(png.toBase64())},
            {QStringLiteral("width"), raster.width()},
            {QStringLiteral("height"), raster.height()},
            {QStringLiteral("point_width"), page.width()},
            {QStringLiteral("point_height"), page.height()}};
}

#ifdef Q_OS_ANDROID
QVariantMap androidCall(const QByteArray &bytes, int operation, int first, int last,
                        int budget, const QString &query = {}, QPointF start = {}, QPointF end = {})
{
    if (!validSource(bytes))
        return invalidSource();
    // The platform reader requires a seekable descriptor. The source and raster
    // are scoped to this call, in an app-owned directory and never referenced by a notebook.
    QTemporaryDir directory;
    if (!directory.isValid())
        return fail(QStringLiteral("Cannot open a temporary PDF workspace."));
    const auto source = directory.filePath(QStringLiteral("source.pdf"));
    const auto output = directory.filePath(QStringLiteral("page.png"));
    QFile file(source);
    if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.flush())
        return fail(QStringLiteral("Cannot stage the PDF."));
    file.close();

    const auto reply = QJniObject::callStaticObjectMethod("dev/phenix/canvas/qtpreview/PdfFrameReader", "run",
        "(Ljava/lang/String;Ljava/lang/String;IIIILjava/lang/String;FFFF)Ljava/lang/String;",
        QJniObject::fromString(source).object<jstring>(), QJniObject::fromString(output).object<jstring>(),
        jint(operation), jint(first), jint(last), jint(budget), QJniObject::fromString(query).object<jstring>(),
        jfloat(start.x()), jfloat(start.y()), jfloat(end.x()), jfloat(end.y()));
    auto result = QJsonDocument::fromJson(reply.toString().toUtf8()).toVariant().toMap();
    if (result.isEmpty())
        return fail(QStringLiteral("Cannot open or decode the PDF."));
    if (operation != 1 || !result.value(QStringLiteral("ok")).toBool())
        return result;
    QFile png(output);
    if (!png.open(QIODevice::ReadOnly) || png.size() > 20 * 1024 * 1024)
        return fail(QStringLiteral("Cannot open the rendered PDF page."));
    return rasterResult(png.readAll(),
        QSize(result.value(QStringLiteral("width")).toInt(), result.value(QStringLiteral("height")).toInt()),
        QSizeF(result.value(QStringLiteral("point_width")).toDouble(), result.value(QStringLiteral("point_height")).toDouble()));
}
#else
struct Reader {
    QBuffer source;
    QPdfDocument pdf;
    QVariantMap error;

    explicit Reader(const QByteArray &bytes)
    {
        if (!validSource(bytes)) {
            error = invalidSource();
            return;
        }
        source.setData(bytes);
        source.open(QIODevice::ReadOnly);
        pdf.load(&source);
        if (pdf.status() != QPdfDocument::Status::Ready)
            error = fail(pdf.error() == QPdfDocument::Error::IncorrectPassword
                ? QStringLiteral("Password-protected PDFs are not supported.")
                : QStringLiteral("Cannot open or decode the PDF."));
        else if (pdf.pageCount() < 1 || pdf.pageCount() > maxPages)
            error = fail(QStringLiteral("This PDF must contain between 1 and 4096 pages."));
    }

    bool hasPage(int page) const { return page >= 0 && page < pdf.pageCount(); }
};

QVariantList normalizedRects(const QPdfSelection &selection, QSizeF size)
{
    QVariantList result;
    if (!selection.isValid() || !validPageSize(size))
        return result;
    const QRectF page(QPointF(0, 0), size);
    // Qt emits one polygon per glyph. Coalesce only nearby, vertically
    // overlapping glyphs, so a word highlight is continuous without bridging
    // distinct lines or columns.
    QList<QRectF> runs;
    for (const auto &polygon : selection.bounds()) {
        const auto bounds = polygon.boundingRect().intersected(page);
        if (bounds.isEmpty())
            continue;
        if (!runs.isEmpty()) {
            auto &tail = runs.last();
            const auto height = std::min(tail.height(), bounds.height());
            const auto overlap = std::min(tail.bottom(), bounds.bottom()) - std::max(tail.top(), bounds.top());
            const auto gap = std::max(tail.left(), bounds.left()) - std::min(tail.right(), bounds.right());
            if (overlap >= height * 0.6 && gap <= height * 0.65) {
                tail = tail.united(bounds);
                continue;
            }
        }
        if (runs.size() == maxRects)
            break;
        runs.append(bounds);
    }
    for (const auto &bounds : runs)
        result.append(QVariant::fromValue(QVariantList{bounds.x() / size.width(), bounds.y() / size.height(),
                                     bounds.width() / size.width(), bounds.height() / size.height()}));
    return result;
}
#endif
} // namespace

bool supportsText()
{
#ifdef Q_OS_ANDROID
    return QJniObject::callStaticMethod<jboolean>("dev/phenix/canvas/qtpreview/PdfFrameReader", "supportsText", "()Z");
#else
    return true;
#endif
}

QVariantMap inspect(const QByteArray &bytes)
{
#ifdef Q_OS_ANDROID
    return androidCall(bytes, 0, 0, 0, 0);
#else
    Reader reader(bytes);
    if (!reader.error.isEmpty())
        return reader.error;
    return {{QStringLiteral("ok"), true}, {QStringLiteral("page_count"), reader.pdf.pageCount()},
            {QStringLiteral("title"), reader.pdf.metaData(QPdfDocument::MetaDataField::Title).toString().left(256)},
            {QStringLiteral("text_supported"), true}};
#endif
}

QVariantMap render(const QByteArray &bytes, int page, int maxPixels)
{
    const int budget = std::clamp(maxPixels, 1024, maxRasterEdge * maxRasterEdge);
#ifdef Q_OS_ANDROID
    return androidCall(bytes, 1, page, page, budget);
#else
    Reader reader(bytes);
    if (!reader.error.isEmpty())
        return reader.error;
    if (!reader.hasPage(page))
        return fail(QStringLiteral("That page is outside the PDF."));
    const auto size = reader.pdf.pagePointSize(page);
    if (!validPageSize(size))
        return fail(QStringLiteral("Unsupported PDF page dimensions."));
    const auto scale = std::min(std::min(budget, maxRasterEdge) / std::max(size.width(), size.height()),
                               std::sqrt(budget / (size.width() * size.height())));
    const QSize raster(std::max(1, int(size.width() * scale)), std::max(1, int(size.height() * scale)));
    const auto rendered = reader.pdf.render(page, raster);
    if (rendered.isNull())
        return fail(QStringLiteral("Cannot render this PDF page."));
    QImage paper(raster, QImage::Format_RGB32);
    if (paper.isNull())
        return fail(QStringLiteral("Cannot allocate the PDF page."));
    paper.fill(Qt::white);
    QPainter painter(&paper);
    painter.drawImage(0, 0, rendered);
    painter.end();
    QByteArray png;
    QBuffer output(&png);
    output.open(QIODevice::WriteOnly);
    if (!paper.save(&output, "PNG"))
        return fail(QStringLiteral("Cannot encode this PDF page."));
    return rasterResult(png, raster, size);
#endif
}

QVariantMap search(const QByteArray &bytes, int first, int last, const QString &query)
{
    const auto term = query.trimmed();
    if (first < 0 || last < first || last - first >= maxSearchPages || term.isEmpty() || term.size() > 128)
        return fail(QStringLiteral("Search requires a term of 1–128 characters and a range of up to 128 pages."));
#ifdef Q_OS_ANDROID
    return androidCall(bytes, 2, first, last, 0, term);
#else
    Reader reader(bytes);
    if (!reader.error.isEmpty())
        return reader.error;
    if (!reader.hasPage(last))
        return fail(QStringLiteral("The search range is outside the PDF."));
    QVariantList matches;
    for (int page = first; page <= last && matches.size() < maxMatches; ++page) {
        const auto size = reader.pdf.pagePointSize(page);
        if (!validPageSize(size))
            continue;
        const auto pageText = reader.pdf.getAllText(page).text();
        qsizetype offset = 0;
        while (offset < pageText.size() && matches.size() < maxMatches) {
            offset = pageText.indexOf(term, offset, Qt::CaseInsensitive);
            if (offset < 0)
                break;
            const auto selected = reader.pdf.getSelectionAtIndex(page, int(offset), int(term.size()));
            const auto rects = normalizedRects(selected, size);
            if (!rects.isEmpty())
                matches.append(QVariant::fromValue(QVariantMap{{QStringLiteral("page"), page},
                    {QStringLiteral("text"), selected.text()}, {QStringLiteral("rects"), rects}}));
            offset += term.size();
        }
    }
    return {{QStringLiteral("ok"), true}, {QStringLiteral("matches"), matches},
            {QStringLiteral("truncated"), matches.size() == maxMatches}};
#endif
}

QVariantMap select(const QByteArray &bytes, int page, QPointF start, QPointF end)
{
    const auto normalized = [](QPointF point) {
        return point.x() >= 0 && point.x() <= 1 && point.y() >= 0 && point.y() <= 1;
    };
    if (!normalized(start) || !normalized(end))
        return fail(QStringLiteral("Select text inside the PDF page."));
#ifdef Q_OS_ANDROID
    return androidCall(bytes, 3, page, page, 0, {}, start, end);
#else
    Reader reader(bytes);
    if (!reader.error.isEmpty())
        return reader.error;
    if (!reader.hasPage(page))
        return fail(QStringLiteral("That page is outside the PDF."));
    const auto size = reader.pdf.pagePointSize(page);
    if (!validPageSize(size))
        return fail(QStringLiteral("Unsupported PDF page dimensions."));
    const auto inPoints = [size](QPointF p) { return QPointF(p.x() * size.width(), p.y() * size.height()); };
    auto selected = reader.pdf.getSelection(page, inPoints(start), inPoints(end));
    if (start != end) {
        // Qt 6.8 normalizes reversed character indices but still uses the
        // original end point for end-glyph inclusion. The longer of otherwise
        // equivalent results preserves the far glyph when dragging backwards.
        auto reverse = reader.pdf.getSelection(page, inPoints(end), inPoints(start));
        if (reverse.isValid() && (!selected.isValid() || reverse.text().size() > selected.text().size()))
            selected = std::move(reverse);
    }
    return {{QStringLiteral("ok"), true},
            {QStringLiteral("text"), selected.isValid() ? selected.text().left(maxSelectedText) : QString()},
            {QStringLiteral("rects"), normalizedRects(selected, size)}};
#endif
}
} // namespace canvas_pdf_runtime
