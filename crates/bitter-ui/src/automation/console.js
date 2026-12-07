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
  const send = (level, values) => {
    try {
      const text = values.map(show).join(" ").slice(0, 4000);
      handler.postMessage(JSON.stringify({ level, text }));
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
  addEventListener("error", (event) => {
    const where = event.filename ? ` (${event.filename}:${event.lineno})` : "";
    send("error", [`Uncaught ${event.message}${where}`]);
  });
  addEventListener("unhandledrejection", (event) => {
    send("error", [`Unhandled rejection: ${show(event.reason?.message ?? event.reason)}`]);
  });
})();
