//! Keyboard shortcuts for QML: the native key filter, and the registry and the
//! owner's changes as JSON.

use agr_domain::shortcuts::{
    ACTIONS, Action, Overrides, Problem, current, find, inactive, shares_name,
};
use cxx_qt_lib::QString;
use serde_json::{Map, Value, json};

#[cxx::bridge(namespace = "agr")]
mod ffi {
    unsafe extern "C++" {
        include!("shortcut_keys.h");
        include!("cxx-qt-lib/qstring.h");
        #[namespace = ""]
        type QString = cxx_qt_lib::QString;
        #[namespace = ""]
        type QObject = cxx_qt::QObject;
        /// `shell` is a live object on the main thread, and may be destroyed later.
        unsafe fn install_shortcut_keys(shell: *mut QObject);
        fn shortcut_binding(key: i32, modifiers: i32) -> QString;
        fn shortcut_text(binding: &QString) -> QString;
    }
}

pub use ffi::{install_shortcut_keys, shortcut_binding as binding};

fn text(binding: &str) -> String {
    ffi::shortcut_text(&QString::from(binding)).to_string()
}

/// A binding as the editor lists it.
pub fn shown(binding: &str) -> Value {
    json!({"binding": binding, "text": text(binding), "spoken": spoken(binding)})
}

/// The binding in words, for accessible names.
fn spoken(binding: &str) -> String {
    binding
        .replace("Ctrl+", "Command ")
        .replace("Meta+", "Control ")
        .replace("Alt+", "Option ")
        .replace("Shift+", "Shift ")
}

fn label(action: &Action) -> Value {
    json!({
        "name": action.name,
        "context": if shares_name(action) { action.context } else { "" },
    })
}

pub fn problem(binding: &str, problem: &Problem) -> Value {
    let (code, other) = match problem {
        Problem::Unsafe => ("unsafe", Value::Null),
        Problem::Reserved(kind) => (kind.code(), Value::Null),
        Problem::Repeated => ("repeated", Value::Null),
        Problem::Used(id) => ("used", find(id).map_or(Value::Null, label)),
    };
    json!({"code": code, "text": text(binding), "other": other})
}

/// Every action, and the actions each working binding can run. Actions that
/// share a binding never share a view, so at most one of them is available.
pub fn view(overrides: &Overrides) -> Value {
    let mut keys = Map::new();
    let actions: Vec<Value> = ACTIONS
        .iter()
        .map(|action| {
            let bindings: Vec<Value> = current(action, overrides)
                .iter()
                .map(|binding| {
                    let off = inactive(action, binding, overrides);
                    if off.is_none()
                        && let Some(ids) = keys
                            .entry(binding.clone())
                            .or_insert_with(|| json!([]))
                            .as_array_mut()
                    {
                        ids.push(action.id.into());
                    }
                    let mut entry = shown(binding);
                    entry["problem"] = off.map_or(Value::Null, |off| problem(binding, &off));
                    entry
                })
                .collect();
            let mut entry = label(action);
            entry["id"] = action.id.into();
            entry["explanation"] = action.explanation.into();
            entry["factory"] = action.factory.iter().map(|binding| text(binding)).collect();
            entry["custom"] = overrides.contains_key(action.id).into();
            entry["current"] = bindings.into();
            entry
        })
        .collect();
    json!({"actions": actions, "keys": keys})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn publishes_working_bindings_only() {
        let overrides = Overrides::from([
            ("open_browse".into(), vec!["Ctrl+F".into(), "Ctrl+C".into()]),
            ("start_import".into(), vec!["Ctrl+E".into()]),
            ("graph_expand".into(), vec!["Ctrl+E".into()]),
        ]);
        let view = view(&overrides);
        assert_eq!(view["keys"]["Ctrl+F"], json!(["open_browse"]));
        assert_eq!(
            view["keys"]["Ctrl+E"],
            json!(["graph_expand", "start_import"])
        );
        assert_eq!(view["keys"]["Ctrl+C"], Value::Null);
        let find = view["actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == "find_photos")
            .unwrap();
        assert_eq!(
            find["current"][0]["problem"]["other"]["name"],
            "Open Browse"
        );
        assert_eq!(find["current"][0]["text"], "⌘F");
        assert_eq!(find["current"][0]["spoken"], "Command F");
        assert_eq!(find["custom"], false);
    }

    #[test]
    fn records_one_form_for_each_key() {
        // Qt::Key_F and Qt::Key_Left with Shift, Control and the keypad flag.
        assert_eq!(binding(0x46, 0x0600_0000).to_string(), "Ctrl+Shift+F");
        assert_eq!(binding(0x0100_0012, 0x2400_0000).to_string(), "Ctrl+Left");
        assert_eq!(binding(0x0100_0021, 0x0400_0000).to_string(), "");
    }

    /// Each action needs a route in the main window or a button that names it.
    #[test]
    fn every_action_has_a_route() {
        let sources: String = fs::read_dir("qml")
            .unwrap()
            .filter_map(|entry| fs::read_to_string(entry.unwrap().path()).ok())
            .collect();
        for action in ACTIONS {
            let id = action.id;
            let quoted = format!("\"{id}\"");
            assert!(
                sources.lines().any(|line| line.contains(&quoted)
                    && (line.contains("actionId: ")
                        || line.contains("case ")
                        || line.contains("{id: ")
                        || line.contains("{action: "))),
                "{id} has no route"
            );
        }
    }
}
