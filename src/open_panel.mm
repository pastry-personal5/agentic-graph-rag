// The system open panel. Qt Quick has no dialog that accepts either a folder or
// several files. `one_folder` accepts a single folder only. Built without ARC. AppKit owns the panel.
#import <AppKit/AppKit.h>

#include <dispatch/dispatch.h>

extern "C" bool native_reduce_motion() {
    return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
}

// Call on the main thread. Reports each chosen path, or none after Cancel.
extern "C" void open_panel_choose(bool one_file, bool one_folder, const char* message, const char* prompt,
    void* context, void (*accept)(void*, const char*)) {
    dispatch_assert_queue(dispatch_get_main_queue());
    // Qt still delivers accessibility presses while the panel runs.
    if (NSApp.modalWindow) {
        return;
    }
    @autoreleasepool {
        NSOpenPanel* panel = [NSOpenPanel openPanel];
        panel.canChooseFiles = !one_folder;
        panel.canChooseDirectories = !one_file;
        panel.allowsMultipleSelection = !one_file && !one_folder;
        panel.resolvesAliases = YES;
        panel.message = [NSString stringWithUTF8String:message];
        panel.prompt = [NSString stringWithUTF8String:prompt];
        if ([panel runModal] != NSModalResponseOK) {
            return;
        }
        for (NSURL* url in panel.URLs) {
            if (url.fileURL) {
                accept(context, url.path.UTF8String);
            }
        }
    }
}
