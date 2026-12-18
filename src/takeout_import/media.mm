// Reads embedded observations and renders thumbnails. Built without ARC, so
// owned objects are released explicitly.
#import <AVFoundation/AVFoundation.h>
#import <Foundation/Foundation.h>
#import <ImageIO/ImageIO.h>

#include <QBuffer>
#include <QImage>
#include <QImageWriter>

#include <algorithm>
#include <cmath>
#include <cstring>
#include <memory>
#include <type_traits>

namespace {

template <typename T>
using Ref = std::unique_ptr<std::remove_pointer_t<T>, decltype(&CFRelease)>;

template <typename T>
Ref<T> own(T value) {
    return {value, CFRelease};
}

constexpr int usable = 0;
constexpr int unsupported = 1;
constexpr int too_large = 2;

NSString* text(NSDictionary* values, CFStringRef key) {
    id value = values[(NSString*)key];
    // IPTC captions can be lists.
    if ([value isKindOfClass:[NSArray class]]) {
        value = [value firstObject];
    }
    return [value isKindOfClass:[NSString class]] ? value : nil;
}

NSNumber* number(NSDictionary* values, CFStringRef key) {
    id value = values[(NSString*)key];
    return [value isKindOfClass:[NSNumber class]] ? value : nil;
}

NSDictionary* section(NSDictionary* values, CFStringRef key) {
    id value = values[(NSString*)key];
    return [value isKindOfClass:[NSDictionary class]] ? value : @{};
}

void capture_metadata(NSDictionary* values, NSMutableDictionary* found) {
    NSDictionary* exif = section(values, kCGImagePropertyExifDictionary);
    found[@"time"] = text(exif, kCGImagePropertyExifDateTimeOriginal);
    found[@"fraction"] = text(exif, kCGImagePropertyExifSubsecTimeOriginal);
    found[@"offset"] = text(exif, kCGImagePropertyExifOffsetTimeOriginal);
}

void camera_metadata(NSDictionary* values, NSMutableDictionary* found) {
    NSDictionary* gps = section(values, kCGImagePropertyGPSDictionary);
    NSNumber* latitude = number(gps, kCGImagePropertyGPSLatitude);
    NSNumber* longitude = number(gps, kCGImagePropertyGPSLongitude);
    if (latitude && longitude && std::isfinite(latitude.doubleValue)
        && std::isfinite(longitude.doubleValue)) {
        const bool south = [text(gps, kCGImagePropertyGPSLatitudeRef) isEqualToString:@"S"];
        const bool west = [text(gps, kCGImagePropertyGPSLongitudeRef) isEqualToString:@"W"];
        found[@"latitude"] = @(latitude.doubleValue * (south ? -1 : 1));
        found[@"longitude"] = @(longitude.doubleValue * (west ? -1 : 1));
        NSNumber* accuracy = number(gps, kCGImagePropertyGPSHPositioningError);
        if (accuracy && std::isfinite(accuracy.doubleValue) && accuracy.doubleValue >= 0.0) {
            found[@"gps_accuracy"] = accuracy;
        }
        NSNumber* altitude = number(gps, kCGImagePropertyGPSAltitude);
        if (altitude && std::isfinite(altitude.doubleValue)) {
            const bool below = number(gps, kCGImagePropertyGPSAltitudeRef).intValue == 1;
            found[@"altitude"] = @(altitude.doubleValue * (below ? -1 : 1));
        }
    }
}

// These values are shared with PhotoFormat in media.rs.
enum PhotoFormat : uint8_t { webp = 1, png = 2, jpeg = 4 };

NSData* encode_webp(CGContextRef context, size_t width, size_t height) {
    const QImage pixels(static_cast<const uchar*>(CGBitmapContextGetData(context)),
        static_cast<int>(width), static_cast<int>(height),
        CGBitmapContextGetBytesPerRow(context), QImage::Format_RGBX8888);
    QBuffer buffer;
    if (!buffer.open(QIODevice::WriteOnly)) {
        return nil;
    }
    QImageWriter writer(&buffer, "webp");
    writer.setQuality(90);
    if (!writer.write(pixels)) {
        return nil;
    }
    return [NSData dataWithBytes:buffer.data().constData() length:buffer.data().size()];
}

// Preserve PNG transparency and composite formats that need opaque pixels over white.
NSData* encode(CGImageRef image, PhotoFormat format = jpeg) {
    const size_t width = CGImageGetWidth(image);
    const size_t height = CGImageGetHeight(image);
    auto space = own(CGColorSpaceCreateWithName(kCGColorSpaceSRGB));
    const auto alpha = format == png ? kCGImageAlphaPremultipliedLast : kCGImageAlphaNoneSkipLast;
    auto context = own(CGBitmapContextCreate(nullptr, width, height, 8, 0, space.get(),
        static_cast<uint32_t>(alpha) | kCGBitmapByteOrder32Big));
    if (!context) {
        return nil;
    }
    const CGRect area = CGRectMake(0, 0, width, height);
    if (format != png) {
        CGContextSetRGBFillColor(context.get(), 1, 1, 1, 1);
        CGContextFillRect(context.get(), area);
    }
    CGContextDrawImage(context.get(), area, image);
    if (format == webp) {
        return encode_webp(context.get(), width, height);
    }
    auto drawn = own(CGBitmapContextCreateImage(context.get()));
    NSMutableData* data = [NSMutableData data];
    auto destination = own(CGImageDestinationCreateWithData(
        (CFMutableDataRef)data, format == png ? CFSTR("public.png") : CFSTR("public.jpeg"), 1, nullptr));
    if (!drawn || !destination) {
        return nil;
    }
    CGImageDestinationAddImage(destination.get(), drawn.get(),
        format == png ? nullptr : (CFDictionaryRef)@{(NSString*)kCGImageDestinationLossyCompressionQuality : @0.8});
    return CGImageDestinationFinalize(destination.get()) ? data : nil;
}

int read_image(NSURL* url, uint64_t max_pixels, size_t max_frames, int side,
    NSMutableDictionary* found, NSData** thumbnail) {
    auto source = own(CGImageSourceCreateWithURL((CFURLRef)url,
        (CFDictionaryRef)@{(NSString*)kCGImageSourceShouldCache : @NO}));
    if (!source || !CGImageSourceGetType(source.get())) {
        return unsupported;
    }
    const size_t primary = CGImageSourceGetPrimaryImageIndex(source.get());
    auto copied = own(CGImageSourceCopyPropertiesAtIndex(source.get(), primary, nullptr));
    NSDictionary* values = (NSDictionary*)copied.get();
    const uint64_t width = number(values, kCGImagePropertyPixelWidth).unsignedLongLongValue;
    const uint64_t height = number(values, kCGImagePropertyPixelHeight).unsignedLongLongValue;
    if (!width || !height) {
        return unsupported;
    }
    if (width > max_pixels / height || CGImageSourceGetCount(source.get()) > max_frames) {
        return too_large;
    }
    const int orientation = number(values, kCGImagePropertyOrientation).intValue;
    const bool turned = orientation >= 5 && orientation <= 8;
    found[@"format"] = (NSString*)CGImageSourceGetType(source.get());
    found[@"width"] = @(turned ? height : width);
    found[@"height"] = @(turned ? width : height);

    capture_metadata(values, found);
    found[@"caption"] = text(section(values, kCGImagePropertyIPTCDictionary),
                            kCGImagePropertyIPTCCaptionAbstract)
        ?: text(section(values, kCGImagePropertyTIFFDictionary),
            kCGImagePropertyTIFFImageDescription);
    camera_metadata(values, found);

    auto small = own(CGImageSourceCreateThumbnailAtIndex(source.get(), primary,
        (CFDictionaryRef) @{
            (NSString*)kCGImageSourceCreateThumbnailFromImageAlways : @YES,
            (NSString*)kCGImageSourceCreateThumbnailWithTransform : @YES,
            (NSString*)kCGImageSourceThumbnailMaxPixelSize : @(side),
        }));
    // shortcut: Image I/O reports a truncated image as complete, so its
    // thumbnail can be partly gray. Use another decoder if that matters.
    if (small) {
        *thumbnail = encode(small.get());
    }
    return usable;
}

// Runs an asynchronous AVFoundation request with a deadline.
bool finished(dispatch_semaphore_t done) {
    return dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 30 * NSEC_PER_SEC)) == 0;
}

