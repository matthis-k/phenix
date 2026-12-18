#pragma once

// Keep the build fingerprint out of the compiler flags of every consumer.
// A new source revision only recompiles its own implementation unit.
namespace canvas_build {
const char *revision() noexcept;
}
