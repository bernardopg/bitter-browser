// Runs in the page's own world before the page's scripts, while an
// automation client emulates a device. It changes what the page's scripts
// are told about the device: the pixel ratio, touch and the place. Media
// queries about the pointer, hovering, the resolution and reduced motion
// are answered for the emulated device too, in `matchMedia` and in the
// style sheets the page may read: their conditions are rewritten. The
// page can see and change this code.
(() => {
  const config = __CONFIG__;
  const tell = (object, name, value) => {
    try {
      Object.defineProperty(object, name, { configurable: true, get: () => value });
    } catch {
      // A property the engine does not let scripts replace.
    }
  };
  if (config.scale) {
    tell(window, "devicePixelRatio", config.scale);
  }
  if (config.touch) {
    tell(navigator, "maxTouchPoints", 5);
    if (!("ontouchstart" in window)) {
      window.ontouchstart = null;
    }
  }
  // ---- Media queries --------------------------------------------------
  // A feature the device decides is replaced by a condition that is
  // always true or always false for the engine.
  const TRUE = "(min-width: 0px)";
  const FALSE = "(min-aspect-ratio: 100000/1)";
  const FEATURE =
    /\(\s*((?:min-|max-)?(?:-webkit-)?(?:min-|max-)?(?:any-pointer|pointer|any-hover|hover|resolution|device-pixel-ratio|prefers-reduced-motion))\s*(?::\s*([^)]*?))?\s*\)/gi;
  const dppx = (value) => {
    const match = /^([\d.]+)\s*(dppx|x|dpi|dpcm)?$/i.exec(String(value).trim());
    if (!match) {
      return null;
    }
    const number = Number(match[1]);
    switch ((match[2] || "dppx").toLowerCase()) {
      case "dpi":
        return number / 96;
      case "dpcm":
        return (number * 2.54) / 96;
      default:
        return number;
    }
  };
  // true or false for a feature the emulation decides, null otherwise.
  const decide = (name, value) => {
    name = name.toLowerCase().replace("-webkit-", "");
    const bound = /^(min|max)-/.exec(name)?.[1];
    const feature = name.replace(/^(min|max)-/, "");
    const given = value === undefined ? undefined : String(value).trim().toLowerCase();
    if (config.touch && (feature === "pointer" || feature === "any-pointer")) {
      return given === undefined ? true : given === "coarse";
    }
    if (config.touch && (feature === "hover" || feature === "any-hover")) {
      return given === undefined ? false : given === "none";
    }
    if (config.scale && (feature === "resolution" || feature === "device-pixel-ratio")) {
      if (given === undefined) {
        return true;
      }
      const wanted = feature === "device-pixel-ratio" ? Number(given) : dppx(given);
      if (wanted === null || Number.isNaN(wanted)) {
        return null;
      }
      if (bound === "min") {
        return config.scale >= wanted;
      }
      if (bound === "max") {
        return config.scale <= wanted;
      }
      return Math.abs(config.scale - wanted) < 0.001;
    }
    if (config.reduced_motion && feature === "prefers-reduced-motion") {
      return given === undefined ? true : given === "reduce";
    }
    return null;
  };
  const rewrite = (query) =>
    String(query).replace(FEATURE, (whole, name, value) => {
      const decided = decide(name, value);
      return decided === null ? whole : decided ? TRUE : FALSE;
    });
  const emulating = config.touch || config.scale || config.reduced_motion;

  const realMatch = window.__bitterRealMatchMedia || window.matchMedia;
  Object.defineProperty(window, "__bitterRealMatchMedia", { configurable: true, value: realMatch });
  window.matchMedia = function (query) {
    const list = realMatch.call(this, rewrite(query));
    tell(list, "media", String(query));
    return list;
  };

  // The conditions of the style sheets, rewritten from the page's own.
  const originals = (window.__bitterMediaOriginals ||= new WeakMap());
  const rewriteList = (list) => {
    if (!list) {
      return;
    }
    if (!originals.has(list)) {
      originals.set(list, list.mediaText);
    }
    const original = originals.get(list);
    const wanted = emulating ? rewrite(original) : original;
    if (list.mediaText !== wanted) {
      try {
        list.mediaText = wanted;
      } catch {
        // A list the engine does not let scripts change.
      }
    }
  };
  const rewriteRules = (rules) => {
    for (const rule of rules) {
      if (rule.media) {
        rewriteList(rule.media);
      }
      if (rule.styleSheet) {
        rewriteSheet(rule.styleSheet);
      }
      if (rule.cssRules) {
        rewriteRules(rule.cssRules);
      }
    }
  };
  const rewriteSheet = (sheet) => {
    rewriteList(sheet.media);
    let rules;
    try {
      rules = sheet.cssRules;
    } catch {
      return; // Another site's sheet: not readable.
    }
    rewriteRules(rules);
  };
  const rewriteAll = () => {
    for (const sheet of [...document.styleSheets, ...(document.adoptedStyleSheets || [])]) {
      rewriteSheet(sheet);
    }
  };
  if (!window.__bitterMediaWatch) {
    Object.defineProperty(window, "__bitterMediaWatch", { configurable: true, value: true });
    let queued = false;
    const later = () => {
      if (!queued) {
        queued = true;
        setTimeout(() => {
          queued = false;
          window.__bitterMediaRewrite?.();
        }, 0);
      }
    };
    new MutationObserver(later).observe(document, { childList: true, subtree: true });
    addEventListener("load", later, true);
    document.addEventListener("DOMContentLoaded", later);
  }
  Object.defineProperty(window, "__bitterMediaRewrite", { configurable: true, value: rewriteAll });
  rewriteAll();
  if (config.geolocation) {
    const [latitude, longitude] = config.geolocation;
    const position = () => ({
      coords: {
        latitude,
        longitude,
        accuracy: 10,
        altitude: null,
        altitudeAccuracy: null,
        heading: null,
        speed: null,
      },
      timestamp: Date.now(),
    });
    tell(navigator, "geolocation", {
      getCurrentPosition(found) {
        setTimeout(() => found(position()), 0);
      },
      watchPosition(found) {
        setTimeout(() => found(position()), 0);
        return 1;
      },
      clearWatch() {},
    });
  }
})();
