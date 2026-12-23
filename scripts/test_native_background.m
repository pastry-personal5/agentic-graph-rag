// Loaded only into the app that test_native.py starts, so a run neither takes
// focus from the person using the Mac nor depends on what they click.
//
// - Qt stops drawing and laying out a window that others cover, which leaves
//   stale screenshots and unloaded pages. Report every window as visible.
// - The app ignores commands while its window is inactive. Never activate the
//   app; tell its front window that it has the focus instead.
#import <AppKit/AppKit.h>
#import <objc/runtime.h>

static void replace(Class owner, SEL selector, id block) {
    method_setImplementation(class_getInstanceMethod(owner, selector), imp_implementationWithBlock(block));
}

__attribute__((constructor)) static void runInBackground(void) {
    replace(NSWindow.class, @selector(occlusionState), ^(NSWindow *window) { return NSWindowOcclusionStateVisible; });
    replace(NSWindow.class, @selector(resignKeyWindow), ^(NSWindow *window) {});
    // macOS brings a regular app forward when it launches, but not an accessory.
    // Qt's own switch to a regular app is turned off in test_native.py.
    BOOL (*setPolicy)(id, SEL, NSInteger) = (void *)method_getImplementation(
        class_getInstanceMethod(NSApplication.class, @selector(setActivationPolicy:)));
    replace(NSApplication.class, @selector(setActivationPolicy:), ^(NSApplication *app, NSInteger policy) {
        return setPolicy(app, @selector(setActivationPolicy:), NSApplicationActivationPolicyAccessory);
    });
    replace(NSApplication.class, @selector(activate), ^(NSApplication *app) {});
    replace(NSApplication.class, @selector(activateIgnoringOtherApps:), ^(NSApplication *app, BOOL ignore) {});
    [NSTimer scheduledTimerWithTimeInterval:0.1 repeats:YES block:^(NSTimer *timer) {
        if (NSApp.keyWindow)
            return;
        for (NSWindow *window in NSApp.orderedWindows)
            if (window.visible && window.title.length && window.canBecomeKeyWindow) {
                [window becomeKeyWindow];
                return;
            }
    }];
}
