// Top document only. No response bodies, request headers or query strings.
const result = {origin: location.origin};
function path(value) {
    const url = new URL(value);
    return (url.origin + url.pathname).slice(0, 512);
}
try {
    const rows = [];
    const names = await caches.keys();
    for (const name of names.slice(0, 100)) {
        if (rows.length >= 100) break;
        const cache = await caches.open(name);
        const requests = await cache.keys();
        const label = JSON.stringify(name.slice(0, 128));
        if (!requests.length) rows.push(label + "  (0)");
        for (const request of requests.slice(0, 100 - rows.length)) {
            rows.push(label + "  " + request.method + " " + path(request.url));
        }
    }
    result.caches = rows;
} catch { result.caches = null; }
try {
    const registrations = await navigator.serviceWorker.getRegistrations();
    result.workers = registrations.slice(0, 100).map(reg => {
        const worker = reg.active || reg.waiting || reg.installing;
        return path(reg.scope) + (worker ? " → " + path(worker.scriptURL) + " (" + worker.state + ")" : "");
    });
} catch { result.workers = null; }
return JSON.stringify(result);
