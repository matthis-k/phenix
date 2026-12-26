#pragma once
#include <QStringList>
#include <optional>

class SystemAppearance;

// Drive the real application from outside, for tests and for agents.
//
//   --control                read one JSON command per line from stdin, answer on stdout
//   --scenario FILE.json     run the steps of a scenario file and check what it expects
//   --window WIDTHxHEIGHT    logical window size (default 1280x800)
//   --artifacts DIRECTORY    where screenshots go (default: a temporary directory)
//
// Both modes execute the same commands. Input enters through the platform's
// window system interface, so it takes the path of a real pen, finger, mouse
// or keyboard. Every run uses temporary settings and notebooks; an existing
// notebook is only ever copied. Verification builds only: the shipped
// application has no such mode, and there is no network endpoint.
//
// The commands are documented in docs/scenarios.md.
std::optional<int> runCanvasControl(const QStringList &args, SystemAppearance &appearance);
