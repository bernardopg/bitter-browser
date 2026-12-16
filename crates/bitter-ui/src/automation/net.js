// Runs in the page's own world before the page's scripts, while an
// automation client has set mock rules, extra headers, rewrite rules or
// offline mode. It stands between the page and its own requests (fetch,
// XMLHttpRequest, beacons and form submissions). Loads the engine makes
// itself (documents, images, style sheets) do not pass here. The page can
// see and change this code.
(() => {
  const config = __CONFIG__;
  if (window.__bitterAgentNet) {
    window.__bitterAgentNet(config);
    return;
  }
  let rules = config;
  Object.defineProperty(window, "__bitterAgentNet", {
    value: (next) => {
      const was = rules.offline;
      rules = next;
      if (was !== next.offline) {
        dispatchEvent(new Event(next.offline ? "offline" : "online"));
      }
    },
  });
  const absolute = (input) => {
    try {
      const address = typeof input === "string" ? input : (input?.url ?? String(input));
      return new URL(address, document.baseURI).href;
    } catch {
      return String(input);
    }
  };
  const mock = (address) =>
    rules.mocks.find((rule) => new RegExp(`^${rule.regex}$`).test(address));
  // Where a request goes instead, when a rule sends it on. A request for
  // a rule's own target is left alone.
  const sentOn = (address) => {
    const rule = (rules.redirects || []).find(
      ([regex, to]) => address !== to && new RegExp(`^${regex}$`).test(address),
    );
    return rule ? rule[1] : null;
  };

  // ---- Rewrite rules: another method or body ------------------------------
  const rewrite = (address) =>
    (rules.rewrites || []).find((rule) => new RegExp(`^${rule.regex}$`).test(address));
  const NO_BODY = ["GET", "HEAD"];
  // Tells the browser what a rewritten request really sends, for
  // `network --bodies`: it takes the place of what the page asked to send.
  const reporter = window.webkit?.messageHandlers?.bitterAgentConsole;
  const report = (method, address, body) => {
    try {
      let shown = "";
      if (typeof body === "string") {
        shown = body;
      } else if (body instanceof URLSearchParams) {
        shown = body.toString();
      } else if (body instanceof FormData) {
        shown = [...body]
          .map(([name, value]) =>
            typeof value === "string"
              ? `${encodeURIComponent(name)}=${encodeURIComponent(value)}`
              : `${encodeURIComponent(name)}=(file ${value.name}, ${value.size} bytes)`,
          )
          .join("&");
      } else if (body !== null && body !== undefined) {
        shown = "(binary data)";
      }
      reporter?.postMessage(
        JSON.stringify({
          rewritten: { method: String(method).toUpperCase(), url: absolute(address), body: shown.slice(0, 65536) },
        }),
      );
    } catch {
      // The request goes out all the same.
    }
  };
  const text = (value) => (typeof value === "string" ? value : JSON.stringify(value));
  // Sets the rule's fields in a list of names and values, such as a form.
  const setFields = (target, rule) => {
    for (const [name, value] of rule.set) {
      target.delete(name);
      if (value !== null) {
        target.append(name, text(value));
      }
    }
    return target;
  };
  // The body to send instead of `body`: the rule's own, or the page's with
  // the rule's fields set. A body the fields cannot be set in is kept.
  const changeBody = (body, rule, type = "") => {
    if (rule.body !== null && rule.body !== undefined) {
      return rule.body;
    }
    if (!rule.set.length) {
      return body;
    }
    if (body instanceof FormData) {
      const copy = new FormData();
      for (const [name, value] of body) {
        copy.append(name, value);
      }
      return setFields(copy, rule);
    }
    if (body instanceof URLSearchParams) {
      return setFields(new URLSearchParams(body), rule);
    }
    if (body === null || body === undefined || body === "") {
      return JSON.stringify(Object.fromEntries(rule.set.filter(([, value]) => value !== null)));
    }
    if (typeof body !== "string") {
      return body;
    }
    try {
      const parsed = JSON.parse(body);
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        for (const [name, value] of rule.set) {
          if (value === null) {
            delete parsed[name];
          } else {
            parsed[name] = value;
          }
        }
        return JSON.stringify(parsed);
      }
    } catch {
      // Not JSON: perhaps a form.
    }
    if (type.includes("x-www-form-urlencoded") || /^[^=&\s]+=[^&]*(&[^=&\s]+=[^&]*)*$/.test(body)) {
      return setFields(new URLSearchParams(body), rule).toString();
    }
    return body;
  };
  // A request of `fetch` with the rule's method and body.
  const rewritten = async (request, rule) => {
    const method = rule.method || request.method;
    const type = request.headers.get("content-type") || "";
    let body = null;
    if (!NO_BODY.includes(request.method)) {
      body = type.includes("multipart/form-data")
        ? await request.formData()
        : type.includes("x-www-form-urlencoded")
          ? new URLSearchParams(await request.text())
          : await request.text();
    }
    body = NO_BODY.includes(method) ? null : changeBody(body, rule, type);
    report(method, request.url, body);
    const headers = new Headers(request.headers);
    if (body instanceof FormData || body instanceof URLSearchParams) {
      // The engine writes the type of these bodies itself.
      headers.delete("content-type");
    } else if (body !== null && !type && rule.set.length && rule.body == null) {
      headers.set("content-type", "application/json");
    }
    return new Request(request.url, {
      method,
      headers,
      body,
      mode: request.mode,
      credentials: request.credentials,
      cache: request.cache,
      redirect: request.redirect,
      referrer: request.referrer,
      referrerPolicy: request.referrerPolicy,
      integrity: request.integrity,
      keepalive: request.keepalive,
      signal: request.signal,
    });
  };

  // A made-up answer of the extension has a bitter-mock: address,
  // bitter-mock://HOST/rule/N?ADDRESS; the page is told the address it
  // stands for.
  const mockAddress = /^bitter-mock:\/\/[^/?#]*\/rule\/\d+\?/;
  const original = (address) => {
    const text = String(address || "");
    const match = mockAddress.exec(text);
    if (!match) {
      return text;
    }
    try {
      return decodeURIComponent(text.slice(match[0].length));
    } catch {
      return text;
    }
  };
  for (const [proto, name] of [
    [Response.prototype, "url"],
    [XMLHttpRequest.prototype, "responseURL"],
  ]) {
    const real = Object.getOwnPropertyDescriptor(proto, name);
    if (real?.get) {
      Object.defineProperty(proto, name, {
        configurable: true,
        get() {
          return original(real.get.call(this));
        },
      });
    }
  }

  const online = Object.getOwnPropertyDescriptor(Navigator.prototype, "onLine");
  if (online?.get) {
    Object.defineProperty(Navigator.prototype, "onLine", {
      configurable: true,
      get() {
        return rules.offline ? false : online.get.call(this);
      },
    });
  }

  // What happens to a request of `fetch` after the rewrite rules: a
  // made-up answer, or the request with the extra headers.
  const finish = (page, input, init) => {
    const rule = mock(absolute(input));
    if (rule) {
      return Promise.resolve(
        new Response(rule.body, {
          status: rule.status,
          headers: { "Content-Type": rule.content_type },
        }),
      );
    }
    if (rules.headers.length) {
      const request = new Request(input, init);
      const headers = new Headers(request.headers);
      for (const [name, value] of rules.headers) {
        headers.set(name, value);
      }
      return realFetch.call(page, new Request(request, { headers }));
    }
    return realFetch.call(page, input, init);
  };

  const realFetch = window.fetch;
  window.fetch = function (input, init) {
    if (rules.offline) {
      return Promise.reject(new TypeError("Load failed"));
    }
    const other = sentOn(absolute(input));
    if (other) {
      input = input instanceof Request ? new Request(other, input) : other;
    }
    const change = rewrite(absolute(input));
    if (change) {
      return rewritten(new Request(input, init), change).then((request) => finish(this, request));
    }
    return finish(this, input, init);
  };

  const prototype = XMLHttpRequest.prototype;
  const { open, send, setRequestHeader } = prototype;
  const opened = new WeakMap();
  // The rewrite rule, the method and the content type of a request.
  const changes = new WeakMap();
  prototype.open = function (method, address, ...rest) {
    address = sentOn(absolute(address)) ?? address;
    opened.set(this, absolute(address));
    const change = rewrite(absolute(address));
    if (change) {
      method = change.method || method;
      changes.set(this, { rule: change, method: String(method).toUpperCase(), type: "" });
    } else {
      changes.delete(this);
    }
    return open.call(this, method, address, ...rest);
  };
  prototype.setRequestHeader = function (name, value) {
    const change = changes.get(this);
    if (change && String(name).toLowerCase() === "content-type") {
      change.type = String(value);
    }
    return setRequestHeader.call(this, name, value);
  };
  prototype.send = function (body) {
    const change = changes.get(this);
    if (change) {
      body = NO_BODY.includes(change.method) ? null : changeBody(body ?? null, change.rule, change.type);
      if (typeof body === "string" && !change.type && change.rule.set.length && change.rule.body == null) {
        setRequestHeader.call(this, "Content-Type", "application/json");
      }
      report(change.method, opened.get(this), body);
    }
    const address = opened.get(this);
    const rule = address && mock(address);
    if (address && (rules.offline || rule)) {
      const set = (name, value) =>
        Object.defineProperty(this, name, { configurable: true, get: () => value });
      const tell = (...events) => {
        for (const event of events) {
          this.dispatchEvent(
            event === "readystatechange" ? new Event(event) : new ProgressEvent(event),
          );
        }
      };
      setTimeout(() => {
        set("readyState", 4);
        if (rules.offline) {
          set("status", 0);
          tell("readystatechange", "error", "loadend");
          return;
        }
        let parsed = rule.body;
        if (this.responseType === "json") {
          try {
            parsed = JSON.parse(rule.body);
          } catch {
            parsed = null;
          }
        }
        set("status", rule.status);
        set("statusText", "");
        set("responseURL", address);
        set("response", parsed);
        if (!this.responseType || this.responseType === "text") {
          set("responseText", rule.body);
        }
        this.getResponseHeader = (name) =>
          String(name).toLowerCase() === "content-type" ? rule.content_type : null;
        this.getAllResponseHeaders = () => `content-type: ${rule.content_type}\r\n`;
        tell("readystatechange", "load", "loadend");
      }, 0);
      return undefined;
    }
    for (const [name, value] of rules.headers) {
      try {
        this.setRequestHeader(name, value);
      } catch {
        // A header the engine does not let scripts set.
      }
    }
    return send.call(this, body);
  };

  // ---- Beacons ----------------------------------------------------------
  if (navigator.sendBeacon) {
    // The console script may have put its own `sendBeacon` on
    // `navigator` already: this one goes in front of it.
    const beacon = navigator.sendBeacon;
    navigator.sendBeacon = function (address, data) {
      const change = rewrite(absolute(address));
      if (!change) {
        return beacon.call(this, address, data);
      }
      const body = changeBody(data ?? null, change);
      report(change.method || "POST", address, body);
      if (change.method && change.method !== "POST") {
        // A beacon is always POST: another method goes as a request that
        // outlives the page the same way.
        window.fetch(address, {
          method: change.method,
          body: NO_BODY.includes(change.method) ? null : body,
          keepalive: true,
          credentials: "include",
        }).catch(() => {});
        return true;
      }
      return beacon.call(this, address, body);
    };
  }

  // ---- Form submissions ---------------------------------------------------
  // The engine sends a form itself. When a rule matches where a form goes,
  // the submission is held once the page's own listeners on the form and
  // the document had their turn and did not cancel it (this listener is
  // on the window, the last stop of the event): the browser then sends a
  // copy of the form with the rule's fields and method (GET or POST, the
  // methods a form has), unless a later listener of the window cancels it.
  addEventListener(
    "submit",
    (event) => {
      const form = event.target;
      if (!(form instanceof HTMLFormElement) || event.defaultPrevented) {
        return;
      }
      const submitter = event.submitter;
      const action = absolute(submitter?.getAttribute("formaction") ? submitter.formAction : form.action);
      const change = rewrite(action);
      if (!change) {
        return;
      }
      let cancelled = false;
      Event.prototype.preventDefault.call(event);
      Object.defineProperty(event, "preventDefault", {
        configurable: true,
        value: () => {
          cancelled = true;
        },
      });
      Object.defineProperty(event, "defaultPrevented", { configurable: true, get: () => cancelled });
      Object.defineProperty(event, "returnValue", {
        configurable: true,
        get: () => !cancelled,
        set: (value) => {
          if (value === false) {
            cancelled = true;
          }
        },
      });
      // After every listener of the page had its turn.
      setTimeout(() => {
        if (cancelled) {
          return;
        }
        const fields = setFields(new FormData(form, submitter ?? undefined), change);
        const copy = document.createElement("form");
        const method = change.method === "GET" || change.method === "POST"
          ? change.method
          : (submitter?.getAttribute("formmethod") ? submitter.formMethod : form.method);
        copy.method = method;
        copy.action = action;
        copy.target = submitter?.getAttribute("formtarget") ? submitter.formTarget : form.target;
        copy.enctype = submitter?.getAttribute("formenctype") ? submitter.formEnctype : form.enctype;
        copy.acceptCharset = form.acceptCharset;
        copy.hidden = true;
        for (const [name, value] of fields) {
          const input = document.createElement("input");
          input.name = name;
          if (value instanceof File) {
            input.type = "file";
            const files = new DataTransfer();
            files.items.add(value);
            input.files = files.files;
          } else {
            input.type = "hidden";
            input.value = value;
          }
          copy.append(input);
        }
        if (copy.method === "post") {
          report("POST", action, fields);
        }
        (document.body || document.documentElement).append(copy);
        HTMLFormElement.prototype.submit.call(copy);
        copy.remove();
      }, 0);
    },
    false,
  );
})();
