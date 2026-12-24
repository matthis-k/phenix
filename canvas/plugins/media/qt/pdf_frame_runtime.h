#pragma once

#include <QByteArray>
#include <QPointF>
#include <QString>
#include <QVariantMap>

// Stateless PDF frame decoder. Calls may run in workers. Page indices and range
// endpoints are zero-based, inclusive; text bounds use normalized PDF page coordinates.
namespace canvas_pdf_runtime {
bool supportsText();
QVariantMap inspect(const QByteArray &bytes);
QVariantMap render(const QByteArray &bytes, int page, int maxPixels = 2'000'000);
QVariantMap search(const QByteArray &bytes, int first, int last, const QString &query);
QVariantMap select(const QByteArray &bytes, int page, QPointF start, QPointF end);
}
