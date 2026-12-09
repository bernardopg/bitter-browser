// Runs in the agent's script world of the top document, from the start of
// every load, while the tab is under automation. The page cannot see it.
//
// WebKitGTK 2.54 reports neither layout shifts nor long tasks, so this
// script measures both itself:
//
// - Layout shifts. After anything that can move the page (a change to the
//   document, a loaded image, style sheet or font, a size change), the
//   script compares where the visible elements start with where they
//   started the frame before. Elements that moved by 3 pixels or more
//   make a shift, scored as Chrome scores it: the part of the viewport
//   the moved elements cover, before and after, times how far the farthest
//   one moved, as a part of the viewport's longer side. Scrolling, a
//   change of the window's size and running CSS animations are not
//   shifts; shifts within 500 ms of a click or a key are marked as
//   expected (`input`).
// - Long tasks. A timer that should fire every 50 ms is late by as long
//   as the page's thread was busy. From the start of the load until 10
//   seconds after it, each delay of 50 ms or more counts as a long task.
// - Interactions come from the engine's own event timing: the longest
//   time from an input to the next paint, per interaction.
(() => {
  if (window !== window.top || globalThis.__bitterAgentVitals) {
    return;
  }
  // Chrome does not count moves smaller than this, in CSS pixels.
  const MOVE_PX = 3;
  // Shifts this soon after input are expected.
  const INPUT_MS = 500;
  // The viewport is divided into this many cells a side to add up the
  // area the moved elements cover.
  const GRID = 48;
  const MAX_ELEMENTS = 4000;
  const MAX_SHIFTS = 300;
  const MAX_PAUSES = 300;
  const SAMPLE_MS = 50;
  const AFTER_LOAD_MS = 10000;
  const REPLACED = new Set([
    "IMG", "VIDEO", "CANVAS", "IFRAME", "EMBED", "OBJECT", "SVG", "svg", "INPUT", "BUTTON",
    "SELECT", "TEXTAREA", "PICTURE",
  ]);

  const vitals = {
    shifts: [],
    pauses: [],
    lastInput: -Infinity,
    // interactionId -> { duration, name, target, at }
    interactions: new Map(),
    firstInput: null,
    sampling: true,
  };
  Object.defineProperty(globalThis, "__bitterAgentVitals", { value: vitals });

  // ---- Input --------------------------------------------------------------
  const input = () => {
    vitals.lastInput = performance.now();
  };
  for (const type of ["pointerdown", "mousedown", "keydown", "touchstart"]) {
    addEventListener(type, input, { capture: true, passive: true });
  }

  // ---- Layout shifts -------------------------------------------------------
  let positions = new WeakMap();
  let scheduled = false;
  let rebase = false;
  let painted = false;

  const leaf = (element) => {
    if (element.childElementCount === 0 || REPLACED.has(element.tagName)) {
      return true;
    }
    for (const node of element.childNodes) {
      if (node.nodeType === Node.TEXT_NODE && node.data.trim()) {
        return true;
      }
    }
    return false;
  };

  // Elements under a running CSS animation or transition move by design.
  const animated = () => {
    const moving = new Set();
    for (const animation of document.getAnimations?.() ?? []) {
      const target = animation.effect?.target;
      if (animation.playState === "running" && target instanceof Element && !moving.has(target)) {
        moving.add(target);
        for (const inner of target.getElementsByTagName("*")) {
          moving.add(inner);
        }
      }
    }
    return moving;
  };

  // The part of the viewport the rectangles cover, from 0 to 1.
  const coverage = (rectangles, width, height) => {
    const cells = new Uint8Array(GRID * GRID);
    let covered = 0;
    for (const [x, y, w, h] of rectangles) {
      const left = Math.max(0, Math.floor((x / width) * GRID));
      const right = Math.min(GRID, Math.ceil(((x + w) / width) * GRID));
      const top = Math.max(0, Math.floor((y / height) * GRID));
      const bottom = Math.min(GRID, Math.ceil(((y + h) / height) * GRID));
      for (let row = top; row < bottom; row += 1) {
        for (let column = left; column < right; column += 1) {
          const cell = row * GRID + column;
          if (!cells[cell]) {
            cells[cell] = 1;
            covered += 1;
          }
        }
      }
    }
    return covered / (GRID * GRID);
  };

  const check = () => {
    scheduled = false;
    const body = document.body;
    if (!body) {
      return;
    }
    if (!painted) {
      // Nothing moves on screen before the first paint.
      painted = performance.getEntriesByType("paint").length > 0;
      rebase = true;
    }
    const width = document.documentElement.clientWidth || innerWidth;
    const height = document.documentElement.clientHeight || innerHeight;
    const [scrollLeft, scrollTop] = [scrollX, scrollY];
    const fresh = rebase;
    rebase = false;
    const moving = animated();
    const moved = [];
    let distance = 0;
    let seen = 0;
    const next = new WeakMap();
    for (const element of body.getElementsByTagName("*")) {
      if (seen >= MAX_ELEMENTS) {
        break;
      }
      if (!leaf(element)) {
        continue;
      }
      seen += 1;
      const rect = element.getBoundingClientRect();
      if (!rect.width && !rect.height) {
        continue;
      }
      // Where the element starts in the document, so scrolling the
      // window moves nothing.
      const now = [rect.left + scrollLeft, rect.top + scrollTop, rect.width, rect.height];
      next.set(element, now);
      const before = positions.get(element);
      if (!before || fresh || moving.has(element)) {
        continue;
      }
      const [dx, dy] = [now[0] - before[0], now[1] - before[1]];
      if (Math.abs(dx) < MOVE_PX && Math.abs(dy) < MOVE_PX) {
        continue;
      }
      const from = [before[0] - scrollLeft, before[1] - scrollTop, before[2], before[3]];
      const to = [rect.left, rect.top, rect.width, rect.height];
      const shown = ([x, y, w, h]) => x < width && y < height && x + w > 0 && y + h > 0;
      if (!shown(from) && !shown(to)) {
        continue;
      }
      moved.push({ element, from, to });
      distance = Math.max(distance, Math.abs(dx), Math.abs(dy));
    }
    positions = next;
    if (!moved.length || !painted) {
      return;
    }
    const impact = coverage(
      moved.flatMap((shift) => [shift.from, shift.to]),
      width,
      height,
    );
    const value = impact * Math.min(1, distance / Math.max(width, height));
    if (value <= 0 || vitals.shifts.length >= MAX_SHIFTS) {
      return;
    }
    const at = performance.now();
    const area = ([, , w, h]) => w * h;
    vitals.shifts.push({
      at,
      value,
      input: at - vitals.lastInput < INPUT_MS,
      sources: moved
        .sort((a, b) => area(b.to) - area(a.to))
        .slice(0, 5)
        .map(({ element, from, to }) => ({
          element,
          from: from.map(Math.round),
          to: to.map(Math.round),
        })),
    });
  };

  const schedule = () => {
    if (!scheduled) {
      scheduled = true;
      requestAnimationFrame(check);
    }
  };
  const again = () => {
    rebase = true;
    schedule();
  };

  const start = () => {
    new MutationObserver(schedule).observe(document, {
      childList: true,
      subtree: true,
      attributes: true,
      characterData: true,
    });
    new ResizeObserver(schedule).observe(document.documentElement);
    addEventListener("load", schedule, { capture: true, passive: true });
    addEventListener("error", schedule, { capture: true, passive: true });
    addEventListener("scroll", again, { capture: true, passive: true });
    addEventListener("resize", again, { passive: true });
    document.fonts?.addEventListener("loadingdone", schedule);
    schedule();
  };
  if (document.documentElement) {
    start();
  } else {
    new MutationObserver((_, observer) => {
      if (document.documentElement) {
        observer.disconnect();
        start();
      }
    }).observe(document, { childList: true });
  }

  // ---- Long tasks ----------------------------------------------------------
  let last = performance.now();
  const timer = setInterval(() => {
    const now = performance.now();
    const late = now - last - SAMPLE_MS;
    if (late >= 50 && vitals.pauses.length < MAX_PAUSES) {
      vitals.pauses.push({ at: Math.round(last), ms: Math.round(late) });
    }
    last = now;
  }, SAMPLE_MS);
  addEventListener("load", () => {
    setTimeout(() => {
      clearInterval(timer);
      vitals.sampling = false;
    }, AFTER_LOAD_MS);
  });

  // ---- Interactions --------------------------------------------------------
  const types = PerformanceObserver.supportedEntryTypes ?? [];
  if (types.includes("event")) {
    try {
      new PerformanceObserver((list) => {
        for (const entry of list.getEntries()) {
          if (!entry.interactionId) {
            continue;
          }
          const known = vitals.interactions.get(entry.interactionId);
          if (!known || entry.duration > known.duration) {
            vitals.interactions.set(entry.interactionId, {
              duration: entry.duration,
              name: entry.name,
              target: entry.target,
              at: entry.startTime,
            });
          }
        }
      }).observe({ type: "event", buffered: true, durationThreshold: 16 });
    } catch {
      // Without event timing there is nothing to report.
    }
  }
  if (types.includes("first-input")) {
    try {
      new PerformanceObserver((list) => {
        const entry = list.getEntries()[0];
        if (entry && !vitals.firstInput) {
          vitals.firstInput = {
            delay: entry.processingStart - entry.startTime,
            name: entry.name,
            target: entry.target,
          };
        }
      }).observe({ type: "first-input", buffered: true });
    } catch {
      // As above.
    }
  }
})();
