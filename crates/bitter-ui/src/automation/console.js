// Runs in the page's own world before the page's scripts, while the tab is
// under automation. It reports what the page writes to its console, and
// the errors no script caught, to the browser. The page can see and
// change this code: what arrives is the page's own account of itself.
(() => {
  const handler = window.webkit?.messageHandlers?.bitterAgentConsole;
  if (!handler) {
    return;
  }
  // Run again in a document that has it: the reports resume.
  if (window.__bitterAgentConsole) {
    window.__bitterAgentConsole.resume?.();
    return;
  }
  // The browser pauses the reports when it stops recording the tab (its
  // panels close), so the document on screen stops copying responses and
  // posting messages nobody reads, and resumes them when it records again.
  // Same-origin frames follow; other frames stop when they navigate.
  let paused = false;
  const each = (name) => {
    for (let i = 0; i < window.frames.length; i++) {
      try {
        window.frames[i].__bitterAgentConsole?.[name]?.();
      } catch {
        // A frame of another site.
      }
    }
  };
  Object.defineProperty(window, "__bitterAgentConsole", {
    value: Object.freeze({
      pause() {
        paused = true;
        each("pause");
      },
      resume() {
        paused = false;
        each("resume");
      },
    }),
  });
  const show = (value) => {
    if (typeof value === "string") {
      return value;
    }
    if (value instanceof Error) {
      return value.stack ? `${value.name}: ${value.message}\n${value.stack}` : String(value);
    }
    try {
      const json = JSON.stringify(value);
      return json === undefined ? String(value) : json;
    } catch {
      return String(value);
    }
  };
  // What `%c` can change in the panel: colors, weight, slant and lines.
  // Sizes, images and layout stay the panel's own.
  const styleOf = (css) => {
    const { style } = document.createElement("span");
    style.cssText = String(css).slice(0, 2000);
    const found = {
      color: style.color,
      background: style.backgroundColor,
      weight: /^(bold|bolder|[6-9]00)$/.test(style.fontWeight) ? "bold" : "",
      slant: /^(italic|oblique)/.test(style.fontStyle) ? "italic" : "",
      line: /underline|line-through/.exec(style.textDecorationLine || style.textDecoration)?.[0],
    };
    const set = Object.entries(found).filter(([, value]) => value);
    return set.length ? Object.fromEntries(set) : null;
  };
  // The text of a message: the page's first string can place the other
  // values (`%s`, `%d`, `%i`, `%f`, `%o`, `%O`, `%j`) and style the text
  // after `%c`, as the Console standard says. The styles are put into
  // `styles`, each with the part of the text it is for.
  const format = (values, styles = []) => {
    if (typeof values[0] !== "string" || values.length < 2) {
      return values.map(show).join(" ");
    }
    const rest = values.slice(1);
    const pieces = /%([%csdifoOj])/g;
    let text = "";
    let end = 0;
    let open = null;
    const close = () => {
      if (open?.style && open.from < text.length && styles.length < 100) {
        styles.push({ from: open.from, to: text.length, ...open.style });
      }
      open = null;
    };
    for (let piece; (piece = pieces.exec(values[0])); ) {
      const [whole, kind] = piece;
      text += values[0].slice(end, piece.index);
      end = pieces.lastIndex;
      if (kind === "%") {
        text += "%";
      } else if (!rest.length) {
        text += whole;
      } else {
        const value = rest.shift();
        switch (kind) {
          case "c":
            close();
            open = { from: text.length, style: styleOf(value) };
            break;
          case "d":
          case "i":
            text += typeof value === "symbol" ? "NaN" : String(parseInt(value, 10));
            break;
          case "f":
            text += typeof value === "symbol" ? "NaN" : String(parseFloat(value));
            break;
          default:
            text += show(value);
        }
      }
    }
    text += values[0].slice(end);
    close();
    return [text, ...rest.map(show)].join(" ");
  };
  // The rows of `console.table` as text in columns, or null for a value
  // that has no rows. `only` names the columns to show.
  const table = (data, only) => {
    if (typeof data !== "object" || data === null) {
      return null;
    }
    const cell = (value) => {
      const text = show(value).replace(/\s+/g, " ");
      return text.length > 40 ? `${text.slice(0, 39)}…` : text;
    };
    let rows;
    if (data instanceof Map) {
      rows = [...data].map(([key, value], index) => [index, { Key: key, Value: value }]);
    } else if (data instanceof Set) {
      rows = [...data].map((value, index) => [index, value]);
    } else {
      rows = Object.keys(data).map((key) => [key, data[key]]);
    }
    if (!rows.length) {
      return null;
    }
    // A row that is one value goes into a column of its own.
    const wanted = Array.isArray(only) ? only.map(String) : null;
    const names = new Set(wanted ?? []);
    let single = false;
    const total = rows.length;
    rows = rows.slice(0, 200).map(([key, value]) => {
      const cells = new Map();
      if (typeof value === "object" && value !== null) {
        for (const name of Object.keys(value)) {
          if (wanted ? names.has(name) : names.has(name) || names.size < 20) {
            names.add(name);
            cells.set(name, cell(value[name]));
          }
        }
        return { key: cell(key), cells };
      }
      single = true;
      return { key: cell(key), cells, value: cell(value) };
    });
    const lines = [["(index)", ...[...names].map(cell), ...(single ? ["Value"] : [])]];
    for (const { key, cells, value } of rows) {
      lines.push([key, ...[...names].map((name) => cells.get(name) ?? ""), ...(single ? [value ?? ""] : [])]);
    }
    const widths = lines[0].map((_, column) => Math.max(...lines.map((line) => line[column].length)));
    let text = "";
    let shown = 0;
    for (const line of lines) {
      const row = line.map((value, column) => value.padEnd(widths[column])).join("  ").trimEnd();
      if (text.length + row.length > 3900) {
        break;
      }
      text += `${shown ? "\n" : ""}${row}`;
      shown += 1;
    }
    const more = total + 1 - shown;
    return more > 0 ? `${text}\n… ${more} more` : text;
  };
  // Where the caller of a console method is: the frame after this script's
  // own, as "address:line:column".
  const caller = () => {
    const frames = String(new Error().stack || "").split("\n");
    // The frames of this script itself are named "user-script".
    const frame =
      frames.find((line) => /:\d+:\d+\)?$/.test(line) && !line.includes("user-script:")) || "";
    return frame.replace(/^.*@/, "").replace(/^\s*at\s+(.*\()?/, "").replace(/\)$/, "");
  };
  // The groups the page has open, outermost first. Their numbers tell the
  // groups of two documents apart.
  const groups = [];
  let group = Math.floor(Math.random() * 2 ** 32) * 2 ** 16;
  const send = (level, values, source, more) => {
    if (paused) {
      return;
    }
    try {
      const styles = [];
      const text = format(values, styles).slice(0, 4000);
      const message = { level, text, source: source ?? caller(), ...more };
      if (styles.length) {
        message.styles = styles;
      }
      if (groups.length) {
        message.groups = groups.slice(0, 32);
      }
      handler.postMessage(JSON.stringify(message));
    } catch {
      // The console must keep working when the report cannot be sent.
    }
  };
  // Reports what a method of the console is called with, then calls it.
  const report = (name, tell) => {
    const original = console[name];
    if (typeof original !== "function") {
      return;
    }
    console[name] = function (...values) {
      try {
        tell(values);
      } catch {
        // A value of the page can throw when it is read.
      }
      return original.apply(this, values);
    };
  };
  for (const level of ["log", "info", "warn", "error", "debug"]) {
    report(level, (values) => send(level, values));
  }
  report("dir", ([value]) => send("log", [value]));
  report("dirxml", (values) => send("log", values));
  report("trace", (values) => {
    const stack = String(new Error().stack || "")
      .split("\n")
      .filter((line) => line && !line.includes("user-script:"))
      .join("\n");
    send("log", [`${values.length ? format(values) : "console.trace"}\n${stack}`]);
  });
  report("assert", ([condition, ...values]) => {
    if (condition) {
      return;
    }
    if (typeof values[0] === "string") {
      send("error", [`Assertion failed: ${values[0]}`, ...values.slice(1)]);
    } else {
      send("error", ["Assertion failed", ...values]);
    }
  });
  report("table", ([data, only]) => {
    const text = table(data, only);
    if (text === null) {
      send("log", [data]);
    } else {
      send("log", [text], undefined, { kind: "table" });
    }
  });
  for (const [name, kind] of [["group", "group"], ["groupCollapsed", "collapsed"]]) {
    report(name, (values) => {
      group += 1;
      try {
        send("log", values.length ? values : [`console.${name}`], undefined, { kind, group });
      } finally {
        groups.push(group);
      }
    });
  }
  report("groupEnd", () => groups.pop());
  report("clear", () => groups.splice(0));
  // Counters and timers, whose results only the console shows.
  const counts = new Map();
  const labelled = ([label]) => (label === undefined ? "default" : String(label));
  report("count", (values) => {
    const label = labelled(values);
    counts.set(label, (counts.get(label) ?? 0) + 1);
    send("log", [`${label}: ${counts.get(label)}`]);
  });
  report("countReset", (values) => counts.delete(labelled(values)));
  const timers = new Map();
  report("time", (values) => {
    if (!timers.has(labelled(values))) {
      timers.set(labelled(values), performance.now());
    }
  });
  const elapsed = (values, more) => {
    const label = labelled(values);
    if (timers.has(label)) {
      const time = `${label}: ${(performance.now() - timers.get(label)).toFixed(2)} ms`;
      send("log", [[time, ...more.map(show)].join(" ")]);
    }
    return label;
  };
  report("timeLog", (values) => void elapsed(values, values.slice(1)));
  report("timeEnd", (values) => timers.delete(elapsed(values, [])));
  // What the page sends with its own requests: the engine tells the
  // browser about a request, never about its body.
  const sent = (method, address, body) => {
    if (paused) {
      return;
    }
    try {
      let text;
      if (body === undefined || body === null) {
        return;
      } else if (typeof body === "string") {
        text = body;
      } else if (body instanceof URLSearchParams) {
        text = body.toString();
      } else if (body instanceof FormData) {
        text = [...body]
          .map(([name, value]) =>
            typeof value === "string"
              ? `${encodeURIComponent(name)}=${encodeURIComponent(value)}`
              : `${encodeURIComponent(name)}=(file ${value.name}, ${value.size} bytes)`,
          )
          .join("&");
      } else if (body instanceof Blob) {
        text = `(${body.size} bytes of ${body.type || "data"})`;
      } else if (body instanceof ArrayBuffer || ArrayBuffer.isView(body)) {
        text = `(${body.byteLength} bytes)`;
      } else {
        text = "(a stream)";
      }
      const url = new URL(String(address), document.baseURI).href;
      handler.postMessage(
        JSON.stringify({ request: { method: String(method).toUpperCase(), url, body: text.slice(0, 65536) } }),
      );
    } catch {
      // The request must go out when the report cannot be sent.
    }
  };
  // WebKit can discard fetch/XHR data before WebResource.get_data runs.
  // Observe a bounded copy without replaying the request. Overlapping loads
  // of the same URL cannot be identified by URL alone, so skip both.
  const limit = 2 * 1024 * 1024;
  const active = new Map();
  const begin = (method, address) => {
    const target = new URL(String(address), document.baseURI);
    target.hash = "";
    const url = target.href;
    const key = method + " " + url;
    const group = active.get(key) || { count: 0, ambiguous: false };
    group.count += 1;
    if (group.count > 1) group.ambiguous = true;
    active.set(key, group);
    return (status, bytes) => {
      group.count -= 1;
      if (!group.count) active.delete(key);
      if (!bytes || group.ambiguous || bytes.length > limit || !status) return;
      let binary = "";
      for (let i = 0; i < bytes.length; i += 16384) {
        binary += String.fromCharCode(...bytes.subarray(i, i + 16384));
      }
      handler.postMessage(JSON.stringify({ response: { method, url, status, data: btoa(binary) } }));
    };
  };
  const observe = async (response, done) => {
    let bytes;
    try {
      // A redirected response is reported under the address the page
      // asked for, which is the address of the recorder's entry; the
      // entry holds the status of the last answer, as the response does.
      if (!response.body || Number(response.headers.get("content-length")) > limit ||
          response.headers.get("content-type")?.startsWith("text/event-stream")) return;
      const reader = response.clone().body.getReader();
      const chunks = [];
      let size = 0;
      for (;;) {
        const part = await reader.read();
        if (part.done) break;
        size += part.value.length;
        if (size > limit) {
          reader.cancel().catch(() => {});
          return;
        }
        chunks.push(part.value);
      }
      bytes = new Uint8Array(size);
      let offset = 0;
      for (const chunk of chunks) {
        bytes.set(chunk, offset);
        offset += chunk.length;
      }
    } finally {
      done(response.status, bytes);
    }
  };
  const realFetch = window.fetch;
  window.fetch = function (input, init) {
    if (paused) {
      return realFetch.apply(this, arguments);
    }
    const request = input instanceof Request ? input : null;
    const method = String(init?.method ?? request?.method ?? "GET").toUpperCase();
    const address = request?.url ?? input;
    sent(method, address, init?.body);
    const result = realFetch.apply(this, arguments);
    try {
      const done = begin(method, address);
      return result.then(
        (response) => {
          observe(response, done).catch(() => {});
          return response;
        },
        (error) => {
          done();
          throw error;
        },
      );
    } catch {
      return result;
    }
  };
  const opened = new WeakMap();
  const realOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, address) {
    opened.set(this, [method, address]);
    return realOpen.apply(this, arguments);
  };
  const realSend = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.send = function (body) {
    if (paused) {
      return realSend.apply(this, arguments);
    }
    const [method, address] = opened.get(this) || ["GET", location.href];
    sent(method, address, body);
    let done;
    try {
      done = begin(String(method).toUpperCase(), address);
    } catch {
      return realSend.apply(this, arguments);
    }
    const finish = () => {
      let bytes;
      try {
        if (this.responseType === "arraybuffer" && this.response) {
          bytes = new Uint8Array(this.response);
        } else if ((!this.responseType || this.responseType === "text") &&
                   this.responseText.length <= limit) {
          bytes = new TextEncoder().encode(this.responseText);
        }
      } finally {
        done(this.status, bytes);
      }
    };
    this.addEventListener("loadend", finish, { once: true });
    try {
      return realSend.apply(this, arguments);
    } catch (error) {
      this.removeEventListener("loadend", finish);
      done();
      throw error;
    }
  };
  if (navigator.sendBeacon) {
    const realBeacon = navigator.sendBeacon;
    navigator.sendBeacon = function (address, data) {
      sent("POST", address, data);
      return realBeacon.apply(this, arguments);
    };
  }
  // A form that is sent: its fields, with passwords left out.
  addEventListener(
    "submit",
    (event) => {
      const form = event.target;
      if (!(form instanceof HTMLFormElement) || form.method.toLowerCase() !== "post") {
        return;
      }
      const secret = new Set(
        [...form.elements].filter((field) => field.type === "password").map((field) => field.name),
      );
      const fields = new FormData(form, event.submitter ?? undefined);
      const body = new URLSearchParams();
      for (const [name, value] of fields) {
        body.append(
          name,
          secret.has(name) ? "(a password)" : typeof value === "string" ? value : `(file ${value.name})`,
        );
      }
      sent("POST", form.action || location.href, body);
    },
    true,
  );
  // The stack of an error, on the lines after its message.
  const stackOf = (error) => {
    try {
      return typeof error?.stack === "string" && error.stack ? `\n${error.stack}` : "";
    } catch {
      return "";
    }
  };
  addEventListener("error", (event) => {
    const where = event.filename ? ` (${event.filename}:${event.lineno})` : "";
    const source = event.filename ? `${event.filename}:${event.lineno}:${event.colno}` : "";
    send("error", [`Uncaught ${event.message}${where}${stackOf(event.error)}`], source);
  });
  addEventListener("unhandledrejection", (event) => {
    const stack = stackOf(event.reason);
    // Where the rejected error was made: the first frame of its stack.
    const source = stack ? stack.split("\n")[1].replace(/^.*@/, "") : "";
    send(
      "error",
      [`Unhandled rejection: ${show(event.reason?.message ?? event.reason)}${stack}`],
      /:\d+:\d+$/.test(source) ? source : "",
    );
  });
})();
