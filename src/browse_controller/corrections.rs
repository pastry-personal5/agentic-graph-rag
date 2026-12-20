//! QML bridge for correction sheets. The Browse worker does the database I/O.

use super::{Action, ffi::BrowseController, json, new_id};
use crate::browse_worker::CorrectionAction;
use agr_domain::corrections::Change;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use serde_json::Value;
use std::pin::Pin;

impl BrowseController {
    pub(super) fn correction(&self) -> QString {
        QString::from(&self.correction_state.to_string())
    }

    pub(super) fn open_correction(self: Pin<&mut Self>, media: &QString) {
        self.begin_correction(CorrectionAction::Open(media.to_string()));
    }

    pub(super) fn save_correction(mut self: Pin<&mut Self>, input: &QString) {
        if self.correction_state["status"] == "saving" || self.library.is_empty() {
            return;
        }
        let input = input.to_string();
        let Ok(changes) = serde_json::from_str::<Vec<Change>>(&input) else {
            return self.set_correction(json!({"status":"invalid", "field":"changes"}));
        };
        let Some(snapshot) = self.correction_draft.as_ref() else {
            return;
        };
        let (media, revision) = (snapshot.media.clone(), snapshot.revision);
        if self.correction_request.0 != input {
            let Ok(key) = new_id() else {
                return self.set_correction(json!({"status":"unavailable"}));
            };
            self.as_mut().rust_mut().correction_request = (input, key);
        }
        let command = agr_domain::corrections::Command {
            key: self.correction_request.1.clone(),
            library: self.library.clone(),
            media,
            revision,
            changes,
        };
        self.begin_correction(CorrectionAction::Save(command));
    }

    pub(super) fn open_correction_merge(self: Pin<&mut Self>, job: &QString) {
        self.begin_correction(CorrectionAction::OpenMerge(job.to_string()));
    }

    pub(super) fn resolve_correction_merge(self: Pin<&mut Self>, selection: &QString) {
        let data = &self.correction_merge;
        let (Some(key), Some(stamp)) = (data["key"].as_str(), data["stamp"].as_str()) else {
            return;
        };
        let Ok(choices) = serde_json::from_str(&selection.to_string()) else {
            return;
        };
        let action = CorrectionAction::ResolveMerge {
            key: key.to_owned(),
            stamp: stamp.to_owned(),
            choices,
        };
        self.begin_correction(action);
    }

    pub(super) fn dismiss_correction(mut self: Pin<&mut Self>) {
        {
            let mut state = self.as_mut().rust_mut();
            state.correction_draft = None;
            state.correction_merge = Value::Null;
            state.correction_request = Default::default();
        }
        self.set_correction(json!({"status":"idle"}));
    }

    fn begin_correction(mut self: Pin<&mut Self>, action: CorrectionAction) {
        if self.library.is_empty() || self.correction_state["status"] == "saving" {
            return;
        }
        let loading = matches!(
            &action,
            CorrectionAction::Open(_) | CorrectionAction::OpenMerge(_)
        );
        if loading {
            let mut state = self.as_mut().rust_mut();
            state.correction_draft = None;
            state.correction_merge = Value::Null;
            state.correction_request = Default::default();
        }
        self.as_mut()
            .set_correction(json!({"status":if loading {"loading"} else {"saving"}}));
        self.enqueue(Action::Correction(action));
    }

    fn set_correction(mut self: Pin<&mut Self>, state: Value) {
        self.as_mut().rust_mut().correction_state = state;
        self.correction_changed();
    }

    pub(super) fn accept_correction(mut self: Pin<&mut Self>, result: Value) {
        if self.correction_state["status"] == "idle" {
            return;
        }
        if result["status"] == "ready" {
            self.as_mut().rust_mut().correction_draft =
                serde_json::from_value(result["snapshot"].clone()).ok();
        } else if result["status"] == "merge_ready" {
            self.as_mut().rust_mut().correction_merge = result["merge"].clone();
        }
        self.set_correction(result);
    }
}
