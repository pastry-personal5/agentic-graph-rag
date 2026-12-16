// Read only the Info panel bound to the settled media key.
({ phase, owner, item, observation, visible, result }) => {
    const controls = label => [...owner.querySelectorAll(`button[aria-label="${label}"]`)]
        .filter(button => visible(button) && !button.disabled && button.getAttribute("aria-disabled") !== "true");
    const opens = controls("Open info");
    const closes = controls("Close info");
    const opened = globalThis.agrOpenedInfo;
    const appOpened = opened?.owner === owner && opened?.item === observation.item;
    if (phase === "close_info") {
        if (!appOpened)
            return result("info_closed");
        if (opens.length === 1 && closes.length === 0) {
            globalThis.agrOpenedInfo = undefined;
            return result("info_closed");
        }
        if (closes.length === 1 && opens.length <= 1 && !opened.closing) {
            opened.closing = true;
            closes[0].click();
        }
        return result("waiting");
    }
    if (opens.length > 1 || closes.length > 1)
        return result("info_unavailable");
    if (opens.length === 1 && closes.length === 0 && !appOpened) {
        globalThis.agrOpenedInfo = { owner, item: observation.item, closing: false };
        opens[0].click();
        return result("waiting");
    }
    // The toolbar can retain its Open info button while the panel is visible.
    if (closes.length !== 1)
        return result("waiting");

    const panels = [...owner.querySelectorAll("aside, [role=complementary], [role=dialog], [role=region], c-wiz")]
        .filter(panel => !panel.contains(item) && visible(panel) && panel.contains(closes[0])
            && panel.getAttribute("aria-busy") !== "true"
            && (panel.getAttribute("data-p") ?? "").split(/[^\w-]+/).includes(observation.item)
            && (panel.getAttribute("aria-label") === "Info"
                || [...panel.querySelectorAll("h1, h2, h3, [role=heading]")].some(heading => heading.textContent.trim() === "Info")));
    if (panels.length !== 1)
        return result("waiting");
    const panel = panels[0];
    if (panel.innerText.length > 16000)
        return result("info_unavailable");
    const lines = panel.innerText.replace(/[\u00a0\u202f]/g, " ").split("\n").map(line => line.trim()).filter(Boolean);
    const fields = lines.indexOf("Details");
    if (fields < 0)
        return result("waiting");

    const filenames = lines.slice(fields + 1).filter(line =>
        /^[^/\\]+\.(?:avif|bmp|gif|heic|heif|jpe?g|png|tiff?|webp|dng|cr2|cr3|nef|arw|mov|mp4|m4v|webm)$/i.test(line));
    const captions = [...panel.querySelectorAll('textarea, [role="textbox"][contenteditable=true]')]
        .filter(field => visible(field) && /description/i.test(field.getAttribute("aria-label") ?? field.getAttribute("placeholder") ?? ""));
    const caption = captions.length === 1 ? captions[0].value ?? captions[0].textContent : null;

    const months = ["January", "February", "March", "April", "May", "June", "July", "August",
        "September", "October", "November", "December"];
    const pad = number => String(number).padStart(2, "0");
    let capture;
    for (let i = 0; i + 1 < lines.length; i++) {
        const day = /^([A-Z][a-z]+) (\d{1,2})(?:, (\d{4}))?$/.exec(lines[i]);
        const clock = /^(?:Mon(?:day)?|Tue(?:sday)?|Wed(?:nesday)?|Thu(?:rsday)?|Fri(?:day)?|Sat(?:urday)?|Sun(?:day)?|Today|Yesterday), (\d{1,2}):(\d{2}) ?(am|pm)$/i.exec(lines[i + 1]);
        if (!day || !clock || +clock[1] < 1 || +clock[1] > 12 || +clock[2] > 59)
            continue;
        const month = months.findIndex(name => name === day[1] || name.slice(0, 3) === day[1]) + 1;
        if (!month)
            continue;
        const tomorrow = new Date();
        tomorrow.setDate(tomorrow.getDate() + 1);
        const year = day[3] ?? (tomorrow.getFullYear() -
            Number(month * 32 + +day[2] > (tomorrow.getMonth() + 1) * 32 + tomorrow.getDate()));
        const time = `${year}:${pad(month)}:${pad(day[2])} ${pad(+clock[1] % 12 + (/pm/i.test(clock[3]) ? 12 : 0))}:${clock[2]}:00`;
        const zone = lines[i + 2] ?? "";
        const explicit = /^GMT([+-])(\d{1,2}):(\d{2})$/.exec(zone);
        let offset;
        if (zone === "GMT" || zone === "UTC")
            offset = "+00:00";
        else if (explicit && +explicit[2] <= 18 && +explicit[3] < 60 && (+explicit[2] < 18 || +explicit[3] === 0))
            offset = `${explicit[1]}${pad(explicit[2])}:${explicit[3]}`;
        if (capture && (time !== capture.time || offset !== capture.offset)) {
            capture = undefined;
            break;
        }
        capture = { time, offset };
    }

    const coordinates = new Set();
    for (const anchor of panel.querySelectorAll("a[href]")) {
        let url;
        try {
            url = new URL(anchor.href, location.href);
        } catch {
            continue;
        }
        if (url.protocol !== "https:" || url.username || url.password || url.port
            || !["maps.google.com", "www.google.com", "google.com"].includes(url.hostname)
            || (url.hostname !== "maps.google.com" && !/^\/maps(?:\/|$)/.test(url.pathname)))
            continue;
        const point = url.searchParams.get("query") ?? url.searchParams.get("q");
        if (point && /^-?\d+(?:\.\d+)?,\s*-?\d+(?:\.\d+)?$/.test(point))
            coordinates.add(point.split(",").map(Number).join(","));
    }
    const [latitude, longitude] = coordinates.size === 1 ? [...coordinates][0].split(",").map(Number) : [];
    return result("info", {
        width: Number(item.dataset.width), height: Number(item.dataset.height),
        filename: filenames.length === 1 ? filenames[0] : null,
        caption: caption?.trim() || null, ...capture, latitude, longitude
    });
}
