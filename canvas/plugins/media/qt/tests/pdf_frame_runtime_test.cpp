#include "pdf_frame_runtime.h"

#include <QBuffer>
#include <QDebug>
#include <QGuiApplication>
#include <QImage>
#include <QPainter>
#include <QPdfWriter>

namespace {
bool ok(const QVariantMap &result)
{
    return result.value(QStringLiteral("ok")).toBool();
}

QByteArray fixture()
{
    QByteArray bytes;
    QBuffer device(&bytes);
    device.open(QIODevice::WriteOnly);
    {
        QPdfWriter writer(&device);
        writer.setResolution(72);
        writer.setTitle(QStringLiteral("Frame fixture"));
        QPainter painter(&writer);
        painter.setFont(QFont(QStringLiteral("DejaVu Sans"), 18));
        painter.drawText(50, 90, QStringLiteral("First page"));
        painter.drawText(50, 130, QStringLiteral("Needle token"));
        writer.newPage();
        painter.drawText(50, 90, QStringLiteral("Page TWO Needle"));
        writer.newPage();
        painter.drawText(50, 90, QStringLiteral("A third page"));
    }
    return bytes;
}

#define CHECK(condition) do { \
    if (!(condition)) { qCritical() << "PDF frame check failed:" << #condition; return 1; } \
} while (false)
} // namespace

int main(int argc, char **argv)
{
    QGuiApplication application(argc, argv);
    using namespace canvas_pdf_runtime;
    const auto bytes = fixture();

    const auto info = inspect(bytes);
    CHECK(ok(info) && info.value("page_count").toInt() == 3);
    CHECK(info.value("title").toString() == QStringLiteral("Frame fixture"));
    CHECK(supportsText() && info.value("text_supported").toBool());

    constexpr int pixelBudget = 150'000;
    const auto raster = render(bytes, 1, pixelBudget);
    const auto url = raster.value("image").toString();
    const auto prefix = QStringLiteral("data:image/png;base64,");
    CHECK(ok(raster) && url.startsWith(prefix));
    const auto image = QImage::fromData(QByteArray::fromBase64(url.mid(prefix.size()).toLatin1()), "PNG");
    CHECK(!image.isNull() && image.width() * image.height() <= pixelBudget);
    CHECK(image.size() == QSize(raster.value("width").toInt(), raster.value("height").toInt()));

    const auto found = search(bytes, 0, 2, QStringLiteral("needle"));
    const auto matches = found.value("matches").toList();
    CHECK(ok(found) && matches.size() == 2);
    CHECK(matches[0].toMap().value("page").toInt() == 0 && matches[1].toMap().value("page").toInt() == 1);
    CHECK(search(bytes, 1, 2, QStringLiteral("needle")).value("matches").toList().size() == 1);
    CHECK(matches[0].toMap().value("text").toString() == QStringLiteral("Needle"));
    const auto rects = matches[0].toMap().value("rects").toList();
    CHECK(rects.size() == 1);
    const auto rect = rects[0].toList();
    CHECK(rect.size() == 4);
    const double x = rect[0].toDouble(), y = rect[1].toDouble();
    const double w = rect[2].toDouble(), h = rect[3].toDouble();
    CHECK(x > 0 && y > 0 && w > 0 && h > 0 && x + w < 1 && y + h < 1);

    // Stay inside the first and final glyph, near the outside edges.
    const QPointF a(x + w * .06, y + h * .55), b(x + w * .98, y + h * .55);
    for (const auto &selection : {select(bytes, 0, a, b), select(bytes, 0, b, a)}) {
        CHECK(ok(selection) && selection.value("text").toString() == QStringLiteral("Needle"));
        CHECK(!selection.value("rects").toList().isEmpty());
    }

    CHECK(!ok(render(bytes, 5)));
    CHECK(!ok(search(bytes, 2, 1, QStringLiteral("needle"))));
    CHECK(!ok(search(bytes, 0, 2, QStringLiteral(" "))));
    CHECK(!ok(select(bytes, 0, QPointF(), QPointF(1.02, 1))));
    CHECK(!ok(inspect(QByteArrayLiteral("broken PDF"))));
    CHECK(!ok(inspect(QByteArray(33 * 1024 * 1024, 'x'))));
    return 0;
}
