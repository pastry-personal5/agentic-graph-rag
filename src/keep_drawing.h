#pragma once

#include <QObject>

namespace agr {
/// Keeps `window` drawing while other windows cover it or it is minimized, and
/// keeps macOS from slowing the app down. A null `window` ends that. Call on
/// the main thread.
void keep_drawing(QObject* window);
}
