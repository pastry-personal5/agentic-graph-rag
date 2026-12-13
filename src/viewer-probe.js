// Reads the active account and the displayed item. It changes nothing on the page.
(() => {
    if (location.origin !== "https://photos.google.com" || document.readyState === "loading")
        return "";
    const visible = element => element.getClientRects().length > 0
        && getComputedStyle(element).visibility === "visible";

    // The account button links to the page that lists every signed-in account.
    const buttons = [...document.querySelectorAll(
        'a[href^="https://accounts.google.com/SignOutOptions"][aria-label]')];
    const addresses = buttons.length === 1
        ? buttons[0].getAttribute("aria-label").match(/[^\s()<>:,]+@[^\s()<>:,]+/g) ?? [] : [];

    const route = /\/photo\/([^/]+)\/?$/.exec(location.pathname);
    const shown = route ? [...document.querySelectorAll("c-wiz[data-media-key]")]
        .filter(element => element.getAttribute("data-media-key") === route[1] && visible(element)) : [];
    const item = shown.length > 0 ? route[1] : null;
    const kind = !item ? null : shown.some(element => element.querySelector("video")
        || /^Video\b/.test(element.querySelector("img[aria-label]")?.getAttribute("aria-label") ?? ""))
        ? "video" : shown.some(element => element.querySelector("img")) ? "photo" : null;
    return JSON.stringify({address: addresses.length === 1 ? addresses[0] : null, item, kind});
})()
