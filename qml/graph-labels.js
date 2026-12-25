.pragma library

function relationKeys() {
    return ["next", "similarity", "depicts", "shows_activity", "taken_during", "taken_at", "took_place_at", "located_in", "made_by", "captured_on", "has_theme"]
}

/// Filters that hide one kind of line each, by their key in the saved filters.
function flagKeys() {
    return ["next", "similarity", "concepts"]
}

function filterKeys() {
    return relationKeys().concat("concepts")
}

function categoryKeys() {
    return ["thing", "people", "activity", "event", "place", "date", "theme"]
}

function relation(kind) {
    switch (kind) {
    case "next": return qsTr("Observed Next")
    case "similarity": return qsTr("Similarity")
    case "depicts": return qsTr("Depicts")
    case "shows_activity": return qsTr("Shows activity")
    case "taken_during": return qsTr("Taken during")
    case "taken_at": return qsTr("Taken at")
    case "took_place_at": return qsTr("Took place at")
    case "located_in": return qsTr("Located in")
    case "made_by": return qsTr("Made by")
    case "captured_on": return qsTr("Captured on")
    case "has_theme": return qsTr("Has theme")
    case "concept": return qsTr("Is a kind of")
    case "concepts": return qsTr("Concepts")
    default: return qsTr("Relationship")
    }
}

/// The caption of one line. A photo's line to a concept has the label that puts it there.
function line(edge) {
    return edge?.kind === "concept" && edge.label ? edge.label : relation(edge?.kind)
}

function category(kind) {
    switch (kind) {
    case "photo": return qsTr("Photo")
    case "video": return qsTr("Video")
    case "thing": return qsTr("Thing")
    case "people": return qsTr("Person")
    case "activity": return qsTr("Activity")
    case "event": return qsTr("Event")
    case "place": return qsTr("Place")
    case "date": return qsTr("Date")
    case "theme": return qsTr("Theme")
    case "concept": return qsTr("Concept")
    default: return qsTr("Entity")
    }
}

function icon(kind) {
    switch (kind) {
    case "people": return "●"
    case "activity": return "↗"
    case "event": return "◆"
    case "place": return "▼"
    case "date": return "▦"
    case "theme": return "✦"
    case "concept": return "◎"
    default: return "■"
    }
}

function tint(kind) {
    switch (kind) {
    case "people": return "#bba4fc"
    case "activity": return "#92d7b4"
    case "event": return "#f2b68b"
    case "place": return "#85cce1"
    case "date": return "#e7cb89"
    case "theme": return "#e0aacf"
    case "concept": return "#a9c3f5"
    default: return "#b6c3d4"
    }
}

function title(node) {
    return node?.title || node?.time || category(node?.kind ?? "")
}

function status(origin, provisional, restored) {
    if (restored)
        return qsTr("Restored by you")
    if (origin === "owner")
        return qsTr("Owner correction · authoritative")
    if (provisional)
        return qsTr("Provisional finding")
    return origin === "review" ? qsTr("Reviewed finding") : qsTr("AI finding")
}
