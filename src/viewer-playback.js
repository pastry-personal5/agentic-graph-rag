// Runs in Qt's application world. Each command reports a fresh page observation.
({ phase, expected, probe, readInfo }) => {
    const visible = element => !!element?.getClientRects().length
        && getComputedStyle(element).visibility === "visible";
    const read = () => {
        const raw = probe();
        return raw ? JSON.parse(raw) : null;
    };
    const observation = read();
    const route = /^(\/u\/\d+)?\/photo\/([\w-]+)\/?$/.exec(location.pathname);
    const owners = [...document.querySelectorAll(".fzyONc[data-media-key]")].filter(visible);
    const owner = owners.length === 1 ? owners[0] : null;
    const items = owner ? [...owner.querySelectorAll("c-wiz[data-media-key][data-width][data-height]")] : [];
    const keys = items.map(item => item.getAttribute("data-media-key"));
    const matching = items.filter(item => item.getAttribute("data-media-key") === route?.[2]);
    const item = matching.length === 1 ? matching[0] : null;
    const result = (state, extra = {}) => JSON.stringify({ state, observation, ...extra,
        diagnostic: [!!route, !!observation?.item, owners.length, items.length, matching.length,
            !!visible(item), !!item?.closest(".VmkiKe"),
            item?.querySelectorAll("img, video, iframe").length ?? 0,
            item?.querySelectorAll("img.BiCYpc, video, iframe").length ?? 0,
            document.querySelectorAll("c-wiz[data-media-key][data-width][data-height]").length,
            document.querySelectorAll(".fzyONc").length,
            document.querySelectorAll(".VmkiKe").length]
    });

    if (!route || !item || !visible(item) || observation?.item !== route[2])
        return result("waiting");

    if (expected && (observation.item !== expected.item || observation.address !== expected.address))
        return result("moved");
    if (phase === "read_info" || phase === "close_info")
        return readInfo({ phase, owner, item, observation, visible, result });

    const frame = item.closest(".VmkiKe");
    const mediaReady = frame && [...item.querySelectorAll("img.BiCYpc, video, iframe")].some(media => {
        if (!visible(media))
            return false;
        if (media.tagName === "IMG" && (!media.complete || !media.naturalWidth))
            return false;
        if (media.tagName === "VIDEO" && media.readyState < 1)
            return false;
        if (media.tagName === "IFRAME" && observation.kind !== "video")
            return false;
        const box = media.getBoundingClientRect();
        const viewport = frame.getBoundingClientRect();
        return Math.abs((box.left + box.right - viewport.left - viewport.right) / 2) < 12;
    });
    if (!mediaReady)
        return result("waiting");

    if (phase === "poster") {
        const posters = [...item.querySelectorAll('img.BiCYpc[aria-label^="Video"]')]
            .filter(image => visible(image) && image.complete && image.naturalWidth && image.naturalHeight);
        if (observation.kind !== "video" || posters.length !== 1)
            return result("poster");
        const image = posters[0];
        const scale = Math.min(1, 256 / Math.max(image.naturalWidth, image.naturalHeight));
        const canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
        canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
        try {
            canvas.getContext("2d").drawImage(image, 0, 0, canvas.width, canvas.height);
            const encoded = canvas.toDataURL("image/jpeg", 0.65);
            const prefix = "data:image/jpeg;base64,";
            if (!encoded.startsWith(prefix) || encoded.length > prefix.length + 21848)
                return result("poster");
            const bytes = atob(encoded.slice(prefix.length));
            if (bytes.length <= 16384) {
                const jpeg = Array.from(bytes, byte => byte.charCodeAt(0).toString(16).padStart(2, "0")).join("");
                return result("poster", { jpeg });
            }
        } catch {
            // The page may display a cross-origin poster without granting access to its pixels.
        }
        return result("poster");
    }

    const previous = globalThis.agrPlaybackTransition;
    if (phase === "settle") {
        if (!previous || previous.owner !== owner || previous.prefix !== (route[1] ?? "")
                || previous.opening !== owner.getAttribute("data-media-key") || previous.returnTo !== history.state?.Go
                || previous.interrupted)
            return result("moved");
        if (observation.address !== previous.address)
            return result("moved");
        if (route[2] === previous.from)
            return result("waiting");
        if (!previous.targets.includes(route[2]))
            return result("moved");
        return result("ready");
    }
    if (previous?.stopWatching)
        previous.stopWatching();

    if (phase === "next") {
        const control = label => {
            const matches = owner.querySelectorAll(`[role="button"][aria-label="${label}"]`);
            if (matches.length !== 1)
                return null;
            const element = matches[0];
            if (element.classList.contains("RDPZE") && getComputedStyle(element).display === "none")
                return { element, available: false };
            return visible(element) && element.getAttribute("aria-disabled") !== "true"
                ? { element, available: true } : null;
        };
        const next = control("View next photo");
        const back = control("View previous photo");
        if (!next || !back || keys.length !== 1 + Number(next.available) + Number(back.available)
                || keys.length !== new Set(keys).size || keys.some(key => !/^[\w-]{1,256}$/.test(key)))
            return result("unavailable");
        if (!next.available)
            return result("end");
        const knownPrevious = previous?.owner === owner && previous?.targets.includes(route[2]) ? previous.from : null;
        const targets = keys.filter(key => key !== route[2] && key !== knownPrevious);
        if (!targets.length)
            return result("unavailable");
        const transition = {
            owner, prefix: route[1] ?? "", opening: owner.getAttribute("data-media-key"),
            returnTo: history.state?.Go, address: observation.address, from: route[2], targets,
            interrupted: false,
        };
        // A click or key press can select the opposite prefetched neighbor while Next settles.
        const interrupt = event => {
            if (event.isTrusted)
                transition.interrupted = true;
        };
        document.addEventListener("pointerdown", interrupt, true);
        document.addEventListener("keydown", interrupt, true);
        transition.stopWatching = () => {
            document.removeEventListener("pointerdown", interrupt, true);
            document.removeEventListener("keydown", interrupt, true);
            transition.stopWatching = null;
        };
        globalThis.agrPlaybackTransition = transition;
        next.element.click();
        return result("sent");
    }

    if (phase === "menu") {
        const menus = [...owner.querySelectorAll('[aria-label="More options"], [aria-label="More"]')].filter(visible);
        if (menus.length !== 1)
            return result("unavailable");
        menus[0].click();
        return result("menu");
    }

    if (phase === "find_download" || phase === "download") {
        // An expanded accessible name can differ from the visible label and shortcut.
        const downloadLabel = /^Download(?:\s*Shift\s*\+\s*D)?$/;
        const entries = [...document.querySelectorAll('[role="menuitem"]')].filter(entry =>
            visible(entry) && (downloadLabel.test(entry.getAttribute("aria-label")?.trim() ?? "")
                || downloadLabel.test(entry.innerText.trim())));
        if (entries.length === 0)
            return result("waiting");
        if (entries.length !== 1)
            return result("unavailable");
        if (phase === "find_download")
            return result("download_ready");
        entries[0].click();
        return result("sent");
    }

    return result("ready", { width: Number(item.dataset.width), height: Number(item.dataset.height) });
}
