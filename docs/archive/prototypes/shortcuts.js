"use strict";

// Keep these action names, descriptions, and defaults aligned with ../ux-actions.md.
const appActions = [
  ["open_settings", "Open Settings", "Open or raise the Settings window.", ["Meta+Comma"]],
  ["find_photos", "Find photos", "Open Search in Find photos and focus the search field.", ["Meta+KeyF"]],
  ["ask_a_question", "Ask a question", "Open the Ask mode in Search.", []],
  ["open_browse", "Open Browse", "Open the library timeline.", []],
  ["open_graph", "Open Graph", "Open the graph destination.", []],
  ["open_import", "Open Import", "Open the Takeout import destination.", []],
  ["open_update_library", "Open Update library", "Open the library update destination.", []],
  ["open_analyze", "Open Analyze", "Open the analysis destination.", []],
  ["open_review", "Open Review", "Open the graph review destination.", []],
  ["open_google_photos", "Open Google Photos", "Open the embedded Google Photos browser.", []],
  ["close_google_photos", "Close Google Photos", "Return to the previous destination while retaining the browser session.", []],
  ["show_activity", "Show Activity", "Expand the bottom pane and show the activity log.", []],
  ["show_jobs", "Show Jobs", "Expand the bottom pane and show running, queued and stopped jobs.", []],
  ["show_problems", "Show Problems", "Expand the bottom pane and show unresolved problems.", []],
  ["collapse_bottom_pane", "Collapse bottom pane", "Collapse the bottom pane to its tab strip.", []],
  ["view_progress", "View progress", "Open the referenced job in its destination.", []],
  ["find_similar_photos", "Find similar photos", "Search for photos similar to the selected item.", []],
  ["review_items", "Review…", "Open the review setup with the selected items.", []],
  ["remove_from_library", "Remove from library…", "Open the confirmation sheet for removing the selected item from the local library.", []],
  ["open_removed_items", "Open Removed items", "Show the items removed from the local library.", []],
  ["allow_reimport", "Allow reimport", "Make the selected removed item eligible for a future import or update.", []],
  ["new_import", "New import", "Open the setup for a Takeout import.", []],
  ["start_import", "Start import", "Start importing the selected Takeout export for its source account.", []],
  ["new_update", "New update", "Open the setup for a library update.", []],
  ["start_update", "Start update", "Start updating from the open Google Photos item.", []],
  ["new_analysis", "New analysis", "Open the setup for an analysis.", []],
  ["start_analysis", "Start analysis", "Start analyzing the selected items.", []],
  ["new_review", "New review", "Open the setup for a review.", []],
  ["start_review", "Start review", "Start reviewing the matching items.", []],
  ["undo_review", "Undo all changes…", "Open the confirmation sheet for undoing the review's changes.", []],
  ["stop_job", "Stop", "Stop the running job so it can be resumed later.", []],
  ["resume_job", "Resume", "Put the stopped job at the front of the queue.", []],
  ["cancel_job", "Cancel job…", "Open the confirmation sheet for ending the job permanently.", []],
  ["confirm_moves_and_copies", "Confirm moves and copies", "Open the list of possible moves or copies found by the job for confirmation.", []]
].map(([id, name, explanation, factory]) => ({ id, name, explanation, factory }));

const shortcutStorageKey = "agentic-graph-rag.prototype.shortcuts";
const modifierLabels = {
  Control: ["⌃", "Control"], Alt: ["⌥", "Option"],
  Shift: ["⇧", "Shift"], Meta: ["⌘", "Command"]
};
const keyLabels = {
  Comma: [",", "Comma"], Period: [".", "Period"], Slash: ["/", "Slash"],
  Semicolon: [";", "Semicolon"], Quote: ["'", "Quote"], Backquote: ["`", "Grave accent"],
  Minus: ["−", "Minus"], Equal: ["=", "Equals"], BracketLeft: ["[", "Left bracket"],
  BracketRight: ["]", "Right bracket"], Backslash: ["\\", "Backslash"],
  Space: ["Space", "Space"]
};

const reservedShortcuts = new Map([
  ...["KeyA", "KeyC", "KeyV", "KeyX", "KeyZ"].flatMap((key) =>
    ["Meta", "Control"].map((modifier) => [`${modifier}+${key}`, "standard text editing"])),
  ["Shift+Meta+KeyZ", "Redo"], ["Shift+Control+KeyZ", "Redo"],
  ...["KeyB", "KeyD", "KeyE", "KeyF", "KeyH", "KeyK", "KeyN", "KeyO", "KeyP", "KeyT", "KeyU", "KeyY"].map((key) =>
    [`Control+${key}`, "standard text editing"]),
  ["Meta+Space", "Spotlight"], ["Alt+Meta+Space", "Finder search"],
  ...["KeyH", "KeyM", "KeyQ", "KeyW", "Backquote"].map((key) => [`Meta+${key}`, "macOS"]),
  ["Alt+Meta+KeyQ", "macOS"], ["Alt+Meta+KeyH", "macOS"],
  ["Control+Meta+KeyF", "full screen"], ["Control+Meta+Space", "the character viewer"],
  ["Control+Comma", "browser or system settings"],
  ...["KeyL", "KeyR", "KeyT", "KeyN", "KeyP", "KeyS", "Digit0", "Equal", "Minus"].flatMap((key) =>
    ["Meta", "Control"].map((modifier) => [`${modifier}+${key}`, "the browser"])),
  ["Shift+Meta+KeyT", "reopen browser tab"], ["Shift+Control+KeyT", "reopen browser tab"]
]);

