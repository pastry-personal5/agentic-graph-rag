
"use strict";

const $ = (id) => document.getElementById(id);
const escape = (value) => String(value).replace(/[&<>"']/g, (char) =>
  ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[char]);
const accountNames = { personal: "personal@example.com", travel: "travel@example.com" };
const destinations = { search: "Search", browse: "Browse", graph: "Graph", import: "Import", update: "Update library" };
const tabNames = { activity: "Activity", progress: "Progress", problems: "Problems" };
const settingsNames = { general: "General", ai: "AI backends", web: "Web search", shortcuts: "Keyboard Shortcuts" };
const tasks = { description: "Photo descriptions", extraction: "Graph extraction", answer: "Question answering" };
const local = "Local demo backend";
const remote = "Remote demo backend";

const photos = [
  { id: "sunrise", title: "Seongsan at sunrise", image: "seongsan", account: "travel", time: "2025-10-16T06:42", place: "Seopjikoji, Jeju", aiPlace: "Seopjikoji, Jeju", description: "First light over the volcanic headland, with a low bank of mist along the coast.", tags: "jeju coast coastline sunrise beach volcanic seongsan sea", position: 1 },
  { id: "beach", title: "Woljeongri beach", image: "beach", account: "travel", time: "2025-10-15T15:18", place: "Woljeongri, Jeju", description: "Turquoise surf breaking on a pale sand beach.", tags: "jeju coast coastline beach sea surf", position: 3 },
  { id: "camellias", title: "Camellias in Seoul", image: "camellias", account: "personal", time: "2025-10-11T13:05", place: "Seoul", description: "Red camellias beside a garden path on an overcast afternoon.", tags: "seoul flower garden camellia", position: 1 },
  { id: "lighthouse", title: "Lighthouse at low tide", image: "lighthouse", account: "travel", time: "2025-10-14T09:20", place: "Jeju", description: "A lighthouse beyond dark lava rocks on the coast.", tags: "jeju coast coastline lighthouse lava rocks sea" },
  { id: "trail", title: "Forest trail", image: "trail", account: "personal", time: "", place: "Jeju", description: "A shaded trail through dense green forest.", tags: "jeju forest hiking trail mountain" },
  { id: "harbor", title: "Harbor at daybreak", image: "harbor", account: "personal", time: "2025-10-13T06:11", place: "Jeju", description: "Warm sunlight across a rocky harbor.", tags: "jeju coast coastline sunrise harbor sea", historical: true, position: 2, transfer: { kind: "Move", from: "personal", to: "travel" } },
  { id: "old-beach", title: "Woljeongri beach · source record", image: "beach", account: "personal", time: "2025-10-15T15:18", place: "Woljeongri, Jeju", description: "Turquoise surf breaking on a pale sand beach.", tags: "jeju coast coastline beach sea", historical: true },
  { id: "old-lighthouse", title: "Lighthouse · source record", image: "lighthouse", account: "personal", time: "2025-10-14T09:20", place: "Jeju", description: "A lighthouse beyond dark lava rocks on the coast.", tags: "jeju coast coastline lighthouse coast sea" }
];
const initialPhotos = JSON.stringify(photos);
const sampleExports = {
  personal: ["camellias", "trail", "harbor", "old-beach", "old-lighthouse"],
  travel: ["sunrise", "beach", "lighthouse"]
};
const viewerItems = { personal: ["camellias", "harbor", "trail"], travel: ["sunrise", "beach", "lighthouse"] };
const transferCandidates = [
  { from: "old-beach", to: "beach", clear: true, evidence: "Matching capture time, dimensions, and image fingerprint." },
  { from: "old-lighthouse", to: "lighthouse", clear: false, evidence: "Similar image and capture time. The crop differs, so a separate photo is possible." }
];
const ignoredWords = new Set("a an and any are did do does find for from i in is me my of on photo photograph photographed photographs photos picture pictures show take taken the there to was were what when where which with you".split(" "));

const ownerLocation = "Seongsan Ilchulbong, Jeju";

const state = {
  destination: "search",
  mode: "find",
  search: {
    find: { input: "Jeju coast", terms: "Jeju coast", account: "all", historical: false, item: "sunrise", status: "ready" },
    ask: { input: "", terms: "", account: "all", historical: false, status: "idle" }
  },
  browse: { item: "sunrise", account: "all", historical: false, order: "capture", removed: false },
  graph: { photo: "sunrise", node: "photo", relationship: "location" },
  present: new Set(photos.map((photo) => photo.id)),
  removed: new Set(),
  corrections: new Map([["sunrise", { place: ownerLocation }]]),
  imported: new Set(["personal", "travel"]),
  viewer: { open: false, account: "travel", item: null, unclear: false },
  setup: { account: "", export: "" },
  selectedRun: { import: null, update: null },
  settings: { tab: "general", description: local, extraction: local, answer: local, apply: local, tools: false, text: "Off", visual: "Off", limit: 12 },
  bottom: { open: false, tab: "activity", height: 222, scroll: {} },
  widths: {},
  scroll: {},
  runs: [],
  logs: [],
  queryTimers: {},
  notice: "",
  browserReturn: null
};

const photoById = (id) => photos.find((photo) => photo.id === id);
const available = (photo) => photo && state.present.has(photo.id);
const effective = (photo, key) => state.corrections.get(photo.id)?.[key] ?? photo[key];
const date = (value) => value ? `${value.slice(0, 10)} · ${value.slice(11, 16)}` : "Unknown capture time";
const photoImage = (photo, className = "", alt = "") =>
  `<img class="${className}" src="assets/${photo.image}.jpg" alt="${escape(alt)}">`;
const button = (label, action, options = "") => `<button type="button" data-action="${action}" ${options}>${label}</button>`;
const icon = (name) => `<span data-icon="${name}" aria-hidden="true"></span>`;
const itemLink = (photo, destination) => `<a href="#${destination}" id="show-${destination}"
  class="item-link" data-action="show-${destination}" data-id="${photo.id}"
  title="Show in ${destinations[destination]}" aria-label="Show in ${destinations[destination]}: ${escape(photo.title)}">${icon(destination)}</a>`;
const badge = (label, tone = "") => `<span class="badge ${tone}">${escape(label)}</span>`;
const heading = (title, action = "") => `<div class="heading"><h1 tabindex="-1" id="page-heading">${title}</h1>${action}</div>`;
const details = (rows) => `<dl>${rows.map(([key, value]) => `<dt>${key}</dt><dd>${escape(value)}</dd>`).join("")}</dl>`;

function select(id, label, values, selected, extra = "") {
  return `<label class="field" for="${id}"><span>${label}</span><select id="${id}" ${extra}>${Object.entries(values).map(([value, text]) =>
    `<option value="${escape(value)}" ${String(selected) === value ? "selected" : ""}>${escape(text)}</option>`).join("")}</select></label>`;
}

function check(id, label, checked) {
  return `<label class="check"><input type="checkbox" id="${id}" ${checked ? "checked" : ""}> ${label}</label>`;
}

function tabs(items, selected, action, label) {
  return Object.entries(items).map(([id, text]) => {
    const active = id === selected;
    return button(text, action, `id="${action}-${id}" data-value="${id}" role="tab" aria-selected="${active}" aria-controls="${action}-panel" tabindex="${active ? 0 : -1}"${label ? ` aria-label="${escape(label(id))}"` : ""}`);
  }).join("");
}

function paneTabs(items, selected, action, label) {
  return `<div class="segmented" role="tablist" aria-label="${label}">${tabs(items, selected, action)}</div>`;
}

function filters(model) {
  const accounts = model.order === "viewer" ? accountNames : { all: "All accounts", ...accountNames };
  return `<div class="filters" aria-label="Filters">
    ${select("account-filter", "Account", accounts, model.account)}
    ${check("historical-filter", "Include historical records", model.historical)}
  </div>`;
}

function currentPhotos(model) {
  return photos.filter((photo) => available(photo) && (model.account === "all" || photo.account === model.account) &&
    (model.historical || !photo.historical));
}

function searchMatches(model) {
  const tokens = model.terms.toLowerCase().match(/[\p{L}\p{N}]+/gu) || [];
  const words = tokens.filter((word) => !ignoredWords.has(word));
  const images = currentPhotos(model);
  if (model.similar) {
    const subject = photoById(model.similar);
    const themes = new Set(subject.tags.split(" ").filter((word) => !["jeju", "seoul"].includes(word)));
    return images.filter((photo) => photo.id !== subject.id && photo.tags.split(" ").some((word) => themes.has(word)));
  }
  return images.filter((photo) => {
    const searchable = `${photo.title} ${photo.tags} ${effective(photo, "place")} ${effective(photo, "description")}`.toLowerCase();
    return words.length > 0 && words.every((word) => searchable.includes(word));
  });
}

function lookupSelection(model, items) {
  return items.find((photo) => photo.id === model.item);
}

function media(photo, alt = true) {
  return `<figure class="media">${photoImage(photo, "photo", alt ? photo.description : "")}</figure>`;
}

function itemDetails(photo, context = "item") {
  const correction = state.corrections.get(photo.id);
  const actions = context !== "evidence" ? `<div class="actions">
    ${button("Find similar photos", "similar", `id="similar" data-id="${photo.id}"`)}
    ${context === "search" ? button("Show in Graph", "show-graph", `id="show-graph" data-id="${photo.id}"`) : itemLink(photo, "graph")}
    ${button("Correct details…", "correct", `id="correct" data-id="${photo.id}"`)}
    ${button("Remove from library…", "remove", `id="remove" data-id="${photo.id}" class="danger"`)}
  </div>` : "";
  const transfer = photo.transfer ? `<div class="card"><h3>Confirmed transfer history</h3><p>${escape(photo.transfer.kind)} from ${accountNames[photo.transfer.from]} to ${accountNames[photo.transfer.to]}.</p></div>` : "";
  const metadata = `<div class="card"><h3>Metadata</h3>${details([
    ["Source account", accountNames[photo.account]], ["Capture time", date(effective(photo, "time"))],
    ["Location", effective(photo, "place")]
  ])}</div>`;
  const findings = `<div class="card"><h3>Findings</h3><p>${escape(effective(photo, "description"))}</p>
    ${correction ? `<p>${badge("Owner correction · authoritative", "owner")}</p>` : ""}
    ${photo.aiPlace ? `<p class="muted">AI location finding · ${escape(photo.aiPlace)}${correction?.place && correction.place !== photo.aiPlace ? " (conflicts with the owner’s location)" : ""}</p>` : ""}
  </div>`;
  const title = `<h2 class="photo-title">${escape(photo.title)}</h2>`;
  const historical = photo.historical ? badge("Historical record", "warning") : "";
  if (context === "search") {
    return `<article class="photo-details search-details" aria-label="Item details">
      ${actions}
      <div class="search-preview">
        ${media(photo)}
        <div class="search-facts">
          <div class="heading">${title}${historical}</div>
          ${findings}${metadata}${transfer}
        </div>
      </div>
    </article>`;
  }
  return `<article class="photo-details" aria-label="Item details">
    ${media(photo)}
    <div class="heading"><div>${title}<p class="muted">${date(effective(photo, "time"))} · ${accountNames[photo.account]}</p></div>${historical || badge("Photo")}</div>
    ${actions}
    <div class="detail-grid">${metadata}${findings}</div>${transfer}
  </article>`;
}

function empty(title, description, action = "") {
  return `<div class="empty"><h2>${title}</h2><p class="muted">${description}</p>${action}</div>`;
}

function listPane(title, tools, rows, label) {
  return `<aside class="list-pane" aria-label="${escape(label)}" id="list-pane">
    <header class="list-header">${title}${tools}</header>
    <div class="list-scroll" id="list-scroll">${rows}</div>
  </aside><div id="list-divider" class="divider vertical" role="separator" aria-label="Resize list pane" aria-orientation="vertical" aria-controls="list-pane" tabindex="0"></div>`;
}

function photoRow(photo, model, meta = date(effective(photo, "time"))) {
  return button(`${photoImage(photo)}<span><strong>${escape(photo.title)}</strong><small>${meta}</small></span>`, "item",
    `id="item-${photo.id}" data-list-row data-id="${photo.id}" aria-pressed="${model.item === photo.id}" class="list-row"`);
}

function searchState(model, matches) {
  if (!state.present.size) return empty("Your library is empty", "Import a Google Takeout export to search this library.", button("Go to Import", "navigate", 'data-value="import"'));
  if (model.status === "working") return empty("Searching the library…", "Checking photos and their evidence.");
  if (model.status === "failed") return empty("Request failed", "The demo query service could not finish this request.", button("Retry", "retry-query"));
  if (model.status === "idle") return empty(model === state.search.ask ? "Ask about your library" : "Find a photo", model === state.search.ask ? "Try “Where did I photograph the Jeju sunrise?”" : "Try “Jeju coast” or “camellias”.");
  if (!matches.length) return empty("No matches", "Try fewer words or broaden the account and historical record filters.");
  return "";
}

function searchView() {
  const ask = state.mode === "ask";
  const model = state.search[state.mode];
  const matches = model.status === "ready" ? searchMatches(model) : [];
  const label = ask ? "Ask a question" : "Search photos";
  const left = ask ? "" : listPane(`<div class="flex"><h2>Search results</h2><small>${matches.length} ${matches.length === 1 ? "item" : "items"}</small></div>`,
    filters(model), matches.map((photo) => photoRow(photo, model)).join(""), "Search results");
  const resultState = searchState(model, matches);
  const photo = lookupSelection(model, matches);
  return {
    left, body: `${heading("Search", paneTabs({ find: "Find photos", ask: "Ask" }, state.mode, "mode", "Search mode"))}
      <section class="stack" role="tabpanel" id="mode-panel" aria-labelledby="mode-${state.mode}">
        <form id="query-form" class="query"><label for="query">${label}</label>
          <div class="flex"><input id="query" type="search" value="${escape(model.input)}" placeholder="${ask ? "Where did I photograph the Jeju sunrise?" : "Describe the photos you want"}" required>
          <button class="primary" type="submit">${ask ? "Ask" : "Search"}</button></div>
        </form>${ask ? filters(model) : ""}
      </section>
      ${model.similar ? `<p class="notice">Similar photos to ${escape(photoById(model.similar).title)} · ${button("Clear similarity search", "clear-similar")}</p>` : ""}
      ${resultState || (ask ? answerView(model, matches) : photo ? itemDetails(photo, "search") : empty("Select a photo", model.selectionNotice || "Choose a search result to view its details."))}`
  };
}

function evidenceButton(photo, label, id) {
  return button(label || `${photoImage(photo)}<span>${escape(photo.title)}</span>`, "evidence", `id="${id}" data-id="${photo.id}" aria-label="Open evidence for ${escape(photo.title)}"`);
}

function answerView(model, matches) {
  const wroteAnswer = model.outcome !== "photos";
  return `<section class="card"><h2>Answer</h2>
    ${wroteAnswer ? matches.slice(0, 3).map((photo, index) =>
      `<p><strong>${escape(effective(photo, "place"))}</strong> appears in <em>${escape(photo.title)}</em>. ${evidenceButton(photo, `[${index + 1}]`, `citation-${photo.id}`)}</p>`).join("") :
      `<p>The library changed again while the answer was being generated. Here are the supporting photos.</p>`}
  </section>
  <section class="stack"><h2>Supporting photos</h2><div class="support-grid">
    ${matches.map((photo) => evidenceButton(photo, "", `support-${photo.id}`)).join("")}
  </div></section>`;
}

function browseView() {
  const model = state.browse;
  const items = currentPhotos(model);
  const viewer = model.order === "viewer";
  const known = items.filter((photo) => viewer ? photo.position : effective(photo, "time"));
  known.sort((a, b) => viewer ? a.position - b.position : effective(b, "time").localeCompare(effective(a, "time")));
  const unknown = items.filter((photo) => !known.includes(photo));
  let rows = known.map((photo, index) => {
    const gap = viewer && known[index - 1]?.position < photo.position - 1;
    return (gap ? '<p class="list-group">Gap in verified viewer order</p>' : "") + photoRow(photo, model);
  }).join("");
  if (unknown.length) rows += `<p class="list-group">${viewer ? "Unverified positions" : "Unknown capture times"}</p>${unknown.map((photo) => photoRow(photo, model)).join("")}`;
  const left = listPane("<h2>Timeline</h2>", `${select("timeline-order", "Order", { capture: "Capture date and time", viewer: "Google Photos order" }, model.order)}${filters(model)}`, rows, "Timeline");
  const photo = lookupSelection(model, items);
  return {
    left, body: model.removed ?
      `${heading("Removed items", button("Back to Browse", "toggle-removed", 'id="back-browse"'))}
      <p class="muted">Allow reimport makes an item eligible for a future import or update.</p>
      ${state.removed.size ? [...state.removed.keys()].map((id) => {
        const item = photoById(id);
        return `<div class="card"><h2>${escape(item.title)}</h2><p class="muted">${accountNames[item.account]}</p>
        <div>${button("Allow reimport", "allow", `id="allow-${id}" data-id="${id}"`)}</div></div>`;
      }).join("") : empty("No removed items", "Photos you remove from the local library appear here until you allow reimport.")}` :
      `${heading("Browse", button("Removed items", "toggle-removed", 'id="removed-items"'))}
      ${photo ? itemDetails(photo) : empty("Select a photo", model.selectionNotice || "Choose an item in the timeline to view its details.")}`
  };
}

const graphPoints = { location: [78, 25], theme: [78, 75] };
const graphEdges = {
  location: { verb: "Captured at", label: "Location" },
  theme: { verb: "Has theme", label: "Theme" }
};
const graphTheme = (photo) => photo.tags.includes("coast") ? "Coastal landscapes" :
  photo.tags.includes("garden") ? "Gardens" : "Forest trails";
const graphPhotoPoint = (index, count) => [23, (index + 0.5) * 100 / count];

function graphView() {
  const model = state.graph;
  const graphPhotos = photos.filter(available);
  if (!graphPhotos.length) {
    return { body: `${heading("Graph")}${empty("No graph evidence", "Import photos to create graph evidence.", button("Go to Import", "navigate", 'data-value="import"'))}` };
  }
  if (!available(photoById(model.photo))) Object.assign(model, { photo: graphPhotos[0].id, node: "photo", relationship: "location" });
  const photo = photoById(model.photo);
  const [photoX, photoY] = graphPhotoPoint(graphPhotos.indexOf(photo), graphPhotos.length);
  const values = { location: effective(photo, "place"), theme: graphTheme(photo) };
  return { body: `${heading("Graph")}
    <div class="graph-layout">
      <section class="stack"><h2>Graph view</h2>
        <div class="graph-stage" id="graph-stage" role="group" aria-label="Photos, location and theme" style="--media-node-count:${graphPhotos.length}">
          <canvas id="graph-lines" aria-hidden="true"></canvas>
          ${graphPhotos.map((item, index) => {
            const [x, y] = graphPhotoPoint(index, graphPhotos.length);
            return button(escape(item.title), "graph-media", `id="node-media-${item.id}" data-id="${item.id}"
              style="left:${x}%;top:${y}%" title="${escape(item.title)}" aria-pressed="${model.photo === item.id && model.node === "photo"}"`);
          }).join("")}
          ${Object.entries(graphPoints).map(([id, [x, y]]) => button(escape(values[id]), "node",
            `id="node-${id}" data-value="${id}" style="left:${x}%;top:${y}%" aria-label="${escape(`${id}: ${values[id]}`)}" aria-pressed="${model.node === id}"`)).join("")}
          ${Object.entries(graphEdges).map(([id, edge]) => button(edge.verb, "edge",
            `id="edge-${id}" data-value="${id}" style="left:${(photoX + graphPoints[id][0]) / 2}%;top:${(photoY + graphPoints[id][1]) / 2}%" aria-pressed="${model.relationship === id}"`)).join("")}
        </div>
      </section>
      <section class="stack"><h2>Graph details</h2>
        <div class="card"><div class="heading"><h3>${escape(photo.title)}</h3>${itemLink(photo, "browse")}</div></div>
        <div class="card"><h3>Relationships</h3><div>
          ${Object.entries(graphEdges).filter(([id]) => model.node === "photo" || id === model.node).map(([id, edge]) =>
            button(`<span><strong>${edge.verb}</strong><small>${escape(values[id])}</small></span>`, "relationship",
              `id="relationship-${id}" data-value="${id}" data-list-row aria-pressed="${model.relationship === id}" class="list-row"`)).join("")}
        </div></div>
        <div class="card"><h3>${graphEdges[model.relationship].label}</h3>
          <p>${escape(values[model.relationship])}</p>
          ${model.relationship === "location" && state.corrections.get(photo.id)?.place ? badge("Owner correction · authoritative", "owner") : ""}
          ${model.relationship === "location" && photo.aiPlace ? `<p class="muted">AI finding · ${escape(photo.aiPlace)}${values.location !== photo.aiPlace ? " (conflicting)" : ""}</p>` : ""}
          <div class="actions">${evidenceButton(photo, "Open photo evidence", "graph-evidence")}
          ${model.relationship === "location" ? button("Correct details…", "correct", `id="graph-correct" data-id="${photo.id}"`) : ""}</div>
        </div>
      </section>
    </div>` };
}

function drawGraph() {
  const canvas = $("graph-lines");
  if (!canvas) return;
  const rect = canvas.getBoundingClientRect();
  const ratio = window.devicePixelRatio || 1;
  canvas.width = rect.width * ratio;
  canvas.height = rect.height * ratio;
  const ctx = canvas.getContext("2d");
  ctx.scale(ratio, ratio);
  const items = photos.filter(available);
  const [x1, y1] = graphPhotoPoint(items.findIndex((item) => item.id === state.graph.photo), items.length);
  for (const id of Object.keys(graphEdges)) {
    const [x2, y2] = graphPoints[id];
    ctx.strokeStyle = state.graph.relationship === id ? "#c2b2ff" : "#73758a";
    ctx.lineWidth = state.graph.relationship === id ? 2 : 1;
    ctx.beginPath();
    ctx.moveTo(x1 * rect.width / 100, y1 * rect.height / 100);
    ctx.lineTo(x2 * rect.width / 100, y2 * rect.height / 100);
    ctx.stroke();
  }
}


const kindLabel = { import: "Import", update: "Update" };
const runState = { running: "Running", paused: "Paused", stopped: "Stopped", complete: "Complete" };
const runById = (id) => state.runs.find((run) => run.id === id);
const pending = (run) => run.analyzed < run.committed;
const runProblem = (run) => run.block || (pending(run) && run.calls >= run.limit ? "Call allowance reached. Metered analysis is paused." : "");
const hasWork = (run) => run.status === "running" || run.status === "paused" || pending(run);
let nextRunId = 1;

function log(message, run = null, severity = "Info", announce = false) {
  state.logs.push({ time: new Date().toLocaleTimeString("en-GB"), severity, message, run: run?.id });
  if (announce) $("announcement").textContent = message;
}

function makeRun(kind, account, ids, options = {}) {
  const run = {
    id: String(nextRunId++), kind, account, ids, status: "running", scanned: options.committed || 0, committed: 0, analyzed: 0,
    calls: 0, limit: state.settings.limit, analysisPaused: false, block: "", transfer: {}, ...options
  };
  state.runs.unshift(run);
  return run;
}

function commitPhoto(run, id, index) {
  const photo = photoById(id);
  if (state.removed.has(id)) return false;
  state.present.add(id);
  if (run.kind === "update") photo.position = (run.startPosition || 1) + index;
  return true;
}

function tick() {
  let changed = false;
  let libraryChanged = false;
  for (const run of state.runs) {
    if (Date.now() < (run.holdUntil || 0)) continue;
    const pendingBeforeScan = pending(run);
    if (run.status === "running") {
      if (run.kind === "update" && (state.viewer.account !== run.account || state.viewer.unclear)) {
        run.status = "paused";
        run.block = `Open Google Photos as ${accountNames[run.account]} to resume the update.`;
        log(run.block, run, "Warning", true);
      } else {
        const id = run.ids[run.scanned];
        if (id) {
          const isNew = !state.present.has(id);
          if (commitPhoto(run, id, run.scanned)) {
            run.committed++;
            libraryChanged ||= isNew || run.kind === "update";
          }
          run.scanned++;
        }
        if (run.scanned >= run.ids.length) {
          run.status = "complete";
          if (run.kind === "import") state.imported.add(run.account);
          log(`${kindLabel[run.kind]} source pass finished for ${accountNames[run.account]}.`, run, "Info");
        }
      }
      changed = true;
    }
    if (run.status !== "paused" && !run.analysisPaused && pendingBeforeScan && run.calls < run.limit) {
      run.analyzed++;
      run.calls++;
      changed = true;
      if (run.calls === run.limit && (pending(run) || run.status === "running")) {
        log("Call allowance reached. Source processing can continue.", run, "Warning", true);
      } else if (!pending(run) && ["complete", "stopped"].includes(run.status)) {
        log(`Analysis finished for ${accountNames[run.account]}.`, run);
      }
    }
  }
  if (!changed) return;
  const runPage = ["import", "update"].includes(state.destination) && state.selectedRun[state.destination];
  if (!dialog.open && !state.viewer.open && (runPage || libraryChanged)) {
    renderDestination();
  }
  renderBottom();
}

function runActions(run) {
  const common = `data-id="${run.id}"`;
  return `<div class="actions">
    ${run.status === "running" ? button("Pause", "run-pause", common) : ""}
    ${run.status === "paused" ? button("Resume", "run-resume", `${common} ${run.block ? "disabled" : ""}`) : ""}
    ${["running", "paused"].includes(run.status) ? button("Stop", "run-stop", common) : ""}
    ${pending(run) && run.status !== "paused" && run.calls < run.limit ? button(run.analysisPaused ? "Resume analysis" : "Pause analysis", "run-analysis", common) : ""}
    ${run.kind === "import" && run.account === "travel" &&
      transferCandidates.some((candidate) => available(photoById(candidate.from)) && available(photoById(candidate.to))) ?
      button("Review moves and copies", "transfer", `id="transfer" ${common}`) : ""}
  </div>`;
}

function runDetail(run) {
  const isImport = run.kind === "import";
  const analysisStatus = !pending(run) ? "Up to date" : run.calls >= run.limit ? "Paused · call allowance reached" :
    run.analysisPaused || run.status === "paused" ? "Paused" : "Running";
  const checkpoint = run.scanned ? photoById(run.ids[run.scanned - 1]).title : "Waiting for first item";
  const sourceCount = isImport ? `${run.scanned} of ${run.ids.length} items scanned` : `${run.scanned} items scanned in viewer order`;
  return `${heading(isImport ? "Import progress" : "Update progress", badge(runState[run.status], run.status === "running" ? "active" : "warning"))}
    <div class="card"><h2>Run details</h2>${details([
      ["Source account", accountNames[run.account]], ["Checkpoint", checkpoint], [isImport ? "Takeout export" : "Starting item", isImport ? run.export || "Sample Takeout export" : photoById(run.ids[0])?.title || "—"]
    ])}</div>
    <div class="run-grid">
      <div class="card"><h2>Source progress</h2><p>${runState[run.status]} · ${sourceCount}</p>
        ${isImport ? `<progress value="${run.scanned}" max="${run.ids.length}" aria-label="Source progress"></progress>` : ""}
      </div>
      <div class="card"><h2>Analysis</h2><p>${analysisStatus} · ${run.analyzed} of ${run.committed} committed items processed</p>
        <p>${run.calls} of ${run.limit} calls used</p><progress value="${run.calls}" max="${run.limit}" aria-label="Call allowance used"></progress></div>
    </div>
    ${runProblem(run) ? `<p class="notice">${escape(runProblem(run))}</p>` : ""}
    ${runActions(run)}
    ${["running", "paused"].includes(run.status) ? '<p class="muted">Stop ends source processing. Analysis of committed items can continue within this run’s original call allowance.</p>' : ""}`;
}

function importAccount() {
  const email = state.setup.account.trim().toLowerCase();
  return Object.keys(accountNames).find((id) => accountNames[id] === email);
}

function importSetup() {
  const model = state.setup;
  const ready = importAccount() && model.export;
  return `${heading("New import")}
    <div class="card"><h2>Google Takeout export</h2>
      <label class="field" for="import-account"><span>Google account</span>
        <input id="import-account" type="text" inputmode="email" autocomplete="off" spellcheck="false"
          aria-describedby="import-account-help" value="${escape(model.account)}">
      </label>
      <p class="muted" id="import-account-help">Demo accounts: ${Object.values(accountNames).join(" or ")}</p>
      <div class="stack"><h3>Takeout export</h3><div class="flex takeout-control">
        ${button("Choose File…", "choose-takeout", 'id="choose-takeout" aria-describedby="takeout-name"')}
        <input type="file" id="takeout" accept=".zip,.tgz,.tar.gz" hidden>
        <span id="takeout-name" class="muted" role="status">${escape(model.export || "No file selected")}</span>
      </div></div>
    </div>
    <div class="stack"><div>${button("Start import", "start-import", `id="start-import" class="primary" ${ready ? "" : "disabled"}`)}</div>
    <p id="import-prerequisites" class="muted" ${ready ? "hidden" : ""}>Enter a demo Google account and choose a Takeout archive to start.</p></div>`;
}

function updateImportControls() {
  const ready = Boolean(importAccount() && state.setup.export);
  $("start-import").disabled = !ready;
  $("import-prerequisites").hidden = ready;
}

function updateSetup() {
  const viewer = state.viewer;
  const starting = photoById(viewer.item);
  const initial = state.imported.has(viewer.account);
  const reason = !starting ? "Open a starting item in the main Google Photos timeline." :
    !initial ? "Complete an initial Takeout import for this account before starting an update." : "";
  return `${heading("New update")}
    <div class="card"><h2>Google Photos starting point</h2>
      ${details([["Signed-in account", viewer.unclear ? "Account needs confirmation" : accountNames[viewer.account]], ["Starting item", starting?.title || "No item open"]])}
      ${starting ? media(starting) : ""}
      <div>${button("Open Google Photos", "google", 'id="setup-google"')}</div>
    </div>
    <div class="stack"><div class="actions">${button("Start update", "start-update", `id="start-update" class="primary" ${reason ? "disabled" : ""}`)}
      ${starting && !initial ? button("Go to Import", "navigate", 'data-value="import"') : ""}</div>
      ${reason ? `<p class="muted">${reason}</p>` : '<p class="muted">The run follows Next from the selected item in the main timeline.</p>'}
    </div>`;
}

function ingestionView(kind) {
  const noun = kindLabel[kind];
  const current = runById(state.selectedRun[kind]);
  const rows = state.runs.filter((run) => run.kind === kind).map((run) =>
    button(`<span><strong>${accountNames[run.account]}</strong><small>${noun} ${run.id} · ${runState[run.status]}</small></span>`,
      "view-run", `id="history-${run.id}" data-list-row data-id="${run.id}" class="list-row" aria-pressed="${current === run}"`)).join("");
  const left = listPane(`<h2>${noun} history</h2>`, button(`New ${kind}`, "new-run", 'id="new-run"'),
    rows || '<p class="list-group">No runs yet</p>', `${noun} history`);
  return { left, body: current ? runDetail(current) : kind === "import" ? importSetup() : updateSetup() };
}

function viewerView() {
  const viewer = state.viewer;
  const item = photoById(viewer.item);
  const list = viewerItems[viewer.account];
  return { body: `${heading("Google Photos", button("Close Google Photos", "google", 'id="close-google"'))}
    <div class="card">
      <p class="muted">Simulated Google Photos session</p>
      ${select("viewer-account", "Signed-in account", accountNames, viewer.account)}
      ${check("viewer-unclear", "Simulate unclear account identity", viewer.unclear)}
    </div>
    ${item ?
      `<div class="card"><div class="heading"><h2>${escape(item.title)}</h2>${button("Next", "viewer-next", `id="viewer-next" ${list.at(-1) === item.id ? "disabled" : ""}`)}</div>
      ${media(item)}<div>${button("Back to main timeline", "viewer-timeline", 'id="viewer-timeline"')}</div></div>` :
      `<section class="stack"><h2>Main timeline</h2><div class="support-grid">
        ${list.map((id) => {
          const photo = photoById(id);
          return button(`${photoImage(photo)}<span>${escape(photo.title)}</span>`, "viewer-item", `data-id="${id}" id="viewer-${id}"`);
        }).join("")}</div></section>`}` };
}

function workStatus(run) {
  const analysis = pending(run) ? ` · Analysis ${run.calls >= run.limit || run.analysisPaused || run.status === "paused" ? "paused" : "running"}` : "";
  return `${runState[run.status]} · ${run.scanned} scanned${analysis}`;
}

function viewProgress(run, key) {
  return button("View progress", "view-run", `data-id="${run.id}" id="${key}"`);
}

function bottomContent(tab) {
  if (tab === "activity") {
    return state.logs.map((entry, index) => {
      const run = runById(entry.run);
      const tone = entry.severity === "Warning" ? "warning" : "";
      return `<div class="log-row"><time>${entry.time}</time>${badge(entry.severity, tone)}<span>${escape(entry.message)}</span>
        ${run ? viewProgress(run, `activity-run-${index}`) : "<span></span>"}</div>`;
    }).join("") || '<p class="muted">No activity yet.</p>';
  }
  if (tab === "progress") {
    return state.runs.filter(hasWork).map((run) =>
      `<div class="job-row"><div><strong>${kindLabel[run.kind]} · ${accountNames[run.account]}</strong><p class="muted">${workStatus(run)}</p>
      ${run.kind === "import" && run.status === "running" ? `<progress value="${run.scanned}" max="${run.ids.length}" aria-label="Source progress"></progress>` : ""}</div>
      ${viewProgress(run, `progress-run-${run.id}`)}</div>`).join("") || '<p class="muted">No current or paused work.</p>';
  }
  return state.runs.filter(runProblem).map((run) =>
    `<div class="job-row"><div><strong>${kindLabel[run.kind]} · ${accountNames[run.account]}</strong><p>${escape(runProblem(run))}</p>
      <p class="muted">${run.block ? "Restore the required account in Google Photos." : "Review usage and the paused tasks in run progress."}</p></div>
      ${viewProgress(run, `problem-run-${run.id}`)}</div>`).join("") || '<p>No unresolved problems.</p>';
}


const dialog = $("dialog");
let dialogReturn = null;
let drag = null;

function focusKey(element) {
  if (!element) return null;
  if (element.id) return { id: element.id };
  const { action, id, value } = element.dataset;
  return action ? { action, record: id, value } : null;
}

function restoreFocus(root, key, fallback = null) {
  if (!key && !fallback) return;
  const element = key?.id ? $(key.id) : key?.action ? [...root.querySelectorAll("[data-action]")].find(
    (candidate) => candidate.dataset.action === key.action && candidate.dataset.id === key.record && candidate.dataset.value === key.value
  ) : null;
  const visible = element && !element.disabled && !element.closest("[hidden]") && element.getClientRects().length;
  (visible ? element : fallback)?.focus({ preventScroll: true });
}

function destinationKey() {
  if (state.viewer.open) return "viewer";
  if (state.destination === "search") return `search-${state.mode}`;
  if (state.destination === "browse" && state.browse.removed) return "removed";
  if (["import", "update"].includes(state.destination)) return `${state.destination}-${state.selectedRun[state.destination] || "setup"}`;
  return state.destination;
}

function renderDestination({ resetFocus = false } = {}) {
  const root = $("destination");
  const key = destinationKey();
  const prior = root.dataset.view;
  const active = document.activeElement;
  const focus = root.contains(active) ? focusKey(active) : null;
  const selection = ["query", "import-account"].includes(active?.id) && prior === key ?
    [active.selectionStart, active.selectionEnd] : null;
  if (prior) state.scroll[prior] = [$("content-pane")?.scrollTop || 0, $("list-scroll")?.scrollTop || 0];
  const view = state.viewer.open ? viewerView() :
    state.destination === "search" ? searchView() : state.destination === "browse" ? browseView() :
      state.destination === "graph" ? graphView() : ingestionView(state.destination);
  root.innerHTML = `${view.left || ""}<main class="content-pane" id="content-pane"><div class="content-wrap">${view.body}</div></main>`;
  root.dataset.view = key;
  const [content, list] = state.scroll[key] || [0, 0];
  $("content-pane").scrollTop = content;
  if ($("list-scroll")) $("list-scroll").scrollTop = list;
  setListWidth(state.widths[state.destination] || 340, false);
  $("google").lastElementChild.textContent = state.viewer.open ? "Close Google Photos" : "Open Google Photos";
  for (const nav of $("navigation").children) {
    if (nav.dataset.value === state.destination) nav.setAttribute("aria-current", "page");
    else nav.removeAttribute("aria-current");
  }
  if (!resetFocus && focus) restoreFocus(root, focus, $("page-heading"));
  if (selection && document.activeElement.id === active.id) document.activeElement.setSelectionRange(...selection);
  drawIcons(root);
  drawGraph();
}

function renderBottom() {
  const model = state.bottom;
  const panel = $("bottom-panel");
  const oldTab = panel.dataset.tab;
  const active = document.activeElement;
  const inPanel = panel.contains(active);
  const focus = ($("bottom-tabs").contains(active) || inPanel) ? focusKey(active) : null;
  const followActivity = oldTab === "activity" && panel.scrollHeight - panel.scrollTop - panel.clientHeight < 5;
  if (oldTab && !panel.hidden) model.scroll[oldTab] = panel.scrollTop;
  const problems = state.runs.filter(runProblem).length;
  const labels = { ...tabNames, problems: problems ? `Problems <span class="count">${problems}</span>` : "Problems" };
  $("bottom-tabs").innerHTML = tabs(labels, model.tab, "bottom", (id) => id === "problems" && problems ? `Problems (${problems})` : tabNames[id]);
  for (const tab of $("bottom-tabs").children) tab.setAttribute("aria-controls", "bottom-panel");
  panel.hidden = !model.open;
  $("bottom-divider").hidden = !model.open;
  $("collapse").hidden = !model.open;
  panel.dataset.tab = model.tab;
  panel.setAttribute("aria-labelledby", `bottom-${model.tab}`);
  const activeRuns = state.runs.filter(hasWork).length;
  $("run-summary").innerHTML = `<span class="status-dot" aria-hidden="true"></span>${activeRuns ? `${activeRuns} ${activeRuns === 1 ? "run" : "runs"} in progress` : "Library idle"}`;
  if (model.open) {
    const html = bottomContent(model.tab);
    if (panel.innerHTML !== html) panel.innerHTML = html;
    setBottomHeight(model.height, false);
    panel.scrollTop = model.tab === "activity" && followActivity && oldTab === model.tab ? panel.scrollHeight : model.scroll[model.tab] || 0;
  }
  if (focus) restoreFocus(inPanel ? panel : $("bottom-tabs"), focus, $(`bottom-${model.tab}`));
}

function setListWidth(width, remember = true) {
  const divider = $("list-divider");
  if (!divider) return;
  const viewport = document.documentElement.clientWidth;
  const fraction = viewport <= 560 ? .37 : viewport <= 800 ? .28 : viewport <= 1140 ? .29 : .38;
  const max = Math.floor(Math.min(viewport * fraction, $("destination").clientWidth - (viewport <= 560 ? 180 : 320)));
  const min = Math.max(55, Math.min(max, viewport > 800 ? 220 : 120));
  const size = Math.max(min, Math.min(width, max));
  if (remember) state.widths[state.destination] = size;
  document.documentElement.style.setProperty("--list-width", `${size}px`);
  divider.setAttribute("aria-valuemin", min);
  divider.setAttribute("aria-valuemax", Math.max(min, max));
  divider.setAttribute("aria-valuenow", size);
  divider.setAttribute("aria-valuetext", `${size} pixels wide`);
}

function setBottomHeight(height, remember = true) {
  const max = Math.max(140, Math.floor(document.body.clientHeight * .48));
  const size = Math.min(Math.max(140, height), max);
  if (remember) state.bottom.height = size;
  document.documentElement.style.setProperty("--bottom-height", `${size}px`);
  const divider = $("bottom-divider");
  divider.setAttribute("aria-valuemin", "140");
  divider.setAttribute("aria-valuemax", max);
  divider.setAttribute("aria-valuenow", size);
  divider.setAttribute("aria-valuetext", `${size} pixels high`);
}

function openDialog(title, body, options = {}) {
  const alreadyOpen = dialog.open;
  if (!alreadyOpen) dialogReturn = focusKey(document.activeElement);
  dialog.classList.toggle("settings-dialog", Boolean(options.settings));
  dialog.style.width = options.wide ? "min(1020px, calc(100vw - 32px))" : "";
  dialog.innerHTML = `<header class="dialog-header"><h2 id="dialog-title">${title}</h2>
    ${button("Close", "close-dialog", 'id="close-dialog"')}</header><div class="dialog-body">${body}</div>`;
  if (!alreadyOpen) dialog.showModal();
  if (options.focus) $(options.focus)?.focus({ preventScroll: true });
  else (dialog.querySelector("[autofocus]") || $("close-dialog")).focus();
}

function settingsField(key, label) {
  return select(`settings-${key}`, label, { [local]: local, [remote]: remote }, state.settings[key]);
}

function renderSettings(focus, scroll) {
  const model = state.settings;
  let content;
  if (model.tab === "ai") {
    content = `<div class="card"><h3>Task backends</h3>
      ${Object.entries(tasks).map(([key, name]) => settingsField(key, name)).join("")}
      ${settingsField("apply", "Backend for all three tasks")}
        <div>${button("Apply to all tasks", "apply-backend", 'id="apply-backend"')}</div></div>
      <p class="muted">A remote backend receives the data it needs for each assigned task.</p>
      ${check("settings-tools", "Allow backend modes that read files or run commands", model.tools)}
      <p class="muted">These modes can access files or run commands with your account’s permissions.</p>`;
  } else if (model.tab === "web") {
    const providers = { Off: "Off", "Demo provider": "Demo provider" };
    content = `${select("settings-text", "Text search provider", providers, model.text)}
      ${select("settings-visual", "Visual search provider", providers, model.visual)}
      <p class="muted">Visual search can send a crop or a whole image to its selected provider.</p>`;
  } else if (model.tab === "shortcuts") {
    content = `<p id="shortcut-notice" class="shortcut-error" role="status"></p>${shortcutsTable()}`;
  } else {
    content = `<label class="field" for="settings-limit"><span>Call limit</span>
      <input type="number" id="settings-limit" min="0" max="100000" value="${model.limit}" required></label>
      <p class="muted">Each paid AI call and web search uses one unit of the allowance per import or update. Existing runs keep their original allowance.</p>`;
  }
  const categories = Object.entries(settingsNames).map(([id, name]) => {
    const selected = id === model.tab;
    return button(`${bitmapIcon(id)}<span>${name}</span>`, "settings-tab",
      `id="settings-tab-${id}" data-value="${id}" role="tab" aria-controls="settings-tab-panel" aria-selected="${selected}" tabindex="${selected ? 0 : -1}"`);
  }).join("");
  openDialog("Settings", `<div class="settings-sidebar" role="tablist" aria-orientation="vertical" aria-label="Settings categories">${categories}</div>
    <section class="settings-pane ${model.tab === "shortcuts" ? "settings-shortcuts" : ""}" role="tabpanel" id="settings-tab-panel" aria-labelledby="settings-tab-${model.tab}">
      <h2 id="settings-category-title">${settingsNames[model.tab]}</h2>
      ${model.tab === "shortcuts" ? content : `<div class="stack settings-controls">${content}</div>`}
    </section>`, { settings: true, focus: focus || `settings-tab-${model.tab}` });
  if (scroll) dialog.querySelector(".shortcut-table-scroll")?.scrollTo(...scroll);
}

function renderTransfer(run) {
  const candidates = transferCandidates.filter((candidate) => available(photoById(candidate.from)) && available(photoById(candidate.to)));
  const outstanding = candidates.filter((candidate) => !run.transfer[candidate.to]);
  openDialog("Review moves and copies", `<p>Review the evidence before recording transfers between accounts.</p>
    ${outstanding.some((candidate) => candidate.clear) ? `<div class="actions">
      ${button("Record clear matches as moves", "transfer-batch", `data-id="${run.id}" data-value="Move"`)}
      ${button("Record clear matches as copies", "transfer-batch", `data-id="${run.id}" data-value="Copy"`)}</div>` : ""}
    ${candidates.map((candidate) => {
      const source = photoById(candidate.from);
      const target = photoById(candidate.to);
      const record = run.transfer[candidate.to];
      return `<div class="transfer-item"><h3>${escape(target.title)}</h3>
        ${details([["Source", accountNames[source.account]], ["Destination", accountNames[target.account]], ["Evidence", candidate.evidence]])}
        ${badge(record ? `Recorded ${record.toLowerCase()}` : candidate.clear ? "Clear match" : "Needs individual review", candidate.clear || record ? "owner" : "warning")}
        ${record ? "" : `<div class="actions">${["Move", "Copy"].map((kind) =>
          button(`Record ${kind.toLowerCase()}`, "transfer-one", `data-id="${run.id}" data-item="${candidate.to}" data-value="${kind}"`)).join("")}</div>`}
      </div>`;
    }).join("")}`);
}

function confirmTransfer(run, candidate, kind) {
  const source = photoById(candidate.from);
  const target = photoById(candidate.to);
  source.historical = kind === "Move";
  const transfer = { kind, from: source.account, to: target.account };
  source.transfer = transfer;
  target.transfer = transfer;
  run.transfer[candidate.to] = kind;
  log(`${kind} recorded for ${target.title}.`, run, "Info", true);
}

function renderDemo() {
  openDialog("Demo scenarios", `<p>Load synthetic data to review a workflow. Loading a scenario resets the sample library and runs.</p>
    <div class="stack">
      ${button("Sample library", "scenario", 'data-value="library"')}
      ${button("Empty library · first Takeout import", "scenario", 'data-value="empty"')}
      ${button("Running update · source and analysis", "scenario", 'data-value="running"')}
      ${button("Import · call allowance reached", "scenario", 'data-value="limit"')}
      ${button("Ask · supporting photos only", "scenario", 'data-value="photos"')}
      ${button("Search · failed request and retry", "scenario", 'data-value="failed"')}
    </div>`);
}

function loadScenario(scenario) {
  Object.values(state.queryTimers).forEach(clearTimeout);
  photos.splice(0, photos.length, ...JSON.parse(initialPhotos));
  state.present = new Set(scenario === "empty" ? [] : photos.map((photo) => photo.id));
  if (scenario === "empty") {
    for (const photo of photos) {
      delete photo.position;
      delete photo.historical;
      delete photo.transfer;
    }
  }
  state.removed.clear();
  state.corrections = new Map(scenario === "empty" ? [] : [["sunrise", { place: ownerLocation }]]);
  state.imported = new Set(scenario === "empty" ? [] : Object.keys(accountNames));
  state.viewer = { open: false, account: "travel", item: null, unclear: false };
  state.search = {
    find: { input: "Jeju coast", terms: "Jeju coast", account: "all", historical: false, item: "sunrise", status: scenario === "failed" ? "failed" : "ready" },
    ask: { input: "", terms: "", account: "all", historical: false, status: "idle" }
  };
  state.browse = { item: "sunrise", account: "all", historical: false, order: "capture", removed: false };
  state.graph = { photo: "sunrise", node: "photo", relationship: "location" };
  state.setup = { account: "", export: "" };
  state.selectedRun = { import: null, update: null };
  state.runs = [];
  state.logs = [];
  state.scroll = {};
  state.bottom = { open: false, tab: "activity", height: 222, scroll: {} };
  state.mode = "find";
  state.destination = "search";
  if (scenario !== "empty") {
    const seed = makeRun("import", "travel", sampleExports.travel, { status: "complete", committed: 3, analyzed: 3, calls: 3, limit: 12 });
    makeRun("import", "personal", sampleExports.personal, { status: "complete", committed: 5, analyzed: 5, calls: 5, limit: 12 });
    log("Sample Takeout imports complete. The library is ready to search.", seed);
  }
  if (scenario === "running") {
    const run = makeRun("update", "travel", viewerItems.travel, { committed: 2, analyzed: 0, limit: Math.max(1, state.settings.limit), holdUntil: Date.now() + 12000 });
    state.viewer.item = "sunrise";
    state.destination = "update";
    state.selectedRun.update = run.id;
    log("Update started for travel@example.com. Two items are waiting for analysis.", run, "Info");
  } else if (scenario === "limit") {
    const run = makeRun("import", "travel", sampleExports.travel, { status: "complete", committed: 3, analyzed: 1, limit: 1, calls: 1 });
    log("Call allowance reached in the Travel import.", run, "Warning");
    state.destination = "import";
    state.selectedRun.import = run.id;
    state.bottom.open = true;
    state.bottom.tab = "problems";
  } else if (scenario === "photos") {
    state.mode = "ask";
    state.search.ask = { input: "Jeju sunrise", terms: "Jeju sunrise", account: "all", historical: false, status: "ready", outcome: "photos" };
  }
  $("destination").removeAttribute("data-view");
  $("bottom-panel").hidden = true;
  delete $("bottom-panel").dataset.tab;
  renderDestination({ resetFocus: true });
  renderBottom();
}

function renderCorrection(photo) {
  openDialog("Correct details", `<form class="stack" id="correction-form" data-id="${photo.id}">
    <p>Owner corrections are authoritative. Conflicting AI findings remain visible as evidence.</p>
    <label class="field"><span>Location</span><input name="place" value="${escape(effective(photo, "place"))}" required autofocus></label>
    <label class="field"><span>Capture date and time</span><input name="time" type="datetime-local" value="${effective(photo, "time")}"></label>
    <label class="field"><span>Description</span><input name="description" value="${escape(effective(photo, "description"))}" required></label>
    <div class="actions"><button class="primary" type="submit">Save correction</button>${button("Cancel", "close-dialog")}</div>
  </form>`);
}


function navigate(destination, key = null) {
  state.viewer.open = false;
  state.destination = destination;
  renderDestination({ resetFocus: true });
  restoreFocus($("destination"), key, $(`nav-${destination}`));
}

function toggleGoogle() {
  const viewer = state.viewer;
  if (!viewer.open) {
    state.browserReturn = focusKey(document.activeElement);
    viewer.open = true;
    renderDestination({ resetFocus: true });
    $("close-google").focus();
  } else {
    viewer.open = false;
    renderDestination({ resetFocus: true });
    restoreFocus(document, state.browserReturn, $("google"));
  }
}

function query(model, retry = false) {
  const mode = state.mode;
  clearTimeout(state.queryTimers[mode]);
  model.terms = model.input.trim();
  delete model.similar;
  delete model.outcome;
  model.status = "working";
  renderDestination();
  state.queryTimers[mode] = setTimeout(() => {
    model.status = !retry && model.terms.toLowerCase() === "simulate failure" ? "failed" : "ready";
    if (retry && model.terms.toLowerCase() === "simulate failure") model.terms = model.input = "Jeju coast";
    if (mode === "find") {
      const matches = searchMatches(model);
      model.item = lookupSelection(model, matches)?.id || matches[0]?.id;
      model.selectionNotice = "";
    }
    if (state.destination === "search" && mode === state.mode && !state.viewer.open) renderDestination();
    $("announcement").textContent = model.status === "failed" ? "Request failed." : `${searchMatches(model).length} matching photos.`;
  }, 520);
}

function validateSelection() {
  for (const [model, list] of [
    [state.search.find, searchMatches(state.search.find)], [state.browse, currentPhotos(state.browse)]
  ]) {
    if (model.item && !lookupSelection(model, list)) {
      model.selectionNotice = "The previous item is outside this view. Select a visible item to continue.";
      model.item = null;
    }
  }
}

function openRun(run) {
  state.selectedRun[run.kind] = run.id;
  navigate(run.kind, { id: "page-heading" });
}

function startUpdate() {
  const viewer = state.viewer;
  if (!viewer.item || !state.imported.has(viewer.account)) return;
  const list = viewerItems[viewer.account];
  const index = list.indexOf(viewer.item);
  const run = makeRun("update", viewer.account, list.slice(index), { startPosition: index + 1, holdUntil: Date.now() + 2500 });
  log(`Update started for ${accountNames[run.account]}.`, run, "Info", true);
  openRun(run);
  renderBottom();
}

function beginImport() {
  const account = importAccount();
  const archive = state.setup.export;
  if (!account || !archive) return;
  const run = makeRun("import", account, sampleExports[account], { export: archive, holdUntil: Date.now() + 2500 });
  log(`Import started for ${accountNames[account]}.`, run, "Info", true);
  openRun(run);
  renderBottom();
}

function changeRun(run, action) {
  if (action === "run-analysis") {
    run.analysisPaused = !run.analysisPaused;
    log(run.analysisPaused ? "Analysis paused." : "Analysis resumed.", run, "Info", true);
  } else {
    const next = { "run-pause": "paused", "run-resume": "running", "run-stop": "stopped" }[action];
    run.status = next;
    if (next === "stopped") run.block = "";
    log(`${kindLabel[run.kind]} ${next === "running" ? "resumed" : next}.`, run, next === "paused" ? "Warning" : "Info", true);
  }
  renderDestination();
  renderBottom();
}

function updateViewerAccount(account, unclear) {
  if (account !== state.viewer.account) state.viewer.item = null;
  state.viewer.account = account;
  state.viewer.unclear = unclear;
  for (const run of state.runs.filter((item) => item.kind === "update")) {
    if ((run.status === "running" || run.status === "paused") && (account !== run.account || unclear)) {
      run.status = "paused";
      run.block = `Open Google Photos as ${accountNames[run.account]} to resume the update.`;
      log(run.block, run, "Warning", true);
    } else if (run.block && account === run.account && !unclear) {
      run.block = "";
      log("The update can resume with the required account.", run, "Info", true);
    }
  }
  renderDestination();
  renderBottom();
}

function correctGraphSelection(node, edge) {
  state.graph.node = node;
  state.graph.relationship = edge;
  renderDestination();
}

const actions = {
  navigate: ({ value }) => navigate(value),
  google: toggleGoogle,
  settings: () => renderSettings(),
  demo: renderDemo,
  "close-dialog": () => dialog.close(),
  scenario: ({ value }) => { dialog.close(); loadScenario(value); },
  mode: ({ value }) => {
    state.mode = value;
    renderDestination({ resetFocus: true });
    $(`mode-${value}`).focus();
  },
  bottom: ({ value }) => {
    state.bottom.tab = value;
    state.bottom.open = true;
    renderBottom();
    $(`bottom-${value}`).focus();
  },
  collapse: () => {
    state.bottom.open = false;
    renderBottom();
    $(`bottom-${state.bottom.tab}`).focus();
  },
  item: ({ id }) => {
    const model = state.destination === "browse" ? state.browse : state.search.find;
    model.item = id;
    model.selectionNotice = "";
    if (state.destination === "browse") model.removed = false;
    $("content-pane").scrollTop = 0;
    renderDestination();
  },
  similar: ({ id }) => {
    const model = state.search.find;
    Object.assign(model, { account: "all", similar: id, status: "ready", input: "", terms: "", selectionNotice: "" });
    model.item = searchMatches(model)[0]?.id;
    state.mode = "find";
    navigate("search", { id: "query" });
  },
  "clear-similar": () => {
    const model = state.search.find;
    delete model.similar;
    model.status = "idle";
    renderDestination();
    $("query").focus();
  },
  "retry-query": () => {
    query(state.search[state.mode], true);
    $("query").focus();
  },
  evidence: ({ id }) => {
    const photo = photoById(id);
    openDialog("Photo evidence", itemDetails(photo, "evidence"), { wide: true });
  },
  correct: ({ id }) => renderCorrection(photoById(id)),
  remove: ({ id }) => {
    const photo = photoById(id);
    openDialog("Remove from library…", `<p>Remove <strong>${escape(photo.title)}</strong> from the local library?</p>
      <p>Removal clears its local analysis and corrections. The item stays in Google Photos.</p>
      <div class="actions">${button("Cancel", "close-dialog", 'autofocus class="primary"')}
      ${button("Remove from library", "confirm-remove", `data-id="${id}" class="confirm"`)}</div>`);
  },
  "confirm-remove": ({ id }) => {
    const photo = photoById(id);
    state.removed.add(id);
    state.present.delete(id);
    state.corrections.delete(id);
    log(`${photo.title} was removed from the local library.`, null, "Info", true);
    validateSelection();
    dialog.close();
    renderDestination();
    renderBottom();
  },
  "toggle-removed": () => {
    state.browse.removed = !state.browse.removed;
    renderDestination({ resetFocus: true });
    $(state.browse.removed ? "back-browse" : "removed-items").focus();
  },
  allow: ({ id }) => {
    state.removed.delete(id);
    log(`${photoById(id).title} is eligible for reimport.`, null, "Info", true);
    renderDestination();
    renderBottom();
  },
  "show-graph": ({ id }) => {
    state.graph = { photo: id, node: "photo", relationship: "location" };
    const target = `node-media-${id}`;
    navigate("graph", { id: target });
    $(target)?.scrollIntoView({ block: "nearest" });
  },
  "show-browse": ({ id }) => {
    const photo = photoById(id);
    if (!available(photo)) return;
    const model = state.browse;
    if (model.account !== "all" && model.account !== photo.account) model.account = photo.account;
    if (photo.historical) model.historical = true;
    Object.assign(model, { item: id, removed: false, selectionNotice: "" });
    const target = `item-${id}`;
    navigate("browse", { id: target });
    $(target)?.scrollIntoView({ block: "nearest" });
  },
  "graph-media": ({ id }) => {
    if (state.graph.photo !== id) state.graph.relationship = "location";
    state.graph.photo = id;
    correctGraphSelection("photo", state.graph.relationship);
  },
  node: ({ value }) => correctGraphSelection(value, value),
  edge: ({ value }) => correctGraphSelection("photo", value),
  relationship: ({ value }) => correctGraphSelection(state.graph.node, value),
  "choose-takeout": () => $("takeout").click(),
  "start-import": beginImport,
  "start-update": () => {
    if (state.viewer.unclear) {
      openDialog("Confirm source account", `<p>Is ${accountNames[state.viewer.account]} the account open in Google Photos?</p>
      <div class="actions">${button("Cancel", "close-dialog", "autofocus")}
      ${button("Confirm and start update", "confirm-account", 'class="primary"')}</div>`);
    } else startUpdate();
  },
  "confirm-account": () => { dialog.close(); state.viewer.unclear = false; startUpdate(); },
  "new-run": () => {
    state.selectedRun[state.destination] = null;
    renderDestination();
  },
  "view-run": ({ id }) => openRun(runById(id)),
  "viewer-item": ({ id }) => {
    state.viewer.item = id;
    renderDestination({ resetFocus: true });
    ($("viewer-next").disabled ? $("viewer-timeline") : $("viewer-next")).focus();
  },
  "viewer-next": () => {
    const list = viewerItems[state.viewer.account];
    state.viewer.item = list[list.indexOf(state.viewer.item) + 1];
    renderDestination();
    if ($("viewer-next").disabled) $("viewer-timeline").focus();
  },
  "viewer-timeline": () => {
    const id = state.viewer.item;
    state.viewer.item = null;
    renderDestination({ resetFocus: true });
    $(`viewer-${id}`).focus();
  },
  "settings-tab": ({ value }) => {
    state.settings.tab = value;
    renderSettings();
  },
  "edit-shortcuts": editShortcuts,
  "add-shortcut": editShortcuts,
  "remove-shortcut": ({ id, index }) => {
    const action = appActions.find((candidate) => candidate.id === id);
    const remaining = currentShortcuts(action).filter((_, position) => position !== Number(index));
    const conflict = updateShortcuts(action, remaining);
    if (conflict) $("shortcut-notice").textContent = conflict;
  },
  "record-shortcut": ({ index }) => {
    shortcutDraft.recording = Number(index);
    shortcutDraft.message = "";
    renderShortcutEditor(Number(index) === shortcutDraft.bindings.length ? "add-shortcut" : `record-${index}`);
  },
  "delete-shortcut": ({ index }) => {
    shortcutDraft.bindings.splice(Number(index), 1);
    shortcutDraft.recording = null;
    shortcutDraft.message = "";
    renderShortcutEditor("add-shortcut");
  },
  "apply-shortcuts": () => {
    const { action, bindings } = shortcutDraft;
    const conflict = updateShortcuts(action, bindings);
    if (conflict) {
      shortcutDraft.message = conflict;
      renderShortcutEditor("apply-shortcuts");
    }
  },
  "cancel-shortcuts": () => $("shortcut-editor").close(),
  "reset-shortcuts": ({ id }) => {
    const action = appActions.find((candidate) => candidate.id === id);
    const conflict = updateShortcuts(action, action.factory);
    if (conflict) $("shortcut-notice").textContent = conflict;
  },
  "apply-backend": () => {
    for (const task of Object.keys(tasks)) state.settings[task] = state.settings.apply;
    renderSettings();
    $("apply-backend").focus();
    $("announcement").textContent = "Backend applied to all three tasks.";
  },
  transfer: ({ id }) => renderTransfer(runById(id)),
  "transfer-batch": ({ id, value }) => {
    const run = runById(id);
    for (const candidate of transferCandidates) {
      if (candidate.clear && !run.transfer[candidate.to] && available(photoById(candidate.from)) && available(photoById(candidate.to))) {
        confirmTransfer(run, candidate, value);
      }
    }
    validateSelection();
    renderTransfer(run);
    renderBottom();
  },
  "transfer-one": ({ id, item, value }) => {
    const run = runById(id);
    confirmTransfer(run, transferCandidates.find((candidate) => candidate.to === item), value);
    validateSelection();
    renderTransfer(run);
    renderBottom();
  }
};
for (const action of ["run-pause", "run-resume", "run-stop", "run-analysis"]) {
  actions[action] = ({ id }) => changeRun(runById(id), action);
}

// Contexts that can share a focused window also share a shortcut namespace.
const shortcutTargets = {
  find_photos: { run: () => openSearchMode("find") },
  ask_a_question: { run: () => openSearchMode("ask") },
  open_browse: { selector: "#nav-browse" },
  open_graph: { selector: "#nav-graph" },
  open_import: { selector: "#nav-import" },
  open_update_library: { selector: "#nav-update" },
  open_google_photos: { selector: "#google", available: () => !state.viewer.open },
  close_google_photos: { selector: "#close-google", views: ["viewer"] },
  show_activity: { selector: "#bottom-activity" },
  show_progress: { selector: "#bottom-progress" },
  show_problems: { selector: "#bottom-problems" },
  collapse_bottom_pane: { selector: "#collapse" },
  view_progress: { selector: '#bottom-panel [data-action="view-run"]' },
  find_similar_photos: { selector: "#similar", views: ["search-find", "browse"] },
  remove_from_library: { selector: "#remove", views: ["search-find", "browse"] },
  open_removed_items: { selector: "#removed-items", views: ["browse"] },
  allow_reimport: { selector: '#destination [data-action="allow"]', views: ["removed"] },
  new_import: { selector: "#new-run", available: () => state.destination === "import", views: ["import-setup", "import-run"] },
  start_import: { selector: "#start-import", views: ["import-setup"] },
  new_update: { selector: "#new-run", available: () => state.destination === "update", views: ["update-setup", "update-run"] },
  start_update: { selector: "#start-update", views: ["update-setup"] },
  pause_run: { selector: '#destination [data-action="run-pause"]', views: ["import-run", "update-run"] },
  resume_run: { selector: '#destination [data-action="run-resume"]', views: ["import-run", "update-run"] },
  stop_run: { selector: '#destination [data-action="run-stop"]', views: ["import-run", "update-run"] },
  review_moves_and_copies: { selector: "#transfer", views: ["import-run", "update-run"] }
};

function openSearchMode(mode) {
  state.mode = mode;
  navigate("search", { id: "query" });
}

function dispatchShortcut(event) {
  if (event.repeat || event.isComposing || event.defaultPrevented) return false;
  const binding = shortcutFromEvent(event);
  if (!binding) return false;
  for (const action of appActions) {
    if (!currentShortcuts(action).includes(binding)) continue;
    if (action.id === "open_settings") {
      if (!dialog.open) renderSettings();
      else if (dialog.classList.contains("settings-dialog")) $("close-dialog").focus();
      else return false;
    } else {
      if (dialog.open) return false;
      const route = shortcutTargets[action.id];
      if (route.available && !route.available()) continue;
      if (route.run) route.run();
      else {
        const controls = [...document.querySelectorAll(route.selector)].filter((control) =>
          !control.disabled && control.getClientRects().length);
        const target = controls.includes(event.target) ? event.target : controls.length === 1 ? controls[0] : null;
        if (!target) continue;
        target.click();
      }
    }
    event.preventDefault();
    return true;
  }
  return false;
}

document.addEventListener("click", (event) => {
  const control = event.target.closest("button[data-action], a[data-action]");
  if (control && !control.disabled) {
    if (control.tagName === "A") event.preventDefault();
    actions[control.dataset.action]?.(control.dataset);
  }
});

document.addEventListener("input", (event) => {
  if (event.target.id === "query") state.search[state.mode].input = event.target.value;
  if (event.target.id === "import-account") {
    state.setup.account = event.target.value;
    updateImportControls();
  }
  if (event.target.id === "settings-limit" && event.target.validity.valid) state.settings.limit = event.target.valueAsNumber;
});

document.addEventListener("change", ({ target }) => {
  const model = state.destination === "browse" ? state.browse : state.search[state.mode];
  switch (target.id) {
    case "account-filter":
      model.account = target.value;
      validateSelection();
      renderDestination();
      break;
    case "historical-filter":
      model.historical = target.checked;
      validateSelection();
      renderDestination();
      break;
    case "timeline-order":
      state.browse.order = target.value;
      if (target.value === "viewer" && state.browse.account === "all") {
        state.browse.account = photoById(state.browse.item)?.account || "travel";
      }
      validateSelection();
      renderDestination();
      break;
    case "takeout": {
      const archive = target.files[0]?.name;
      if (!archive) break;
      if (!/\.(zip|tgz|tar\.gz)$/i.test(archive)) {
        $("takeout-name").textContent = state.setup.export ?
          `Choose a Takeout archive. Still selected: ${state.setup.export}` : "Choose a ZIP or TAR.GZ archive.";
        break;
      }
      state.setup.export = archive;
      $("takeout-name").textContent = archive;
      updateImportControls();
      break;
    }
    case "viewer-account":
      updateViewerAccount(target.value, false);
      break;
    case "viewer-unclear":
      updateViewerAccount(state.viewer.account, target.checked);
      break;
    default: {
      const name = target.id.replace(/^settings-/, "");
      if (target.id.startsWith("settings-") && name in state.settings && name !== "limit") {
        state.settings[name] = target.type === "checkbox" ? target.checked : target.value;
      }
    }
  }
});

document.addEventListener("submit", (event) => {
  const form = event.target;
  if (form.id === "query-form") {
    event.preventDefault();
    query(state.search[state.mode]);
  } else if (form.id === "correction-form") {
    event.preventDefault();
    state.corrections.set(form.dataset.id, Object.fromEntries(new FormData(form)));
    log("Owner correction saved.", null, "Info", true);
    validateSelection();
    dialog.close();
    renderDestination();
    renderBottom();
  }
});

dialog.addEventListener("close", () => {
  if (!dialog.open) restoreFocus(document, dialogReturn, $("page-heading"));
});

$("shortcut-editor").addEventListener("close", () => {
  if ($("shortcut-editor").open || !shortcutDraft) return;
  $(`current-${shortcutDraft.action.id}`)?.focus({ preventScroll: true });
  shortcutDraft = null;
});

function resizeWithKey(event, divider) {
  const horizontal = divider.id === "bottom-divider";
  const keys = horizontal ? { ArrowUp: 16, ArrowDown: -16 } : { ArrowRight: 16, ArrowLeft: -16 };
  if (!(event.key in keys) && !["Home", "End"].includes(event.key)) return;
  event.preventDefault();
  const value = event.key === "Home" ? Number(divider.getAttribute("aria-valuemin")) :
    event.key === "End" ? Number(divider.getAttribute("aria-valuemax")) :
      Number(divider.getAttribute("aria-valuenow")) + keys[event.key];
  (horizontal ? setBottomHeight : setListWidth)(value);
}

document.addEventListener("keydown", (event) => {
  const target = event.target;
  if ($("shortcut-editor").open) {
    finishShortcutEdit(event);
    return;
  }
  if (target.id === "query" && event.key === "Enter" && !event.isComposing) {
    event.preventDefault();
    target.form.requestSubmit();
    return;
  }
  if (dispatchShortcut(event)) return;
  if (target.getAttribute("role") === "separator") {
    resizeWithKey(event, target);
    return;
  }
  const group = target.closest('[role="tablist"]');
  const vertical = group?.getAttribute("aria-orientation") === "vertical";
  const previousKey = vertical ? "ArrowUp" : "ArrowLeft";
  const nextKey = vertical ? "ArrowDown" : "ArrowRight";
  if (group && [previousKey, nextKey, "Home", "End"].includes(event.key)) {
    const buttons = [...group.querySelectorAll('[role="tab"]')];
    const index = buttons.indexOf(target);
    if (index < 0) return;
    event.preventDefault();
    const next = event.key === "Home" ? 0 : event.key === "End" ? buttons.length - 1 :
      (index + buttons.length + (event.key === nextKey ? 1 : -1)) % buttons.length;
    buttons[next].click();
  }
  if (target.hasAttribute("data-list-row") && ["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) {
    const rows = [...target.parentElement.querySelectorAll("[data-list-row]")];
    const index = rows.indexOf(target);
    const next = event.key === "Home" ? 0 : event.key === "End" ? rows.length - 1 :
      Math.max(0, Math.min(index + (event.key === "ArrowDown" ? 1 : -1), rows.length - 1));
    event.preventDefault();
    rows[next].focus();
  }
});

document.addEventListener("pointerdown", (event) => {
  const divider = event.target.closest(".divider");
  if (!divider || event.button !== 0) return;
  const horizontal = divider.id === "bottom-divider";
  drag = { divider, horizontal, start: horizontal ? event.clientY : event.clientX, size: Number(divider.getAttribute("aria-valuenow")) };
  divider.focus({ preventScroll: true });
  divider.setPointerCapture(event.pointerId);
  divider.classList.add("dragging");
  event.preventDefault();
});

document.addEventListener("pointermove", (event) => {
  if (!drag) return;
  const delta = drag.horizontal ? drag.start - event.clientY : event.clientX - drag.start;
  (drag.horizontal ? setBottomHeight : setListWidth)(drag.size + delta);
  drawGraph();
});

for (const name of ["pointerup", "pointercancel", "lostpointercapture"]) {
  document.addEventListener(name, () => {
    drag?.divider.classList.remove("dragging");
    drag = null;
  });
}

window.addEventListener("resize", () => {
  setListWidth(state.widths[state.destination] || 340, false);
  if (state.bottom.open) setBottomHeight(state.bottom.height, false);
  drawGraph();
});

const iconPaths = {
  search: "M15 15l5 5 M17 11a6 6 0 1 1-12 0a6 6 0 1 1 12 0z",
  browse: "M4 5h16v14H4z M4 15l5-5 5 5 2-2 4 4 M16 8h.1",
  graph: "M9 11l6-4 M9 13l6 4 M9 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0z M21 5a3 3 0 1 1-6 0a3 3 0 1 1 6 0z M21 19a3 3 0 1 1-6 0a3 3 0 1 1 6 0z",
  import: "M12 3v11 M8 10l4 4 4-4 M4 15v5h16v-5",
  update: "M20 11a8 8 0 0 0-14-5L3 9 M3 4v5h5 M4 13a8 8 0 0 0 14 5l3-3 M21 20v-5h-5",
  settings: "M10 3h4l.5 2.5 2 .9 2.3-.9 2.1 3.6-1.8 1.5v2.8l1.8 1.5-2.1 3.6-2.3-.9-2 .9L14 21h-4l-.5-2.5-2-.9-2.3.9-2.1-3.6 1.8-1.5v-2.8L3.1 9.1l2.1-3.6 2.3.9 2-.9z M15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0z"
};

function drawIcons(root = document) {
  for (const element of root.querySelectorAll("[data-icon]:empty")) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 48;
    const ctx = canvas.getContext("2d");
    ctx.scale(2, 2);
    ctx.strokeStyle = element.closest("#navigation") ? "#c2b2ff" : getComputedStyle(element).color;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.lineWidth = 1.65;
    ctx.stroke(new Path2D(iconPaths[element.dataset.icon]));
    element.append(canvas);
  }
}

$("navigation").innerHTML = Object.entries(destinations).map(([key, label]) =>
  button(`${icon(key)}${label}`, "navigate", `id="nav-${key}" data-value="${key}"`)).join("");
loadScenario("library");
drawIcons();
setInterval(tick, 1700);
