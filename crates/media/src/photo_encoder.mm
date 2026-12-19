#import <CoreML/CoreML.h>
#import <ImageIO/ImageIO.h>
#import <Foundation/Foundation.h>

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <type_traits>

#include <memory>
#include <vector>

namespace {
constexpr int side = 224;

template <typename T>
auto own(T value) {
    return std::unique_ptr<std::remove_pointer_t<T>, decltype(&CFRelease)>(value, CFRelease);
}

struct Encoder {
    MLModel* model;
    NSURL* compiled;
};

struct Sample {
    int start;
    std::vector<double> weights;
};

double cubic(double distance) {
    const double x = std::abs(distance);
    if (x < 1) return ((1.5 * x - 2.5) * x) * x + 1;
    if (x < 2) return ((-0.5 * x + 2.5) * x - 4) * x + 2;
    return 0;
}

// Compute only the centered output crop, with the same sample centers and
// downsampling support as the reference bicubic resize.
std::vector<Sample> central_samples(int source, int scaled) {
    const double step = static_cast<double>(source) / scaled;
    const double filter_scale = std::max(1.0, step);
    const double support = filter_scale * 2;
    const int crop = (scaled - side) / 2;
    std::vector<Sample> result;
    for (int index = 0; index < side; ++index) {
        const double center = (crop + index + 0.5) * step;
        int start = std::max(0, static_cast<int>(center - support + 0.5));
        int end = std::min(source, static_cast<int>(center + support + 0.5));
        Sample sample{start, {}};
        double total = 0;
        for (int input = start; input < end; ++input) {
            double weight = cubic((input + 0.5 - center) / filter_scale);
            sample.weights.push_back(weight);
            total += weight;
        }
        for (double& weight : sample.weights) weight /= total;
        result.push_back(std::move(sample));
    }
    return result;
}

uint8_t rounded_byte(double value) {
    return static_cast<uint8_t>(std::clamp(std::lround(value), 0L, 255L));
}

bool pixels(const uint8_t* bytes, size_t length, MLMultiArray* input) {
    auto data = own(CFDataCreateWithBytesNoCopy(nullptr, bytes, length, kCFAllocatorNull));
    if (!data) return false;
    auto source = own(CGImageSourceCreateWithData(data.get(), nullptr));
    if (!source || !CGImageSourceGetType(source.get())
        || !CFEqual(CGImageSourceGetType(source.get()), CFSTR("public.jpeg"))) return false;
    auto properties = own(CGImageSourceCopyPropertiesAtIndex(source.get(), 0, nullptr));
    NSDictionary* metadata = (NSDictionary*)properties.get();
    const int width = [metadata[(NSString*)kCGImagePropertyPixelWidth] intValue];
    const int height = [metadata[(NSString*)kCGImagePropertyPixelHeight] intValue];
    if (width <= 0 || height <= 0 || width > 512 || height > 512) return false;
    auto image = own(CGImageSourceCreateImageAtIndex(source.get(), 0, nullptr));
    auto color = own(CGColorSpaceCreateWithName(kCGColorSpaceSRGB));
    if (!image || !color) return false;
    std::vector<uint8_t> rgb(width * height * 4);
    auto context = own(CGBitmapContextCreate(rgb.data(), width, height, 8, width * 4,
        color.get(), static_cast<CGBitmapInfo>(kCGImageAlphaNoneSkipLast) | kCGBitmapByteOrder32Big));
    if (!context) return false;
    CGContextDrawImage(context.get(), CGRectMake(0, 0, width, height), image.get());

    const double scale = 256.0 / std::min(width, height);
    const auto horizontal = central_samples(width, std::max(256, static_cast<int>(width * scale)));
    const auto vertical = central_samples(height, std::max(256, static_cast<int>(height * scale)));
    std::vector<uint8_t> intermediate(height * side * 3);
    for (int row = 0; row < height; ++row) {
        for (int x = 0; x < side; ++x) {
            const auto& sample = horizontal[x];
            for (int channel = 0; channel < 3; ++channel) {
                double value = 0;
                for (size_t k = 0; k < sample.weights.size(); ++k) {
                    value += sample.weights[k] * rgb[(row * width + sample.start + k) * 4 + channel];
                }
                intermediate[(row * side + x) * 3 + channel] = rounded_byte(value);
            }
        }
    }

    const float means[] = {0.485f, 0.456f, 0.406f};
    const float deviations[] = {0.229f, 0.224f, 0.225f};
    auto* tensor = static_cast<float*>(input.dataPointer);
    const auto strides = input.strides;
    const NSInteger channels = [strides[1] integerValue];
    const NSInteger rows = [strides[2] integerValue];
    const NSInteger columns = [strides[3] integerValue];
    for (int y = 0; y < side; ++y) {
        const auto& sample = vertical[y];
        for (int x = 0; x < side; ++x) {
            for (int channel = 0; channel < 3; ++channel) {
                double value = 0;
                for (size_t k = 0; k < sample.weights.size(); ++k) {
                    value += sample.weights[k] * intermediate[((sample.start + k) * side + x) * 3 + channel];
                }
                tensor[channel * channels + y * rows + x * columns] =
                    (rounded_byte(value) / 255.0f - means[channel]) / deviations[channel];
            }
        }
    }
    return true;
}
}

extern "C" void* agr_photo_encoder_open(const char* package) {
    @autoreleasepool {
        NSString* path = [[NSFileManager defaultManager]
            stringWithFileSystemRepresentation:package length:strlen(package)];
        if (!path) return nullptr;
        NSURL* compiled = [MLModel compileModelAtURL:[NSURL fileURLWithPath:path] error:nullptr];
        if (!compiled) return nullptr;
        MLModelConfiguration* configuration = [[[MLModelConfiguration alloc] init] autorelease];
        configuration.computeUnits = MLComputeUnitsCPUAndGPU;
        MLModel* model = [MLModel modelWithContentsOfURL:compiled configuration:configuration error:nullptr];
        if (!model) {
            [[NSFileManager defaultManager] removeItemAtURL:compiled error:nullptr];
            return nullptr;
        }
        return new Encoder{[model retain], [compiled retain]};
    }
}

extern "C" void agr_photo_encoder_close(void* handle) {
    @autoreleasepool {
        auto* encoder = static_cast<Encoder*>(handle);
        [encoder->model release];
        [[NSFileManager defaultManager] removeItemAtURL:encoder->compiled error:nullptr];
        [encoder->compiled release];
        delete encoder;
    }
}

extern "C" int agr_photo_encoder_run(void* handle, const uint8_t* jpeg, size_t length, float* output) {
    @autoreleasepool {
        auto* encoder = static_cast<Encoder*>(handle);
        MLMultiArray* input = [[[MLMultiArray alloc] initWithShape:@[@1, @3, @224, @224]
            dataType:MLMultiArrayDataTypeFloat32 error:nullptr] autorelease];
        if (!input) return 2;
        if (!pixels(jpeg, length, input)) return 1;
        auto* features = [[[MLDictionaryFeatureProvider alloc]
            initWithDictionary:@{@"pixels": [MLFeatureValue featureValueWithMultiArray:input]}
            error:nullptr] autorelease];
        if (!features) return 2;
        id<MLFeatureProvider> prediction = [encoder->model predictionFromFeatures:features error:nullptr];
        MLMultiArray* result = [prediction featureValueForName:@"embedding"].multiArrayValue;
        if (result.count != 384 || result.dataType != MLMultiArrayDataTypeFloat32) return 2;
        for (int index = 0; index < 384; ++index) {
            output[index] = [result[index] floatValue];
        }
        return 0;
    }
}
