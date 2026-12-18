#include "youtube_android.h"

#ifdef Q_OS_ANDROID
#include <QCoreApplication>
#include <QJniObject>
#include <QRegularExpression>
#include <cmath>

namespace {
constexpr auto playerClass = "dev/phenix/canvas/qtpreview/YouTubePlayer";

QJniObject activity()
{
    if (!QNativeInterface::QAndroidApplication::isActivityContext()) return {};
    return QNativeInterface::QAndroidApplication::context();
}

QRect physicalRect(const QRectF &rect, double ratio)
{
    if (rect.width() < 200 || rect.height() < 200 || !std::isfinite(ratio) || ratio < 0.1 || ratio > 16)
        return {};
    const auto physical = QRectF(rect.x() * ratio, rect.y() * ratio, rect.width() * ratio, rect.height() * ratio);
    if (!std::isfinite(physical.x()) || !std::isfinite(physical.y()) || !std::isfinite(physical.width())
        || !std::isfinite(physical.height()) || physical.left() < 0 || physical.top() < 0
        || physical.right() > 32768 || physical.bottom() > 32768) return {};
    return physical.toAlignedRect();
}
}
#endif

namespace canvas_youtube_android {
bool show(const QString &videoId, const QRectF &windowRect, double devicePixelRatio)
{
#ifdef Q_OS_ANDROID
    static const QRegularExpression idPattern(QStringLiteral("\\A[A-Za-z0-9_-]{11}\\z"));
    const auto host = activity();
    const auto rect = physicalRect(windowRect, devicePixelRatio);
    if (!host.isValid() || rect.isEmpty() || !idPattern.match(videoId).hasMatch()) return false;
    QJniObject::callStaticMethod<void>(playerClass, "show", "(Landroid/app/Activity;Ljava/lang/String;IIII)V",
        host.object<jobject>(), QJniObject::fromString(videoId).object<jstring>(),
        jint(rect.x()), jint(rect.y()), jint(rect.width()), jint(rect.height()));
    return true;
#else
    Q_UNUSED(videoId);
    Q_UNUSED(windowRect);
    Q_UNUSED(devicePixelRatio);
    return false;
#endif
}

bool reposition(const QRectF &windowRect, double devicePixelRatio)
{
#ifdef Q_OS_ANDROID
    const auto host = activity();
    const auto rect = physicalRect(windowRect, devicePixelRatio);
    if (!host.isValid() || rect.isEmpty()) return false;
    QJniObject::callStaticMethod<void>(playerClass, "reposition", "(Landroid/app/Activity;IIII)V",
        host.object<jobject>(), jint(rect.x()), jint(rect.y()), jint(rect.width()), jint(rect.height()));
    return true;
#else
    Q_UNUSED(windowRect);
    Q_UNUSED(devicePixelRatio);
    return false;
#endif
}

int status()
{
#ifdef Q_OS_ANDROID
    return int(QJniObject::callStaticMethod<jint>(playerClass, "status", "()I"));
#else
    return 0;
#endif
}

void close()
{
#ifdef Q_OS_ANDROID
    // Do not require an Activity context at close: it can disappear as the
    // application goes to the background. Java owns the lifecycle too.
    QJniObject::callStaticMethod<void>(playerClass, "close", "()V");
#endif
}
}
