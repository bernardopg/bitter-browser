// Runs in the page's own world before the page's scripts, while an
// automation client has set mock rules, extra headers or offline mode. It
// stands between the page and its own requests (fetch and XMLHttpRequest).
// Loads the engine makes itself (documents, images, style sheets) do not
// pass here. The page can see and change this code.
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

  const online = Object.getOwnPropertyDescriptor(Navigator.prototype, "onLine");
  if (online?.get) {
    Object.defineProperty(Navigator.prototype, "onLine", {
      configurable: true,
      get() {
        return rules.offline ? false : online.get.call(this);
      },
    });
  }

  const realFetch = window.fetch;
  window.fetch = function (input, init) {
    if (rules.offline) {
      return Promise.reject(new TypeError("Load failed"));
    }
    const other = sentOn(absolute(input));
    if (other) {
      input = input instanceof Request ? new Request(other, input) : other;
    }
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
      return realFetch.call(this, new Request(request, { headers }));
    }
    return realFetch.call(this, input, init);
  };

  const prototype = XMLHttpRequest.prototype;
  const { open, send } = prototype;
  const opened = new WeakMap();
  prototype.open = function (method, address, ...rest) {
    address = sentOn(absolute(address)) ?? address;
    opened.set(this, absolute(address));
    return open.call(this, method, address, ...rest);
  };
  prototype.send = function (body) {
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
})();
