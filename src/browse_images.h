#pragma once

#include <QQmlApplicationEngine>
#include <cstdint>

namespace agr {
void install_browse_images(QQmlApplicationEngine& engine);
void reset_browse_images(std::uint64_t epoch);
}
