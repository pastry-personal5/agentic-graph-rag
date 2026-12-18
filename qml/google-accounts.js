.pragma library

// Presentation only. The controller expands Gmail names at import submission.
function display(address) {
    const value = String(address ?? "").trim()
    return /^[^@\s]+@gmail\.com$/i.test(value) ? value.slice(0, -10) : value
}

function displayRows(rows) {
    return rows.map(row => Object.assign({}, row, {address: display(row.address)}))
}

function suggestion(input, history) {
    if (input === "" || input.trim() !== input)
        return ""
    const prefix = input.toLowerCase()
    const candidates = history.map(address => input.includes("@") ? address.trim() : display(address))
    if (candidates.some(candidate => candidate.toLowerCase() === prefix))
        return ""
    return candidates.find(candidate => candidate.toLowerCase().startsWith(prefix)) ?? ""
}
