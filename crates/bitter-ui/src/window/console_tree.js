// The objects of the Console's input line (DEV-04.3), as one function
// that the panel calls in the page's main world:
//
//   ("run", value, thrown)  describes the value of a command, or what it threw
//   ("expand", id)          lists the properties of an object it described
//   ("release")             forgets every object it described
//
// Each call answers with a string of JSON. The objects stay in the main
// world between calls, in a store on the window under a symbol, because a
// script world of its own loses its globals when a call ends. The store
// keeps the newest objects only, and a navigation drops it with the page.
(operation, value, thrown) => {
  const key = Symbol.for("bitter.devtools.console");
  let store = globalThis[key];
  if (!store) {
    store = { next: 1, objects: new Map() };
    Object.defineProperty(globalThis, key, { value: store, configurable: true });
  }
  const KEEP = 5000;
  const CHILDREN = 500;
  const keep = (object) => {
    const id = store.next++;
    store.objects.set(id, object);
    while (store.objects.size > KEEP) {
      store.objects.delete(store.objects.keys().next().value);
    }
    return id;
  };
  const quoted = (text) => JSON.stringify(text);
  const clip = (text, length = 120) =>
    text.length > length ? `${text.slice(0, length - 1)}…` : text;
  const kind = (object) => {
    try {
      return Object.prototype.toString.call(object).slice(8, -1);
    } catch {
      return "Object";
    }
  };
  const named = (object) => {
    try {
      const name = object.constructor?.name;
      return typeof name === "string" && name ? name : kind(object);
    } catch {
      return kind(object);
    }
  };
  // A short text for a value, as a row shows it.
  const preview = (item, depth = 0) => {
    switch (typeof item) {
      case "undefined":
        return "undefined";
      case "string":
        return quoted(clip(item, depth ? 40 : 2000));
      case "bigint":
        return `${item}n`;
      case "symbol":
        return item.toString();
      case "function":
        return `function ${item.name || "(anonymous)"}()`;
      case "object":
        break;
      default:
        return String(item);
    }
    if (item === null) {
      return "null";
    }
    try {
      if (item instanceof Error) {
        return `${item.name}: ${item.message}`;
      }
      if (typeof Node === "function" && item instanceof Node) {
        if (item.nodeType === Node.ELEMENT_NODE) {
          let tag = `<${item.localName}`;
          for (const name of ["id", "class"]) {
            const attribute = item.getAttribute(name);
            if (attribute) {
              tag += ` ${name}=${quoted(clip(attribute, 40))}`;
            }
          }
          return `${tag}>`;
        }
        if (item.nodeType === Node.TEXT_NODE) {
          return `#text ${quoted(clip(item.data, 40))}`;
        }
        return item.nodeName;
      }
      if (Array.isArray(item)) {
        if (depth > 0) {
          return `Array(${item.length})`;
        }
        const shown = item.slice(0, 10).map((entry) => preview(entry, depth + 1));
        if (item.length > 10) {
          shown.push("…");
        }
        return `Array(${item.length}) [${shown.join(", ")}]`;
      }
      if (item instanceof Map || item instanceof Set) {
        return `${named(item)}(${item.size})`;
      }
      if (item instanceof Date) {
        return Number.isNaN(item.getTime()) ? "Invalid Date" : item.toISOString();
      }
      if (item instanceof RegExp) {
        return String(item);
      }
      if (item instanceof Promise) {
        return "Promise";
      }
      if (depth > 0) {
        return named(item);
      }
      const keys = Object.keys(item);
      const shown = keys.slice(0, 5).map((name) => {
        let entry;
        try {
          entry = preview(item[name], depth + 1);
        } catch {
          entry = "(error)";
        }
        return `${name}: ${entry}`;
      });
      if (keys.length > 5) {
        shown.push("…");
      }
      const prefix = named(item) === "Object" ? "" : `${named(item)} `;
      return `${prefix}{${shown.join(", ")}}`;
    } catch {
      return kind(item);
    }
  };
  const describe = (item, depth = 0) => {
    const object = (typeof item === "object" && item !== null) || typeof item === "function";
    return { text: preview(item, depth), id: object ? keep(item) : null };
  };

  if (operation === "release") {
    store.objects.clear();
    return "{}";
  }
  if (operation === "run") {
    if (thrown) {
      let stack = "";
      try {
        stack = typeof value?.stack === "string" ? value.stack : "";
      } catch {
        // A getter of the thrown value may throw too.
      }
      return JSON.stringify({ thrown: { text: preview(value), stack } });
    }
    return JSON.stringify({ value: describe(value) });
  }
  // "expand": the properties of an object, as rows below it.
  if (!store.objects.has(value)) {
    return JSON.stringify({ gone: true });
  }
  const object = store.objects.get(value);
  const children = [];
  let more = 0;
  const add = (name, read, depth = 0) => {
    if (children.length >= CHILDREN) {
      more += 1;
      return;
    }
    let entry;
    try {
      entry = describe(read(), depth);
    } catch (error) {
      entry = { text: `(${preview(error)})`, id: null };
    }
    children.push({ name, ...entry });
  };
  const seen = new Set();
  const own = (target) => {
    for (const name of Reflect.ownKeys(target)) {
      const label = typeof name === "symbol" ? `[${name.toString()}]` : name;
      if (!seen.has(name)) {
        seen.add(name);
        add(label, () => object[name]);
      }
    }
  };
  if (object instanceof Map) {
    for (const [entry, item] of object) {
      add(preview(entry, 1), () => item);
    }
  } else if (object instanceof Set) {
    let index = 0;
    for (const item of object) {
      add(String(index++), () => item);
    }
  }
  own(object);
  // The getters of the object's own kind, as a DOM node has them, read on
  // the object itself. Plain objects and arrays have none worth reading.
  let prototype = Object.getPrototypeOf(object);
  while (
    prototype &&
    prototype !== Object.prototype &&
    prototype !== Array.prototype &&
    prototype !== Function.prototype
  ) {
    for (const name of Reflect.ownKeys(prototype)) {
      const property = Object.getOwnPropertyDescriptor(prototype, name);
      if (property?.get && typeof name === "string" && !seen.has(name)) {
        seen.add(name);
        add(name, () => object[name]);
      }
    }
    prototype = Object.getPrototypeOf(prototype);
  }
  // A prototype goes by its kind's name: its own properties are many.
  add("[[Prototype]]", () => Object.getPrototypeOf(object), 1);
  return JSON.stringify({ children, more });
}
