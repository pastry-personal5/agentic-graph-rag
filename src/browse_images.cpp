#include "browse_images.h"
#include "agr-desktop/src/browse_images.cxx.h"

#include <QBuffer>
#include <QCache>
#include <QColorSpace>
#include <QImageReader>
#include <QMutex>
#include <QQuickImageProvider>

namespace {
constexpr qsizetype cacheBytes = 16 * 1024 * 1024;

QMutex cacheLock;
QCache<QString, QImage> cache(cacheBytes);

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
            if (!agr::browse_thumbnail_registered(epoch, asset))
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
        if (!agr::browse_thumbnail_registered(epoch, asset))
            return {};
        cache.insert(key, new QImage(image), image.sizeInBytes());
        *size = image.size();
        return image;
    }
};

/// The full-size photo in Activity Details, which was already checked and
/// limited when it was rendered.
class ImportPhotos final : public QQuickImageProvider {
public:
    ImportPhotos() : QQuickImageProvider(Image, ForceAsynchronousImageLoading) {}

    QImage requestImage(const QString& id, QSize* size, const QSize&) override {
        bool valid = false;
        const auto bytes = agr::import_photo(id.toULongLong(&valid));
        if (!valid || !size || bytes.empty())
            return {};
        auto data = QByteArray::fromRawData(reinterpret_cast<const char*>(bytes.data()), bytes.size());
        QBuffer buffer(&data);
        buffer.open(QIODevice::ReadOnly);
        auto image = QImageReader(&buffer, "jpeg").read();
        // An original sent unchanged can have a wider color space.
        if (image.colorSpace().isValid() && image.colorSpace() != QColorSpace(QColorSpace::SRgb))
            image.convertToColorSpace(QColorSpace(QColorSpace::SRgb), QImage::Format_RGB32);
        *size = image.size();
        return image;
    }
};
}

void agr::install_browse_images(QQmlApplicationEngine& engine) {
    engine.addImageProvider(QStringLiteral("browse"), new BrowseImages);
    engine.addImageProvider(QStringLiteral("import"), new ImportPhotos);
}

void agr::clear_browse_images() {
    QMutexLocker lock(&cacheLock);
    cache.clear();
}

// The Rust fixture exercises the normal provider without a window or a display.
extern "C" qsizetype browse_fixture_image_bytes(const char* id, int side) {
    BrowseImages provider;
    QSize size;
    return provider.requestImage(QString::fromUtf8(id), &size, QSize(side, side)).sizeInBytes();
}

extern "C" int import_fixture_image_width(const char* id) {
    ImportPhotos provider;
    QSize size;
    return provider.requestImage(QString::fromUtf8(id), &size, {}).width();
}

extern "C" qsizetype browse_fixture_cache_cost() {
    QMutexLocker lock(&cacheLock);
    return cache.totalCost();
}