int read_video(NSURL* url, uint64_t max_pixels, double max_seconds, int side,
    NSMutableDictionary* found, NSData** thumbnail) {
    AVURLAsset* asset = [AVURLAsset
        URLAssetWithURL:url
                options:@{
                    AVURLAssetReferenceRestrictionsKey : @(AVAssetReferenceRestrictionForbidAll),
                }];
    NSArray* keys = @[ @"tracks", @"duration", @"metadata" ];
    dispatch_semaphore_t loaded = dispatch_semaphore_create(0);
    [asset loadValuesAsynchronouslyForKeys:keys
                         completionHandler:^{
                             dispatch_semaphore_signal(loaded);
                         }];
    const bool ready = finished(loaded);
    if (!ready) {
        [asset cancelLoading];
    }
    dispatch_release(loaded);
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    if (!ready || [asset statusOfValueForKey:@"tracks" error:nil] != AVKeyValueStatusLoaded
        || [asset statusOfValueForKey:@"duration" error:nil] != AVKeyValueStatusLoaded) {
        return unsupported;
    }
    AVAssetTrack* track = [asset tracksWithMediaType:AVMediaTypeVideo].firstObject;
    const double seconds = CMTimeGetSeconds(asset.duration);
    NSArray<AVMetadataItem*>* metadata =
        [asset statusOfValueForKey:@"metadata" error:nil] == AVKeyValueStatusLoaded
        ? asset.metadata
        : @[];
    if (!track || !std::isfinite(seconds) || seconds < 0) {
        return unsupported;
    }
    const CGSize natural = track.naturalSize;
    const CGRect shown = CGRectApplyAffineTransform(
        CGRectMake(0, 0, natural.width, natural.height), track.preferredTransform);
    const double width = std::abs(shown.size.width);
    const double height = std::abs(shown.size.height);
    if (!(width >= 1) || !(height >= 1)) {
        return unsupported;
    }
    if (width * height > static_cast<double>(max_pixels) || seconds > max_seconds) {
        return too_large;
    }
    found[@"width"] = @(std::llround(width));
    found[@"height"] = @(std::llround(height));
    found[@"duration_ms"] = @(std::llround(seconds * 1000));
    for (AVMetadataItem* item in metadata) {
        NSString* value = item.stringValue;
        if ([item.identifier isEqualToString:AVMetadataIdentifierQuickTimeMetadataCreationDate]) {
            found[@"quicktime_time"] = value;
        } else if ([item.identifier
                       isEqualToString:AVMetadataIdentifierQuickTimeMetadataLocationISO6709]) {
            found[@"iso6709"] = value;
        } else if ([item.identifier
                       isEqualToString:AVMetadataIdentifierQuickTimeMetadataDescription]) {
            found[@"caption"] = value;
        }
    }
#pragma clang diagnostic pop

    AVAssetImageGenerator* generator =
        [[[AVAssetImageGenerator alloc] initWithAsset:asset] autorelease];
    generator.appliesPreferredTrackTransform = YES;
    generator.maximumSize = CGSizeMake(side, side);
    generator.requestedTimeToleranceBefore = kCMTimeZero;
    // Accept the first frame that decodes within two seconds of the start.
    generator.requestedTimeToleranceAfter = CMTimeMake(2, 1);
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    __block CGImageRef frame = nullptr;
    __block CMTime shown_at = kCMTimeInvalid;
    [generator generateCGImageAsynchronouslyForTime:kCMTimeZero
                                  completionHandler:^(CGImageRef image, CMTime actual, NSError*) {
                                      if (image) {
                                          frame = CGImageRetain(image);
                                          shown_at = actual;
                                      }
                                      dispatch_semaphore_signal(done);
                                  }];
    if (!finished(done)) {
        [generator cancelAllCGImageGeneration];
        // Cancellation still calls the handler, so wait for it to settle.
        dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
    }
    dispatch_release(done);
    if (frame) {
        auto image = own(frame);
        if (CMTIME_IS_NUMERIC(shown_at)) {
            found[@"frame_ms"] = @(std::llround(CMTimeGetSeconds(shown_at) * 1000));
            *thumbnail = encode(image.get());
        }
    }
    return usable;
}

