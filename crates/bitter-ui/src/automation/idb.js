// The IndexedDB databases of a site, read and written for the storage
// state. Shared by the page script (page.js), which reads them and writes
// them to a page that is open, and by the start script of a loaded state,
// which writes them before the page's own scripts run.
//
// Values are what structured cloning keeps, written as JSON: a value
// that JSON cannot hold is an object with a `$t` naming its kind.

const IDB_MAX_CHARS = 6 * 1024 * 1024;

function idbBase64(bytes) {
  let text = "";
  for (let index = 0; index < bytes.length; index += 0x8000) {
    text += String.fromCharCode(...bytes.subarray(index, index + 0x8000));
  }
  return btoa(text);
}

function idbBytes(text) {
  const binary = atob(text);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return bytes;
}

const IDB_VIEWS = {
  Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array, Uint32Array,
  Float32Array, Float64Array, BigInt64Array, BigUint64Array, DataView,
};

// A value as JSON. Blobs are read, so this is async.
async function idbPack(value, depth = 0) {
  if (depth > 200) {
    throw new Error("a value is nested too deeply or refers to itself");
  }
  const next = (inner) => idbPack(inner, depth + 1);
  switch (typeof value) {
    case "string":
    case "boolean":
      return value;
    case "undefined":
      return { $t: "u" };
    case "bigint":
      return { $t: "b", v: String(value) };
    case "number":
      if (Number.isNaN(value) || !Number.isFinite(value) || Object.is(value, -0)) {
        return { $t: "n", v: Object.is(value, -0) ? "-0" : String(value) };
      }
      return value;
    default:
      break;
  }
  if (value === null) {
    return null;
  }
  if (Array.isArray(value)) {
    const out = [];
    for (const item of value) {
      out.push(await next(item));
    }
    return out;
  }
  if (value instanceof Date) {
    return { $t: "d", v: Number.isNaN(value.getTime()) ? null : value.getTime() };
  }
  if (value instanceof RegExp) {
    return { $t: "r", s: value.source, f: value.flags };
  }
  if (value instanceof ArrayBuffer) {
    return { $t: "ab", v: idbBase64(new Uint8Array(value)) };
  }
  if (ArrayBuffer.isView(value)) {
    const bytes = new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
    return { $t: "ta", k: value.constructor.name, v: idbBase64(bytes) };
  }
  if (value instanceof Blob) {
    const packed = { $t: "blob", type: value.type, v: idbBase64(new Uint8Array(await value.arrayBuffer())) };
    if (value instanceof File) {
      packed.name = value.name;
      packed.modified = value.lastModified;
    }
    return packed;
  }
  if (value instanceof Map) {
    const out = [];
    for (const [key, item] of value) {
      out.push([await next(key), await next(item)]);
    }
    return { $t: "map", v: out };
  }
  if (value instanceof Set) {
    const out = [];
    for (const item of value) {
      out.push(await next(item));
    }
    return { $t: "set", v: out };
  }
  if (value instanceof Error) {
    return { $t: "e", name: value.name, message: value.message };
  }
  if (value instanceof Boolean || value instanceof Number || value instanceof String) {
    return { $t: "box", v: await next(value.valueOf()) };
  }
  const out = {};
  for (const [key, item] of Object.entries(value)) {
    out[key] = await next(item);
  }
  // An object of the page that looks like a packed value is wrapped.
  return "$t" in out ? { $t: "o", v: out } : out;
}

