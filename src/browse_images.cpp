#include "browse_images.h"
#include "agentic-graph-rag/src/browse_images.cxx.h"

#include <QBuffer>
#include <QCache>
#include <QImageReader>
#include <QMutex>
#include <QQuickImageProvider>

namespace {
constexpr qsizetype cacheBytes = 16 * 1024 * 1024;

QMutex cacheLock;
QCache<QString, QImage> cache(cacheBytes);
std::uint64_t activeEpoch = 0;

class BrowseImages final : public QQuickImageProvider {
public:
    BrowseImages() : QQuickImageProvider(Image, ForceAsynchronousImageLoading) {}

    QImage requestImage(const QString& id, QSize* size, const QSize& requested) override {
        const auto slash = id.indexOf(u'/');
        bool validEpoch = false;
        const auto epoch = id.first(qMax(qsizetype(0), slash)).toULongLong(&validEpoch);
        if (!validEpoch || !size)
            return {};
        const auto maxSide = agr::browse_thumbnail_max_side();
        const auto bounded = requested.isValid() ? requested.boundedTo({maxSide, maxSide})
                                                 : QSize(maxSide, maxSide);
        const auto key = id + u'/' + QString::number(bounded.width()) + u'x'
            + QString::number(bounded.height());
        const auto version = id.sliced(slash + 1).toUtf8();
        const rust::Str asset(version.constData(), version.size());
        {
            QMutexLocker lock(&cacheLock);
            if (epoch != activeEpoch || !agr::browse_thumbnail_registered(epoch, asset))
                return {};
            if (const auto* image = cache.object(key)) {
                *size = image->size();
                return *image;
            }
        }

        const auto bytes = agr::browse_thumbnail(epoch, asset);
        if (bytes.empty())
            return {};
        auto data = QByteArray::fromRawData(reinterpret_cast<const char*>(bytes.data()), bytes.size());
        QBuffer buffer(&data);
        buffer.open(QIODevice::ReadOnly);
        QImageReader reader(&buffer, "jpeg");
        const auto dimensions = reader.size();
        if (dimensions.isEmpty() || dimensions.width() > maxSide || dimensions.height() > maxSide)
            return {};
        if (!bounded.isEmpty() && (bounded.width() < dimensions.width() || bounded.height() < dimensions.height()))
            reader.setScaledSize(dimensions.scaled(bounded, Qt::KeepAspectRatio));
        const auto image = reader.read();
        if (image.isNull() || image.width() > maxSide || image.height() > maxSide)
            return {};

        QMutexLocker lock(&cacheLock);
        if (epoch != activeEpoch || !agr::browse_thumbnail_registered(epoch, asset))
            return {};
        cache.insert(key, new QImage(image), image.sizeInBytes());
        *size = image.size();
        return image;
    }
};
}

void agr::install_browse_images(QQmlApplicationEngine& engine) {
    engine.addImageProvider(QStringLiteral("browse"), new BrowseImages);
}

void agr::reset_browse_images(std::uint64_t epoch) {
    QMutexLocker lock(&cacheLock);
    activeEpoch = epoch;
    cache.clear();
}

// The Rust fixture exercises the normal provider without a window or a display.
extern "C" qsizetype browse_fixture_image_bytes(const char* id, int side) {
    BrowseImages provider;
    QSize size;
    return provider.requestImage(QString::fromUtf8(id), &size, QSize(side, side)).sizeInBytes();
}

extern "C" qsizetype browse_fixture_cache_cost() {
    QMutexLocker lock(&cacheLock);
    return cache.totalCost();
}
