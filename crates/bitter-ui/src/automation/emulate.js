// Runs in the page's own world before the page's scripts, while an
// automation client emulates a device. It changes what the page's scripts
// are told about the device: the pixel ratio, touch and the place. The
// page is drawn as before; only the answers to these questions change.
// The page can see and change this code.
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
  if (config.reduced_motion) {
    // The engine takes this preference from the desktop, which the browser
    // also changes; where the engine does not follow, scripts that ask
    // are answered here. Style sheets are not.
    const real = window.matchMedia;
    window.matchMedia = function (query) {
      const list = real.call(this, query);
      const asked = /prefers-reduced-motion\s*:\s*(reduce|no-preference)/.exec(String(query));
      if (asked) {
        tell(list, "matches", asked[1] === "reduce");
      }
      return list;
    };
  }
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
