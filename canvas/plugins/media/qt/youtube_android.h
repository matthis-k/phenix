#pragma once

#include <QRectF>
#include <QString>

namespace canvas_youtube_android {
// The player accepts only a YouTube video ID. Rectangles are window-local
// logical pixels, fully visible and unrotated. Call close rather than clip.
bool show(const QString &videoId, const QRectF &windowRect, double devicePixelRatio);
bool reposition(const QRectF &windowRect, double devicePixelRatio);
// 0 closed, 1 loading, 2 visible (not playback), 3 unavailable.
int status();
void close();
}