function shortcutFromEvent(event) {
  const { code } = event;
  if (!Object.hasOwn(keyLabels, code) && !/^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-2]))$/.test(code)) return null;
  if ((!event.metaKey && !event.ctrlKey) || event.getModifierState("AltGraph")) return null;
  return [
    event.ctrlKey && "Control", event.altKey && "Alt",
    event.shiftKey && "Shift", event.metaKey && "Meta", code
  ].filter(Boolean).join("+");
}

function shortcutLabel(shortcut, spoken = false) {
  const parts = shortcut.split("+");
  const code = parts.pop();
  const key = code.replace(/^(Key|Digit)/, "");
  const style = spoken ? 1 : 0;
  return [...parts.map((modifier) => modifierLabels[modifier][style]), keyLabels[code]?.[style] ?? key]
    .join(spoken ? " plus " : "");
}

function shortcutMarkup(shortcut) {
  return `<kbd><span aria-hidden="true">${escape(shortcutLabel(shortcut))}</span><span class="sr-only">${escape(shortcutLabel(shortcut, true))}</span></kbd>`;
}

function shortcutListMarkup(shortcuts) {
  return shortcuts.length ? shortcuts.map(shortcutMarkup).join(" ") : '<span class="muted shortcut-none">None</span>';
}

function loadShortcutOverrides() {
  const overrides = new Map();
  try {
    const saved = JSON.parse(localStorage.getItem(shortcutStorageKey) ?? "{}");
    for (const { id } of appActions) {
      if (Array.isArray(saved?.[id]) && saved[id].every((shortcut) => typeof shortcut === "string" &&
        /^(Control\+)?(Alt\+)?(Shift\+)?(Meta\+)?([a-zA-Z0-9]+)$/.test(shortcut))) overrides.set(id, saved[id]);
    }
  } catch {
    // The offline prototype can still use shortcuts for the current session.
  }
  return overrides;
}
const shortcutOverrides = loadShortcutOverrides();
const currentShortcuts = (action) => shortcutOverrides.get(action.id) ?? action.factory;
const factoryMatches = (action, bindings) =>
  bindings.length === action.factory.length && bindings.every((binding, index) => binding === action.factory[index]);

function persistShortcuts(action, bindings) {
  if (factoryMatches(action, bindings)) shortcutOverrides.delete(action.id);
  else shortcutOverrides.set(action.id, bindings);
  try {
    localStorage.setItem(shortcutStorageKey, JSON.stringify(Object.fromEntries(shortcutOverrides)));
    return true;
  } catch {
    return false;
  }
}

function shortcutConflict(action, binding) {
  const reserved = reservedShortcuts.get(binding);
  if (reserved) return `${shortcutLabel(binding)} is reserved for ${reserved}.`;
  const views = shortcutTargets[action.id]?.views;
  const other = appActions.find((candidate) => {
    if (candidate === action || !currentShortcuts(candidate).includes(binding)) return false;
    const otherViews = shortcutTargets[candidate.id]?.views;
    return !views || !otherViews || views.some((view) => otherViews.includes(view));
  });
  return other ? `${shortcutLabel(binding)} is assigned to ${other.name}.` : "";
}

function bitmapIcon(name) {
  return `<img src="assets/settings-${name}.png" alt="" width="18" height="18">`;
}

function currentShortcutLines({ id, name }, bindings) {
  if (!bindings.length) {
    return button(shortcutListMarkup(bindings), "edit-shortcuts",
      `class="current-shortcut" id="current-${id}" data-id="${id}" aria-label="${escape(`Edit shortcuts for ${name}. Current: None`)}"`);
  }
  return bindings.map((binding, index) => {
    const spoken = shortcutLabel(binding, true);
    const target = `data-id="${id}" data-index="${index}"`;
    return `<div class="shortcut-line">
      ${button(shortcutMarkup(binding), "edit-shortcuts",
        `class="current-shortcut" id="current-${id}${index ? `-${index}` : ""}" ${target} aria-label="${escape(`Edit ${spoken} for ${name}`)}"`)}
      ${button(bitmapIcon("remove"), "remove-shortcut",
        `class="shortcut-icon" ${target} title="Remove shortcut from ${escape(name)}" aria-label="${escape(`Remove ${spoken} from ${name}`)}"`)}
    </div>`;
  }).join("");
}

