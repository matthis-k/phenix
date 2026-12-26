#pragma once
#include <QStringList>
#include <QVariantMap>
#include <optional>

class QQmlApplicationEngine;
class SystemAppearance;

// `replacedSlots` stands in for what the plugins put in the shell's slots.
bool loadShell(QQmlApplicationEngine &engine, SystemAppearance &appearance,
               const std::optional<QVariantMap> &replacedSlots = std::nullopt);
#if defined(CANVAS_BUILD_VERIFICATION)
std::optional<int> runCanvasVerification(const QStringList &args, SystemAppearance &appearance);
#endif
