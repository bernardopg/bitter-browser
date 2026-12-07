// Runs in the page's own world before the page's scripts, while the tab is
// under automation. It reports what the page writes to its console, and
// the errors no script caught, to the browser. The page can see and
// change this code: what arrives is the page's own account of itself.
(() => {
  const handler = window.webkit?.messageHandlers?.bitterAgentConsole;
  if (!handler || window.__bitterAgentConsole) {
    return;
  }
  Object.defineProperty(window, "__bitterAgentConsole", { value: true });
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
  // Where the caller of a console method is: the frame after this script's
  // own, as "address:line:column".
  const caller = () => {
    const frames = String(new Error().stack || "").split("\n");
    // The frames of this script itself are named "user-script".
    const frame =
      frames.find((line) => /:\d+:\d+\)?$/.test(line) && !line.includes("user-script:")) || "";
    return frame.replace(/^.*@/, "").replace(/^\s*at\s+(.*\()?/, "").replace(/\)$/, "");
  };
  const send = (level, values, source) => {
    try {
      const text = values.map(show).join(" ").slice(0, 4000);
      handler.postMessage(JSON.stringify({ level, text, source: source ?? caller() }));
    } catch {
      // The console must keep working when the report cannot be sent.
    }
  };
  for (const level of ["log", "info", "warn", "error", "debug"]) {
    const original = console[level];
    console[level] = function (...values) {
      send(level, values);
      return original.apply(this, values);
    };
  }
  // What the page sends with its own requests: the engine tells the
  // browser about a request, never about its body.
  const sent = (method, address, body) => {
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
  const realFetch = window.fetch;
  window.fetch = function (input, init) {
    const request = input instanceof Request ? input : null;
    sent(init?.method ?? request?.method ?? "GET", request?.url ?? input, init?.body);
    return realFetch.apply(this, arguments);
  };
  const opened = new WeakMap();
  const realOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, address) {
    opened.set(this, [method, address]);
    return realOpen.apply(this, arguments);
  };
  const realSend = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.send = function (body) {
    const [method, address] = opened.get(this) || ["GET", location.href];
    sent(method, address, body);
    return realSend.apply(this, arguments);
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
  addEventListener("error", (event) => {
    const where = event.filename ? ` (${event.filename}:${event.lineno})` : "";
    const source = event.filename ? `${event.filename}:${event.lineno}:${event.colno}` : "";
    send("error", [`Uncaught ${event.message}${where}`], source);
  });
  addEventListener("unhandledrejection", (event) => {
    send("error", [`Unhandled rejection: ${show(event.reason?.message ?? event.reason)}`], "");
  });
})();