bool copy(NSData* data, uint8_t* output, size_t capacity, size_t* length) {
    if (!data || data.length > capacity) {
        return false;
    }
    std::memcpy(output, data.bytes, data.length);
    *length = data.length;
    return true;
}

} // namespace

extern "C" int takeout_read_media(const char* path, bool video, uint64_t max_pixels,
    size_t max_frames, double max_seconds, int side, uint8_t* json, size_t json_capacity,
    size_t* json_length, uint8_t* thumbnail, size_t thumbnail_capacity,
    size_t* thumbnail_length) {
    @autoreleasepool {
        @try {
            NSURL* url = [NSURL fileURLWithFileSystemRepresentation:path
                                                        isDirectory:NO
                                                      relativeToURL:nil];
            NSMutableDictionary* found = [NSMutableDictionary dictionary];
            NSData* rendered = nil;
            const int result = video
                ? read_video(url, max_pixels, max_seconds, side, found, &rendered)
                : read_image(url, max_pixels, max_frames, side, found, &rendered);
            if (result != usable) {
                return result;
            }
            NSData* encoded = [NSJSONSerialization dataWithJSONObject:found options:0 error:nil];
            if (!copy(encoded, json, json_capacity, json_length)) {
                return too_large;
            }
            copy(rendered, thumbnail, thumbnail_capacity, thumbnail_length);
            return usable;
        } @catch (NSException*) {
            return unsupported;
        }
    }
}