function shortcutsTable() {
  return `<div class="shortcut-table-scroll">
    <table class="shortcut-table" aria-labelledby="settings-category-title">
      <colgroup><col class="action-column"><col class="original-column"><col class="current-column"><col><col class="icon-column" span="2"></colgroup>
      <thead><tr><th scope="col">Action</th><th scope="col">Original</th><th scope="col">Current</th><th scope="col">Explanation</th><th scope="col">Add</th><th scope="col">Reset</th></tr></thead>
      <tbody>${appActions.map((action) => {
        const { id, name, explanation, factory } = action;
        const current = currentShortcuts(action);
        return `<tr><th scope="row">${escape(name)}</th>
          <td>${shortcutListMarkup(factory)}</td>
          <td>${currentShortcutLines(action, current)}</td>
          <td>${escape(explanation)}</td>
          <td>${button(bitmapIcon("add"), "add-shortcut",
            `class="shortcut-icon" id="add-${id}" data-id="${id}" title="Add shortcut for ${escape(name)}" aria-label="Add shortcut for ${escape(name)}"`)}</td>
          <td>${button(bitmapIcon("reset"), "reset-shortcuts",
            `class="shortcut-icon" id="reset-${id}" data-id="${id}" title="Reset to Factory Default" aria-label="${escape(`Reset to Factory Default for ${name}`)}" ${factoryMatches(action, current) ? "disabled" : ""}`)}</td></tr>`;
      }).join("")}</tbody>
    </table>
  </div>`;
}

let shortcutDraft = null;

function renderShortcutEditor(focusId) {
  const { action, bindings, recording, message } = shortcutDraft;
  const editor = $("shortcut-editor");
  editor.innerHTML = `<header class="dialog-header"><h2 id="shortcut-editor-title">${escape(action.name)}</h2></header>
    <div class="dialog-body">
      <h3>Current shortcuts</h3>
      ${bindings.length ? `<ul class="shortcut-editor-list">${bindings.map((binding, index) =>
        `<li>${shortcutMarkup(binding)}${button(recording === index ? "Press shortcut…" : "Replace", "record-shortcut",
          `id="record-${index}" data-index="${index}" aria-label="${escape(`${recording === index ? "Press a shortcut to replace" : "Replace"} ${shortcutLabel(binding, true)}`)}"`)}
          ${button("Remove", "delete-shortcut", `data-index="${index}" aria-label="${escape(`Remove ${shortcutLabel(binding, true)}`)}"`)}</li>`).join("")}</ul>` :
        '<p class="muted">None</p>'}
      <div>${button(recording === bindings.length ? "Press shortcut…" : "Add shortcut", "record-shortcut",
        `id="add-shortcut" data-index="${bindings.length}"`)}</div>
      ${recording === null ? "" : '<p class="muted">Press a key combination with Command or Control. Press Escape to cancel recording.</p>'}
      <p class="shortcut-error" role="status">${escape(message)}</p>
      <div class="actions shortcut-editor-footer">
        ${button("Cancel", "cancel-shortcuts", 'id="cancel-shortcuts"')}
        ${button("Apply", "apply-shortcuts", `class="primary" id="apply-shortcuts" ${recording === null ? "" : "disabled"}`)}
      </div>
    </div>`;
  if (!editor.open) editor.showModal();
  $(focusId)?.focus();
}

function editShortcuts({ id, index, action: command }) {
  const action = appActions.find((candidate) => candidate.id === id);
  const bindings = [...currentShortcuts(action)];
  shortcutDraft = { action, bindings, recording: command === "add-shortcut" ? bindings.length : null, message: "" };
  renderShortcutEditor(index === undefined ? "add-shortcut" : `record-${index}`);
}

function finishShortcutEdit(event) {
  const draft = shortcutDraft;
  if (!draft || draft.recording === null) return;
  const index = draft.recording;
  const focus = index === draft.bindings.length ? "add-shortcut" : `record-${index}`;
  if (event.key === "Escape" || event.key === "Tab") {
    if (event.key === "Escape") event.preventDefault();
    draft.recording = null;
    draft.message = "";
    renderShortcutEditor(focus);
    return;
  }
  event.preventDefault();
  if (["Meta", "Shift", "Alt", "Control"].includes(event.key) || event.repeat || event.isComposing) return;
  const binding = shortcutFromEvent(event);
  if (!binding) draft.message = "Use a key combination with Command or Control.";
  else if (draft.bindings.some((other, position) => position !== index && other === binding)) {
    draft.message = `${shortcutLabel(binding)} is already on this action.`;
  } else {
    draft.message = shortcutConflict(draft.action, binding);
    if (!draft.message) {
      draft.bindings[index] = binding;
      draft.recording = null;
    }
  }
  renderShortcutEditor(focus);
}

function updateShortcuts(action, bindings) {
  const conflict = bindings.map((binding) => shortcutConflict(action, binding)).find(Boolean);
  if (conflict) return conflict;
  const saved = persistShortcuts(action, bindings);
  const scroll = dialog.querySelector(".shortcut-table-scroll");
  const position = scroll ? [scroll.scrollLeft, scroll.scrollTop] : null;
  if ($("shortcut-editor").open) $("shortcut-editor").close();
  renderSettings(`current-${action.id}`, position);
  $(`current-${action.id}`).scrollIntoView({ block: "nearest", inline: "nearest" });
  $("shortcut-notice").textContent = saved ? "" : "Your browser could only save the change for this session.";
  return "";
}
