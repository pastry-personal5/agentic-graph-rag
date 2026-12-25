#include "shortcut_keys.h"

#include <QGuiApplication>
#include <QKeyEvent>
#include <QKeySequence>
#include <QPointer>

namespace {
constexpr auto kModifiers = Qt::ControlModifier | Qt::MetaModifier | Qt::AltModifier | Qt::ShiftModifier;

// One path for every shortcut. Menu items repeat while the keys are held, a
// disabled item swallows its keys, and QML's Shortcut misses Command keys with
// a Korean input source.
class ShortcutKeys final : public QObject {
public:
    explicit ShortcutKeys(QObject* shell) : QObject(qGuiApp), shell_(shell) {}

    bool eventFilter(QObject*, QEvent* event) override {
        if (!shell_ || (event->type() != QEvent::ShortcutOverride && event->type() != QEvent::KeyPress)) {
            return false;
        }
        auto* key = static_cast<QKeyEvent*>(event);
        const bool function = key->key() >= Qt::Key_F1 && key->key() <= Qt::Key_F35;
        if (!function && !(key->modifiers() & (Qt::ControlModifier | Qt::MetaModifier))) {
            return false;
        }
        // An accepted override keeps the menu out. The press that follows runs the action.
        const bool press = event->type() == QEvent::KeyPress;
        bool handled = false;
        QMetaObject::invokeMethod(shell_, "handleKey", Q_RETURN_ARG(bool, handled),
            Q_ARG(QString, agr::shortcut_binding(key->key(), key->modifiers().toInt())), Q_ARG(bool, press),
            Q_ARG(bool, key->isAutoRepeat()));
        if (handled) {
            event->accept();
        }
        return handled;
    }

private:
    QPointer<QObject> shell_;
};
}

namespace agr {
void install_shortcut_keys(QObject* shell) {
    qGuiApp->installEventFilter(new ShortcutKeys(shell));
}

QString shortcut_binding(int key, int modifiers) {
    if (key == Qt::Key_unknown || (key >= Qt::Key_Shift && key <= Qt::Key_ScrollLock)) {
        return {};
    }
    const auto held = Qt::KeyboardModifiers::fromInt(modifiers) & kModifiers;
    return QKeySequence(QKeyCombination(held, static_cast<Qt::Key>(key))).toString(QKeySequence::PortableText);
}

QString shortcut_text(const QString& binding) {
    return QKeySequence(binding, QKeySequence::PortableText).toString(QKeySequence::NativeText);
}
}