extern "C" bool takeout_compose(const uint8_t* text, size_t length, uint8_t* output,
    size_t capacity, size_t* output_length) {
    @autoreleasepool {
        NSString* found = [[[NSString alloc] initWithBytes:text
                                                    length:length
                                                  encoding:NSUTF8StringEncoding] autorelease];
        NSData* composed = [found.precomposedStringWithCanonicalMapping
            dataUsingEncoding:NSUTF8StringEncoding];
        return copy(composed, output, capacity, output_length);
    }
}

// Prepare the verified primary still within the request budget.
extern "C" bool takeout_render_original(const char* path, uint8_t formats, bool allow_original,
    size_t max_side, size_t preserve_below, uint8_t* output_format, bool* reused_original,
    uint64_t max_pixels,
    uint8_t* output, size_t capacity, size_t resize_capacity, size_t* length,
    size_t* dimensions, uint8_t* metadata,
    size_t metadata_capacity, size_t* metadata_length) {
    @autoreleasepool {
        @try {
            NSURL* url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO
                                                      relativeToURL:nil];
            auto source = own(CGImageSourceCreateWithURL((CFURLRef)url,
                (CFDictionaryRef)@{(NSString*)kCGImageSourceShouldCache : @NO}));
            if (!source || !formats) {
                return false;
            }
            const size_t primary = CGImageSourceGetPrimaryImageIndex(source.get());
            auto copied = own(CGImageSourceCopyPropertiesAtIndex(source.get(), primary, nullptr));
            NSDictionary* values = (NSDictionary*)copied.get();
            const uint64_t width = number(values, kCGImagePropertyPixelWidth).unsignedLongLongValue;
            const uint64_t height = number(values, kCGImagePropertyPixelHeight).unsignedLongLongValue;
            if (!width || !height || width > max_pixels / height) {
                return false;
            }
            NSMutableDictionary* found = [NSMutableDictionary dictionary];
            capture_metadata(values, found);
            camera_metadata(values, found);
            NSString* type = (NSString*)CGImageSourceGetType(source.get());
            found[@"format"] = type;
            NSData* encoded = [NSJSONSerialization dataWithJSONObject:found options:0 error:nil];
            if (!copy(encoded, metadata, metadata_capacity, metadata_length)) {
                return false;
            }

            PhotoFormat original = static_cast<PhotoFormat>(0);
            if ([type isEqualToString:@"public.jpeg"]) {
                original = jpeg;
            } else if ([type isEqualToString:@"public.png"]) {
                original = png;
            } else if ([type isEqualToString:@"org.webmproject.webp"]) {
                original = webp;
            }
            const int orientation = number(values, kCGImagePropertyOrientation).intValue;
            const size_t longest = std::max(width, height);
            const bool keep_dimensions = longest < preserve_below;
            const size_t budget = keep_dimensions ? capacity : std::min(capacity, resize_capacity);
            const size_t initial_side = keep_dimensions ? longest : std::min(longest, max_side);
            NSNumber* file_size = nil;
            [url getResourceValue:&file_size forKey:NSURLFileSizeKey error:nil];
            if (allow_original && (formats & original) && longest == initial_side
                && file_size && file_size.unsignedLongLongValue <= budget && orientation <= 1
                && CGImageSourceGetCount(source.get()) == 1
                && CGImageSourceGetStatusAtIndex(source.get(), primary) == kCGImageStatusComplete
                && copy([NSData dataWithContentsOfURL:url], output, budget, length)) {
                *output_format = original;
                *reused_original = true;
                dimensions[0] = width;
                dimensions[1] = height;
                return true;
            }

            size_t side = initial_side;
            const bool turned = orientation >= 5 && orientation <= 8;
            while (side > 0) {
                @autoreleasepool {
                    auto image = own(CGImageSourceCreateThumbnailAtIndex(source.get(), primary,
                        (CFDictionaryRef)@{
                            (NSString*)kCGImageSourceCreateThumbnailFromImageAlways : @YES,
                            (NSString*)kCGImageSourceCreateThumbnailWithTransform : @YES,
                            (NSString*)kCGImageSourceThumbnailMaxPixelSize : @(side),
                        }));
                    if (!image || CGImageSourceGetStatusAtIndex(source.get(), primary) != kCGImageStatusComplete) {
                        return false;
                    }
                    const size_t rendered_width = CGImageGetWidth(image.get());
                    const size_t rendered_height = CGImageGetHeight(image.get());
                    if (keep_dimensions && (rendered_width != (turned ? height : width)
                        || rendered_height != (turned ? width : height))) {
                        return false;
                    }
                    uint8_t tried = 0;
                    for (PhotoFormat format : {original, webp, png, jpeg}) {
                        if (!(formats & format) || (tried & format)) {
                            continue;
                        }
                        tried |= format;
                        NSData* data = encode(image.get(), format);
                        if (!data) {
                            // A local encoder can be unavailable, for example without the WebP plugin.
                            formats &= ~format;
                            continue;
                        }
                        if (copy(data, output, budget, length)) {
                            *output_format = format;
                            *reused_original = false;
                            dimensions[0] = rendered_width;
                            dimensions[1] = rendered_height;
                            return true;
                        }
                        // Keep the preferred format whenever resizing is allowed.
                        if (!keep_dimensions) {
                            break;
                        }
                    }
                    if (keep_dimensions || !formats) {
                        return false;
                    }
                }
                side = side * 3 / 4;
            }
            return false;
        } @catch (NSException*) {
            return false;
        }
    }
}
