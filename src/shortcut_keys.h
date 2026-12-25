#pragma once

#include <QObject>
#include <QString>

namespace agr {
/// Offers every possible shortcut to `shell.handleKey` before any menu or
/// control sees it. Call on the main thread after the application starts.
void install_shortcut_keys(QObject* shell);
/// The binding that a key event records and matches, such as "Ctrl+Shift+F".
QString shortcut_binding(int key, int modifiers);
/// A binding in macOS notation.
QString shortcut_text(const QString& binding);
}