function idbUnpack(value) {
  if (value === null || typeof value !== "object") {
    return value;
  }
  if (Array.isArray(value)) {
    return value.map(idbUnpack);
  }
  switch (value.$t) {
    case undefined:
      return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, idbUnpack(item)]));
    case "o":
      return Object.fromEntries(Object.entries(value.v).map(([key, item]) => [key, idbUnpack(item)]));
    case "u":
      return undefined;
    case "b":
      return BigInt(value.v);
    case "n":
      return value.v === "-0" ? -0 : Number(value.v);
    case "d":
      return new Date(value.v ?? NaN);
    case "r":
      return new RegExp(value.s, value.f);
    case "ab":
      return idbBytes(value.v).buffer;
    case "ta": {
      const bytes = idbBytes(value.v);
      const View = IDB_VIEWS[value.k] ?? Uint8Array;
      if (View === DataView) {
        return new DataView(bytes.buffer);
      }
      return new View(bytes.buffer, 0, bytes.byteLength / (View.BYTES_PER_ELEMENT || 1));
    }
    case "blob":
      return value.name === undefined
        ? new Blob([idbBytes(value.v)], { type: value.type })
        : new File([idbBytes(value.v)], value.name, { type: value.type, lastModified: value.modified });
    case "map":
      return new Map(value.v.map(([key, item]) => [idbUnpack(key), idbUnpack(item)]));
    case "set":
      return new Set(value.v.map(idbUnpack));
    case "e": {
      const error = new Error(value.message);
      error.name = value.name;
      return error;
    }
    case "box":
      return Object(idbUnpack(value.v));
    default:
      return value;
  }
}

function idbRequest(request) {
  return new Promise((done, fail) => {
    request.onsuccess = () => done(request.result);
    request.onerror = () => fail(request.error);
  });
}

// Every database of the site, with its stores, indexes and records. A
// database larger than what is left of IDB_MAX_CHARS is named in
// `skipped` instead.
async function idbRead() {
  if (typeof indexedDB === "undefined" || !indexedDB.databases) {
    return { databases: [], skipped: [] };
  }
  const databases = [];
  const skipped = [];
  let left = IDB_MAX_CHARS;
  for (const { name } of await indexedDB.databases()) {
    let handle;
    try {
      handle = await new Promise((done, fail) => {
        const request = indexedDB.open(name);
        // The database went away since it was listed: do not make it.
        request.onupgradeneeded = () => request.transaction.abort();
        request.onsuccess = () => done(request.result);
        request.onerror = () => fail(request.error);
      });
    } catch {
      continue;
    }
    try {
      const names = [...handle.objectStoreNames];
      const read = [];
      if (names.length) {
        const transaction = handle.transaction(names, "readonly");
        // All requests are made at once, while the transaction is active.
        for (const storeName of names) {
          const store = transaction.objectStore(storeName);
          read.push({
            name: storeName,
            key_path: store.keyPath,
            auto_increment: store.autoIncrement,
            indexes: [...store.indexNames].map((indexName) => {
              const index = store.index(indexName);
              return {
                name: indexName,
                key_path: index.keyPath,
                unique: index.unique,
                multi_entry: index.multiEntry,
              };
            }),
            keys: idbRequest(store.getAllKeys()),
            values: idbRequest(store.getAll()),
          });
        }
      }
      const stores = [];
      for (const store of read) {
        const [keys, values] = await Promise.all([store.keys, store.values]);
        const records = [];
        for (let index = 0; index < keys.length; index += 1) {
          records.push({ key: await idbPack(keys[index]), value: await idbPack(values[index]) });
        }
        stores.push({
          name: store.name,
          key_path: store.key_path,
          auto_increment: store.auto_increment,
          indexes: store.indexes,
          records,
        });
      }
      const database = { name, version: handle.version, stores };
      const size = JSON.stringify(database).length;
      if (size > left) {
        skipped.push(name);
      } else {
        left -= size;
        databases.push(database);
      }
    } catch (problem) {
      skipped.push(name);
    } finally {
      handle.close();
    }
  }
  return { databases, skipped };
}

