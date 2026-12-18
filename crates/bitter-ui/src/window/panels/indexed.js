// Executed in the inspector's isolated world. Never create or upgrade a DB.
const databases = (await indexedDB.databases()).map(d => d.name).sort();
const result = {databases, stores: [], rows: [], more: false, origin: location.origin};
if (!databases.length) return JSON.stringify(result);
const name = databases.includes(query.db) ? query.db : databases[0];
const db = await new Promise((resolve, reject) => {
    const request = indexedDB.open(name);
    request.onupgradeneeded = () => request.transaction.abort();
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
    request.onblocked = () => reject(new Error("IndexedDB blocked"));
});
try {
    result.stores = Array.from(db.objectStoreNames);
    if (!result.stores.length) return JSON.stringify(result);
    const store = result.stores.includes(query.store) ? query.store : result.stores[0];
    // Bound both the tree walk and the text crossing the process boundary.
    function preview(value) {
        const seen = new Set();
        let budget = 80;
        function walk(x, depth) {
            if (--budget < 0 || depth > 5) return "…";
            if (typeof x === "string") return x.length > 512 ? x.slice(0,512)+"…" : x;
            if (x === null || typeof x !== "object") return typeof x === "bigint" || x === undefined ? String(x) : x;
            if (seen.has(x)) return "↻";
            seen.add(x);
            if (x instanceof Date) return x.toString();
            if (x instanceof Blob) return "Blob ("+x.size+" B)";
            if (x instanceof ArrayBuffer || ArrayBuffer.isView(x)) return x.constructor.name+" ("+x.byteLength+" B)";
            if (x instanceof Map || x instanceof Set) return x.constructor.name+" ("+x.size+")";
            const out = Array.isArray(x) ? [] : Object.create(null);
            for (const key in x) {
                if (!Object.hasOwn(x,key)) continue;
                if (budget <= 0) { out[Array.isArray(x) ? out.length : "…"] = "…"; break; }
                out[key.slice(0,128)] = walk(x[key],depth+1);
            }
            return out;
        }
        const text = JSON.stringify(walk(value,0));
        return text.length > 2048 ? text.slice(0,2048)+"…" : text;
    }
    await new Promise((resolve,reject) => {
        const transaction = db.transaction(store,"readonly");
        transaction.onabort = () => reject(transaction.error);
        transaction.oncomplete = resolve;
        const request = transaction.objectStore(store).openCursor();
        let skip = query.offset;
        request.onsuccess = () => {
            const cursor = request.result;
            if (!cursor) return;
            if (skip) { cursor.advance(skip); skip = 0; return; }
            if (result.rows.length === query.limit) { result.more = true; return; }
            result.rows.push(preview(cursor.primaryKey)+"  →  "+preview(cursor.value));
            cursor.continue();
        };
    });
    return JSON.stringify(result);
} finally { db.close(); }
