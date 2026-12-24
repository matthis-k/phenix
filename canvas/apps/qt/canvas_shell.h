#pragma once
#include <QByteArray>
#include <QStringList>
#include <optional>

class QQmlApplicationEngine;
class SystemAppearance;

bool loadShell(QQmlApplicationEngine &engine, SystemAppearance &appearance,
               std::optional<QByteArray> explicitProfile = std::nullopt);
#if defined(CANVAS_BUILD_VERIFICATION)
std::optional<int> runCanvasVerification(const QStringList &args, SystemAppearance &appearance);
#endif
