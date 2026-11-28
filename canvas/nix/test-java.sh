#!/usr/bin/env bash
# The same platform-independent checks run locally and in CI.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
src=apps/android/java/dev/phenix/canvas
tests=apps/android/tests
javac --release 8 -d "$work" \
    "$src/InputBindings.java" "$tests/InputBindingsTest.java" \
    "$src/PreviewGeometry.java" "$tests/PreviewGeometryTest.java" \
    "$src/ImageSampling.java" "$tests/ImageSamplingTest.java" \
    "$tests/PreviewGeometryBench.java"
for test in InputBindingsTest PreviewGeometryTest ImageSamplingTest; do
    java -cp "$work" "dev.phenix.canvas.$test"
done
if [[ "${1:-}" == --bench ]]; then
    java -cp "$work" dev.phenix.canvas.PreviewGeometryBench
fi
