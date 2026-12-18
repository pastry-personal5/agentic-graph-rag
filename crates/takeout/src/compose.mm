// Unicode composition for Takeout entry names, which some file systems decompose.
#import <Foundation/Foundation.h>

#include <cstring>

extern "C" bool takeout_compose(const uint8_t* text, size_t length, uint8_t* output,
    size_t capacity, size_t* output_length) {
    @autoreleasepool {
        NSString* found = [[[NSString alloc] initWithBytes:text
                                                    length:length
                                                  encoding:NSUTF8StringEncoding] autorelease];
        NSData* composed = [found.precomposedStringWithCanonicalMapping
            dataUsingEncoding:NSUTF8StringEncoding];
        if (!composed || composed.length > capacity) {
            return false;
        }
        std::memcpy(output, composed.bytes, composed.length);
        *output_length = composed.length;
        return true;
    }
}