// Replaces the site's databases of these names with the saved ones. The
// requests are made at once: the engine answers the requests for one
// database in order, so a page that opens it later waits for these.
function idbWrite(databases) {
  return Promise.all(
    databases.map((database) => {
      indexedDB.deleteDatabase(database.name);
      const request = indexedDB.open(database.name, database.version);
      request.onupgradeneeded = () => {
        const handle = request.result;
        for (const saved of database.stores || []) {
          const options = { autoIncrement: !!saved.auto_increment };
          if (saved.key_path !== null && saved.key_path !== undefined) {
            options.keyPath = saved.key_path;
          }
          const store = handle.createObjectStore(saved.name, options);
          for (const index of saved.indexes || []) {
            store.createIndex(index.name, index.key_path, {
              unique: !!index.unique,
              multiEntry: !!index.multi_entry,
            });
          }
          for (const record of saved.records || []) {
            if (store.keyPath === null) {
              store.put(idbUnpack(record.value), idbUnpack(record.key));
            } else {
              store.put(idbUnpack(record.value));
            }
          }
        }
      };
      return new Promise((done, fail) => {
        request.onsuccess = () => {
          request.result.close();
          done(database.name);
        };
        request.onerror = () => fail(request.error);
        request.onblocked = () => {};
      });
    }),
  );
}

// ---- Cache Storage and service workers -----------------------------------

const CACHE_MAX_CHARS = 4 * 1024 * 1024;

// Every cache of the site with its entries; an entry too large for what
// is left, or one the page may not read (an opaque answer), is named in
// `skipped`.
async function cachesRead() {
  if (typeof caches === "undefined") {
    return { caches: [], skipped: [] };
  }
  const found = [];
  const skipped = [];
  let left = CACHE_MAX_CHARS;
  let names = [];
  try {
    names = await caches.keys();
  } catch {
    return { caches: [], skipped: [] };
  }
  for (const name of names) {
    const cache = await caches.open(name);
    const entries = [];
    for (const request of await cache.keys()) {
      const response = await cache.match(request);
      if (!response || response.type === "opaque" || response.status === 0) {
        skipped.push(`${name}: ${request.url}`);
        continue;
      }
      const body = idbBase64(new Uint8Array(await response.clone().arrayBuffer()));
      const entry = {
        url: request.url,
        method: request.method,
        status: response.status,
        status_text: response.statusText,
        headers: [...response.headers],
        body,
      };
      const size = JSON.stringify(entry).length;
      if (size > left) {
        skipped.push(`${name}: ${request.url}`);
        continue;
      }
      left -= size;
      entries.push(entry);
    }
    found.push({ name, entries });
  }
  return { caches: found, skipped };
}

// Puts the saved entries into the site's caches of those names.
async function cachesWrite(saved) {
  if (typeof caches === "undefined") {
    return;
  }
  for (const { name, entries } of saved || []) {
    const cache = await caches.open(name);
    for (const entry of entries || []) {
      try {
        await cache.put(
          new Request(entry.url, { method: entry.method || "GET" }),
          new Response(entry.status === 204 || entry.status === 304 ? null : idbBytes(entry.body || ""), {
            status: entry.status || 200,
            statusText: entry.status_text || "",
            headers: entry.headers || [],
          }),
        );
      } catch {
        // An entry the engine does not take back, such as one of a POST.
      }
    }
  }
}

// The service workers of the site: their script and scope.
async function workersRead() {
  try {
    const registrations = await navigator.serviceWorker?.getRegistrations();
    return (registrations || [])
      .map((registration) => {
        const worker = registration.active || registration.waiting || registration.installing;
        return worker ? { script_url: worker.scriptURL, scope: registration.scope } : null;
      })
      .filter(Boolean);
  } catch {
    return [];
  }
}

// Registers the saved service workers again: the engine fetches their
// scripts from the site.
function workersWrite(saved) {
  for (const worker of saved || []) {
    try {
      navigator.serviceWorker?.register(worker.script_url, { scope: worker.scope }).catch(() => {});
    } catch {
      // A script of another origin, or no service workers here.
    }
  }
}
