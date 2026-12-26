// Qt stops drawing a window that is covered or minimized, and Google Photos
// then never settles on the next item. Built without ARC.
#include "keep_drawing.h"

#include <QGuiApplication>
#include <QWindow>

#import <AppKit/AppKit.h>
#import <objc/runtime.h>

namespace {
NSWindow* kept = nil;
id activity = nil;

template <typename Result, typename Answer>
void override_getter(Class owner, SEL selector, Answer answer) {
    Method method = class_getInstanceMethod(owner, selector);
    auto original = reinterpret_cast<Result (*)(id, SEL)>(method_getImplementation(method));
    IMP replacement = imp_implementationWithBlock(^Result(NSWindow* window) {
        const Result actual = original(window, selector);
        return window == kept ? answer(window, actual) : actual;
    });
    // Add to Qt's window class, so AppKit's own windows keep the inherited method.
    if (!class_addMethod(owner, selector, replacement, method_getTypeEncoding(method))) {
        method_setImplementation(method, replacement);
    }
}

// A click on the Dock icon restores a minimized window only if none is visible.
bool reopening() {
    return NSAppleEventManager.sharedAppleEventManager.currentAppleEvent.eventID == kAEReopenApplication;
}

void install(NSWindow* window) {
    static bool installed = false;
    if (installed) {
        return;
    }
    installed = true;
    Class owner = [window class];
    override_getter<NSWindowOcclusionState>(owner, @selector(occlusionState),
        [](NSWindow*, NSWindowOcclusionState actual) { return actual | NSWindowOcclusionStateVisible; });
    override_getter<BOOL>(owner, @selector(isVisible),
        [](NSWindow* window, BOOL actual) -> BOOL { return actual || (window.miniaturized && !reopening()); });
}
}

namespace agr {
void keep_drawing(QObject* object) {
    NSWindow* window = nil;
    auto* target = qobject_cast<QWindow*>(object);
    if (target && target->handle() && QGuiApplication::platformName() == QLatin1String("cocoa")) {
        window = reinterpret_cast<NSView*>(target->winId()).window;
    }
    if (window == kept) {
        return;
    }
    NSWindow* previous = kept;
    kept = [window retain];
    if (window) {
        install(window);
    }
    if (window && !activity) {
        // The Mac may still sleep when idle.
        activity = [[NSProcessInfo.processInfo beginActivityWithOptions:NSActivityUserInitiatedAllowingIdleSystemSleep
            reason:@"Updating the photo library"] retain];
    } else if (!window && activity) {
        [NSProcessInfo.processInfo endActivity:activity];
        [activity release];
        activity = nil;
    }
    // Qt reads the state again on this notification.
    for (NSWindow* changed : {previous, window}) {
        if (changed) {
            [NSNotificationCenter.defaultCenter postNotificationName:NSWindowDidChangeOcclusionStateNotification
                object:changed];
        }
    }
    [previous release];
}
}
