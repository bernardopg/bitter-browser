// The page side of automation. The browser runs this file as the body of
// an async function in its own script world ("BitterAgent"), with three
// arguments: `operation` (a name), `input` (a JSON string) and `key` (a
// secret of the browser, for frames of other sites). The world shares the
// document with the page but not its JavaScript objects, so the page
// cannot see or change anything here.
//
// In a frame the same file is a user script: the top document cannot
// reach into a frame of another site, so that frame runs the operations
// itself when the document above it asks (see "Frames of other sites").
//
// The function returns a JSON string: {"ok": result} or
// {"error": {"kind": ..., "message": ...}} with a kind of the control
// protocol.

const state = (globalThis.__bitterAgent ||= {
  next: 1,
  references: new Map(),
  byElement: new WeakMap(),
  // The frames of other sites of the last snapshot: "f1" and so on.
  nextFrame: 1,
  frames: new Map(),
  frameNames: new WeakMap(),
});

class Failure extends Error {
  constructor(kind, message) {
    super(message);
    this.kind = kind;
  }
}

const clean = (text) => (text || "").replace(/\s+/g, " ").trim();
const clip = (text, length) =>
  text.length > length ? text.slice(0, length - 1) + "…" : text;

// ---- Frames of other sites -----------------------------------------------
//
// A document cannot read a frame of another site. Such a frame runs this
// file too, and answers when the document above it asks. Three things
// keep that from becoming a way around the browser's own separation of
// sites:
//
// - The frame answers only a request that carries a token made from the
//   browser's secret and the frame's own origin. Page scripts have neither
//   the secret nor a way to read this script world.
// - The token is sent with the frame's origin as the only allowed
//   receiver, so a frame that claims another origin never gets that
//   origin's token.
// - Answers travel through a message port that only this script world
//   holds, never through a message to a window, which page scripts hear.

// SHA-256 of a text, as hexadecimal digits. The engine's own
// implementation (crypto.subtle) exists only on secure pages.
function sha256(text) {
  const rotate = (value, by) => (value >>> by) | (value << (32 - by));
  // The constants: the first bits of the square and cube roots of the
  // first primes.
  const hash = [];
  const round = [];
  for (let candidate = 2; round.length < 64; candidate += 1) {
    let prime = true;
    for (let divisor = 2; divisor * divisor <= candidate; divisor += 1) {
      if (candidate % divisor === 0) {
        prime = false;
        break;
      }
    }
    if (prime) {
      const fraction = (root) => ((root - Math.floor(root)) * 2 ** 32) >>> 0;
      if (hash.length < 8) {
        hash.push(fraction(Math.sqrt(candidate)));
      }
      round.push(fraction(Math.cbrt(candidate)));
    }
  }
  const bytes = [...new TextEncoder().encode(text)];
  const bits = bytes.length * 8;
  bytes.push(0x80);
  while (bytes.length % 64 !== 56) {
    bytes.push(0);
  }
  for (let shift = 56; shift >= 0; shift -= 8) {
    bytes.push(shift >= 32 ? Math.floor(bits / 2 ** shift) & 0xff : (bits >>> shift) & 0xff);
  }
  for (let start = 0; start < bytes.length; start += 64) {
    const words = [];
    for (let index = 0; index < 64; index += 1) {
      if (index < 16) {
        const at = start + index * 4;
        words.push(
          ((bytes[at] << 24) | (bytes[at + 1] << 16) | (bytes[at + 2] << 8) | bytes[at + 3]) >>> 0,
        );
      } else {
        const early = words[index - 15];
        const late = words[index - 2];
        const first = rotate(early, 7) ^ rotate(early, 18) ^ (early >>> 3);
        const second = rotate(late, 17) ^ rotate(late, 19) ^ (late >>> 10);
        words.push((words[index - 16] + first + words[index - 7] + second) >>> 0);
      }
    }
    let [a, b, c, d, e, f, g, h] = hash;
    for (let index = 0; index < 64; index += 1) {
      const mixed = rotate(e, 6) ^ rotate(e, 11) ^ rotate(e, 25);
      const choice = (e & f) ^ (~e & g);
      const one = (h + mixed + choice + round[index] + words[index]) >>> 0;
      const turned = rotate(a, 2) ^ rotate(a, 13) ^ rotate(a, 22);
      const majority = (a & b) ^ (a & c) ^ (b & c);
      const two = (turned + majority) >>> 0;
      h = g;
      g = f;
      f = e;
      e = (d + one) >>> 0;
      d = c;
      c = b;
      b = a;
      a = (one + two) >>> 0;
    }
    [a, b, c, d, e, f, g, h].forEach((value, index) => {
      hash[index] = (hash[index] + value) >>> 0;
    });
  }
  return hash.map((value) => value.toString(16).padStart(8, "0")).join("");
}

function frameToken(origin) {
  return sha256(`${key}\n${origin}\n${key}`);
}

// How long a frame may take to answer that it is there.
const FRAME_WAIT = 3000;
// How often a frame that has not answered is greeted again: a greeting
// sent before the frame's script listens is lost, and a busy frame starts
// late.
const GREET_EVERY = 200;
// How long a frame that answered may take to run an operation.
const CALL_WAIT = 10000;
// How deep frames of other sites are followed into one another.
const MAX_FRAME_DEPTH = 3;

// Whether a frame's document is out of reach from here.
function isForeign(frame) {
  try {
    return !frame.contentDocument;
  } catch {
    return true;
  }
}

// Asks a frame of another site to run an operation. Resolves with the
// frame's answer, or with nothing when it does not answer: the frame has
// FRAME_WAIT to greet, and is greeted again every GREET_EVERY until it
// answers, in case it missed a greeting while it started; then CALL_WAIT
// to run the operation.
function askFrame(frame, operation, input) {
  return new Promise((resolve) => {
    const inner = frame.contentWindow;
    if (!inner || !key) {
      resolve(null);
      return;
    }
    let done = false;
    let greeted = false;
    let timer;
    const finish = (value) => {
      if (!done) {
        done = true;
        clearTimeout(timer);
        // Why the last frame that gave nothing did not answer.
        state.frameSilence = value !== null ? null : greeted ? "operation" : "greeting";
        resolve(value);
      }
    };
    timer = setTimeout(() => finish(null), FRAME_WAIT);
    const greet = () => {
      const hello = new MessageChannel();
      hello.port1.onmessage = (greeting) => {
        if (greeted || done) {
          return;
        }
        greeted = true;
        const origin = greeting.data?.origin;
        if (typeof origin !== "string" || !/^https?:\/\/[^/]+$/.test(origin)) {
          finish(null);
          return;
        }
        clearTimeout(timer);
        timer = setTimeout(() => finish(null), CALL_WAIT);
        const call = new MessageChannel();
        call.port1.onmessage = (answer) => {
          finish(typeof answer.data === "string" ? answer.data : null);
        };
        try {
          inner.postMessage(
            {
              bitterAgent: "call",
              token: frameToken(origin),
              operation,
              input: JSON.stringify(input),
            },
            origin,
            [call.port2],
          );
        } catch {
          finish(null);
        }
      };
      try {
        inner.postMessage({ bitterAgent: "hello" }, "*", [hello.port2]);
      } catch {
        finish(null);
      }
    };
    greet();
    const again = setInterval(() => {
      if (greeted || done) {
        clearInterval(again);
      } else {
        greet();
      }
    }, GREET_EVERY);
  });
}

// In a frame: answers the document above. Called once, when the frame's
// document starts.
function listen() {
  if (state.listens || window === window.top) {
    return {};
  }
  state.listens = true;
  addEventListener(
    "message",
    (event) => {
      const data = event.data;
      const port = event.ports?.[0];
      if (!data || typeof data.bitterAgent !== "string" || !port) {
        return;
      }
      // The page's own scripts do not hear these messages.
      event.stopImmediatePropagation();
      if (event.source !== window.parent) {
        return;
      }
      if (data.bitterAgent === "hello") {
        port.postMessage({ origin: location.origin });
      } else if (data.bitterAgent === "call" && data.token === frameToken(location.origin)) {
        globalThis
          .__bitterAgentRun(String(data.operation), String(data.input), key)
          .then((answer) => port.postMessage(answer));
      }
    },
    true,
  );
  return {};
}

// The name of a frame of another site in references: "f1" and so on.
function frameName(frame) {
  let name = state.frameNames.get(frame);
  if (!name) {
    name = "f" + state.nextFrame++;
    state.frameNames.set(frame, name);
    state.frames.set(name, frame);
  }
  return name;
}

// Every frame of another site below `root`, through frames of this site
// and open shadow roots.
function foreignFrames(root, found = []) {
  for (const element of root.querySelectorAll("*")) {
    if (element.shadowRoot) {
      foreignFrames(element.shadowRoot, found);
    }
    if (element.tagName.toUpperCase() !== "IFRAME" || isHidden(element)) {
      continue;
    }
    if (isForeign(element)) {
      found.push(element);
    } else if (element.contentDocument.body) {
      foreignFrames(element.contentDocument, found);
    }
  }
  return found;
}

// The lines of the snapshots of the frames of other sites, by frame.
let frameLines = new Map();

async function readFrames(depth) {
  frameLines = new Map();
  for (const [name, frame] of state.frames) {
    if (!frame.isConnected) {
      state.frames.delete(name);
    }
  }
  if (depth >= MAX_FRAME_DEPTH || !document.body) {
    return;
  }
  await Promise.all(
    foreignFrames(document).map(async (frame) => {
      const name = frameName(frame);
      const answer = await askFrame(frame, "snapshot", {
        max_chars: 2000000,
        offset: 0,
        depth: depth + 1,
      });
      let text;
      try {
        text = JSON.parse(answer).ok.snapshot;
      } catch {
        return;
      }
      // The frame's references, as this document names them.
      const lines = String(text)
        .replace(/\[(ref|frame)=((?:f\d+\.)*[ef]\d+)\]/g, `[$1=${name}.$2]`)
        .split("\n")
        .filter((line) => line !== "- text: (the page is empty)");
      frameLines.set(frame, lines);
    }),
  );
}

// The frame a target names, and the target inside it: "f1.e3" is the
// element e3 of the frame f1.
function inFrame(target) {
  const match = /^(f\d+)\.(.+)$/.exec(target?.ref || "");
  if (!match) {
    return null;
  }
  const frame = state.frames.get(match[1]);
  if (!frame || !frame.isConnected) {
    throw new Failure(
      "no_such_element",
      `The frame ${match[1]} is not in the page any more. Take a new snapshot.`,
    );
  }
  return { frame, target: { ref: match[2] } };
}

// Runs an operation on an element of a frame of another site, in that
// frame.
// Runs an operation in a frame of another site and returns its result.
async function callFrame(frame, operation, input) {
  const answer = await askFrame(frame, operation, input);
  let parsed = null;
  try {
    parsed = answer === null ? null : JSON.parse(answer);
  } catch {
    // Not an answer of this script: reported below.
  }
  if (!parsed || typeof parsed !== "object") {
    throw new Failure(
      "no_such_element",
      state.frameSilence === "operation"
        ? `The frame did not finish “${operation}” in time.`
        : "The frame did not answer. Take a new snapshot.",
    );
  }
  if (parsed.error) {
    throw new Failure(parsed.error.kind, parsed.error.message);
  }
  return parsed.ok;
}

async function forward(operation, input, { frame, target }) {
  const result = await callFrame(frame, operation, { ...input, target });
  if (result && typeof result === "object") {
    // A link followed inside the frame loads the frame, not this page.
    delete result.navigates;
    // A place in the frame, as this document sees it.
    if (Array.isArray(result.pointer)) {
      const box = frame.getBoundingClientRect();
      result.pointer = [
        result.pointer[0] + box.left + frame.clientLeft,
        result.pointer[1] + box.top + frame.clientTop,
      ];
    }
    if (typeof result.x === "number" && typeof result.y === "number") {
      const box = frame.getBoundingClientRect();
      result.x += box.left + frame.clientLeft;
      result.y += box.top + frame.clientTop;
      if (typeof result.viewport === "number") {
        result.viewport = innerWidth;
      }
    }
  }
  return result;
}

// ---- Elements ------------------------------------------------------------

function referenceOf(element) {
  let reference = state.byElement.get(element);
  if (!reference) {
    reference = "e" + state.next++;
    state.byElement.set(element, reference);
    // A strong reference: the engine drops the script's view of an element
    // that nothing else holds, and a weak one would be gone at the next
    // call. Elements that left the page are forgotten at each snapshot.
    state.references.set(reference, element);
  }
  return reference;
}

function resolve(target) {
  if (target.ref) {
    const element = state.references.get(target.ref);
    if (!element || !element.isConnected) {
      throw new Failure(
        "no_such_element",
        `Element ${target.ref} is not in the page any more. Take a new snapshot.`,
      );
    }
    return element;
  }
  if (target.text !== undefined) {
    return byText(target.text);
  }
  let element;
  try {
    element = document.querySelector(target.selector);
  } catch {
    throw new Failure("invalid_params", `“${target.selector}” is not a CSS selector.`);
  }
  if (!element) {
    throw new Failure("no_such_element", `No element matches “${target.selector}”.`);
  }
  return element;
}

// The element a person would call by this text: a link, a button or a
// field whose name is the text, else one whose name contains it. Names
// are compared without regard to case. More than one match is an error
// that lists them, so the client can choose by reference.
function byText(wanted) {
  const { exact, partial } = textMatches(wanted);
  const found = exact.length ? exact : partial;
  if (found.length === 1) {
    return found[0];
  }
  if (!found.length) {
    throw new Failure(
      "no_such_element",
      `No link, button or field is named “${clip(clean(wanted), 80)}”. Take a snapshot to see the names.`,
    );
  }
  const listed = found
    .slice(0, 5)
    .map((element) => `${describe(element)} [ref=${referenceOf(element)}]`)
    .join(", ");
  throw new Failure(
    "no_such_element",
    `${found.length} elements are named “${clip(clean(wanted), 80)}”: ${listed}. Use a reference.`,
  );
}

// The elements of this document and its frames of the same site whose
// name is the text, and those whose name contains it.
function textMatches(wanted) {
  const text = clean(wanted).toLowerCase();
  const exact = [];
  const partial = [];
  const visit = (root) => {
    for (const element of root.querySelectorAll("*")) {
      if (element.shadowRoot) {
        visit(element.shadowRoot);
      }
      if (element.tagName.toUpperCase() === "IFRAME") {
        try {
          if (element.contentDocument?.body) {
            visit(element.contentDocument);
          }
        } catch {
          // Another site's frame: its elements have references.
        }
        continue;
      }
      const role = roleOf(element);
      if (!role || !USABLE.has(role) || isHidden(element)) {
        continue;
      }
      const name = clean(nameOf(element, role)).toLowerCase();
      if (name === text) {
        exact.push(element);
      } else if (name.includes(text)) {
        partial.push(element);
      }
    }
  };
  if (text && document.body) {
    visit(document);
  }
  return { exact, partial };
}

// How many elements of this document, and of the frames of other sites
// below it, are named by the text: exactly, and in part.
async function countText({ text, depth = 0 }) {
  const { exact, partial } = textMatches(text);
  const counts = { exact: exact.length, partial: partial.length };
  if (depth < MAX_FRAME_DEPTH && document.body) {
    const answers = await Promise.all(
      foreignFrames(document).map((frame) =>
        askFrame(frame, "count_text", { text, depth: depth + 1 }).then(
          (answer) => {
            try {
              return JSON.parse(answer).ok;
            } catch {
              return null;
            }
          },
        ),
      ),
    );
    for (const answer of answers) {
      counts.exact += answer?.exact || 0;
      counts.partial += answer?.partial || 0;
    }
  }
  return counts;
}

// The frame of another site that holds the one element named by the text,
// when this document holds none. The frame then resolves the text itself,
// and its own frames in turn. Null when the text is for this document.
async function textFrame(text) {
  const { exact, partial } = textMatches(text);
  if (exact.length || partial.length || !document.body) {
    return null;
  }
  const frames = foreignFrames(document);
  if (!frames.length) {
    return null;
  }
  const counts = await Promise.all(
    frames.map((frame) =>
      askFrame(frame, "count_text", { text, depth: 1 }).then((answer) => {
        try {
          return JSON.parse(answer).ok || { exact: 0, partial: 0 };
        } catch {
          return { exact: 0, partial: 0 };
        }
      }),
    ),
  );
  const exactly = counts.reduce((sum, count) => sum + count.exact, 0);
  const kind = exactly ? "exact" : "partial";
  const holding = frames.filter((_, index) => counts[index][kind] > 0);
  const total = counts.reduce((sum, count) => sum + count[kind], 0);
  if (!holding.length) {
    return null;
  }
  if (total > 1) {
    throw new Failure(
      "no_such_element",
      `${total} elements in frames of other sites are named “${clip(clean(text), 80)}”. ` +
        "Take a snapshot and use a reference.",
    );
  }
  return holding[0];
}

function isVisible(element) {
  if (typeof element.checkVisibility === "function") {
    return element.checkVisibility({ visibilityProperty: true });
  }
  const style = getComputedStyle(element);
  return (
    style.display !== "none" &&
    style.visibility !== "hidden" &&
    element.getClientRects().length > 0
  );
}

function isHidden(element) {
  return (
    element.hidden ||
    element.getAttribute("aria-hidden") === "true" ||
    !isVisible(element)
  );
}

const INPUT_ROLES = {
  button: "button",
  submit: "button",
  reset: "button",
  image: "button",
  checkbox: "checkbox",
  radio: "radio",
  range: "slider",
  search: "searchbox",
  hidden: null,
};

const TAG_ROLES = {
  BUTTON: "button",
  SUMMARY: "button",
  TEXTAREA: "textbox",
  OPTION: "option",
  IMG: "img",
  SVG: "img",
  H1: "heading",
  H2: "heading",
  H3: "heading",
  H4: "heading",
  H5: "heading",
  H6: "heading",
  NAV: "navigation",
  MAIN: "main",
  HEADER: "banner",
  FOOTER: "contentinfo",
  ASIDE: "complementary",
  FORM: "form",
  UL: "list",
  OL: "list",
  LI: "listitem",
  TABLE: "table",
  TR: "row",
  TH: "columnheader",
  TD: "cell",
  P: "paragraph",
  DIALOG: "dialog",
  ARTICLE: "article",
  BLOCKQUOTE: "blockquote",
  PRE: "code",
  FIELDSET: "group",
  DETAILS: "group",
  PROGRESS: "progressbar",
  IFRAME: "iframe",
  HR: "separator",
};

function roleOf(element) {
  const explicit = clean(element.getAttribute("role")).split(" ")[0];
  if (explicit) {
    return explicit === "presentation" || explicit === "none" ? null : explicit;
  }
  const tag = element.tagName.toUpperCase();
  if (tag === "A") {
    return element.hasAttribute("href") ? "link" : null;
  }
  if (tag === "INPUT") {
    const type = (element.getAttribute("type") || "text").toLowerCase();
    return type in INPUT_ROLES ? INPUT_ROLES[type] : "textbox";
  }
  if (tag === "SELECT") {
    return element.multiple ? "listbox" : "combobox";
  }
  if (tag === "SECTION") {
    return element.hasAttribute("aria-label") ? "region" : null;
  }
  if (element.isContentEditable && !element.parentElement?.isContentEditable) {
    return "textbox";
  }
  return TAG_ROLES[tag] || null;
}

// Roles a person operates: these get a reference.
const USABLE = new Set([
  "link",
  "button",
  "textbox",
  "searchbox",
  "checkbox",
  "radio",
  "combobox",
  "listbox",
  "slider",
  "switch",
  "tab",
  "menuitem",
  "option",
]);

// Roles shown on one line with their name; their content is the name.
const NAMED = new Set([
  ...USABLE,
  "heading",
  "img",
  "progressbar",
  "separator",
  "iframe",
]);

function nameOf(element, role) {
  const labelled = element.getAttribute("aria-labelledby");
  if (labelled) {
    const text = labelled
      .split(/\s+/)
      .map((id) => clean(element.ownerDocument.getElementById(id)?.textContent))
      .filter(Boolean)
      .join(" ");
    if (text) {
      return text;
    }
  }
  const label = clean(element.getAttribute("aria-label"));
  if (label) {
    return label;
  }
  const tag = element.tagName.toUpperCase();
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
    const type = (element.getAttribute("type") || "").toLowerCase();
    if (["button", "submit", "reset"].includes(type)) {
      return clean(element.value) || type;
    }
    const labels = [...(element.labels || [])].map((item) => clean(item.textContent));
    return (
      labels.filter(Boolean).join(" ") ||
      clean(element.getAttribute("alt")) ||
      clean(element.getAttribute("placeholder")) ||
      clean(element.getAttribute("title")) ||
      clean(element.getAttribute("name"))
    );
  }
  if (tag === "IMG") {
    return clean(element.getAttribute("alt")) || clean(element.getAttribute("title"));
  }
  if (tag === "SVG") {
    return clean(element.querySelector("title")?.textContent);
  }
  if (tag === "IFRAME") {
    return clean(element.getAttribute("title")) || clean(element.getAttribute("name"));
  }
  if (role === "separator" || role === "progressbar") {
    return "";
  }
  return (
    clean(element.textContent) ||
    clean(element.getAttribute("title")) ||
    clean(element.querySelector("img[alt]")?.getAttribute("alt"))
  );
}

function describe(element) {
  const role = roleOf(element) || element.tagName.toLowerCase();
  const name = clip(nameOf(element, role), 60);
  return name ? `${role} “${name}”` : role;
}

// ---- Snapshot ------------------------------------------------------------

const SKIPPED = new Set([
  "SCRIPT",
  "STYLE",
  "NOSCRIPT",
  "TEMPLATE",
  "HEAD",
  "META",
  "LINK",
  "TITLE",
  "BR",
  "WBR",
]);

function attributes(element, role) {
  const parts = [];
  if (USABLE.has(role) || element.hasAttribute("onclick") || element.tabIndex >= 0) {
    parts.push(`ref=${referenceOf(element)}`);
  }
  if (role === "heading") {
    const level = element.getAttribute("aria-level") || element.tagName.slice(1);
    if (/^[1-6]$/.test(level)) {
      parts.push(`level=${level}`);
    }
  }
  if (role === "link" && element.href) {
    parts.push(`href=${clip(shortAddress(String(element.href)), 300)}`);
  }
  if (role === "iframe" && element.src) {
    parts.push(`src=${clip(String(element.src), 300)}`);
  }
  const checked = element.getAttribute("aria-checked");
  if (element.checked === true || checked === "true") {
    parts.push("checked");
  }
  if (element.selected === true || element.getAttribute("aria-selected") === "true") {
    parts.push("selected");
  }
  if (element.disabled === true || element.getAttribute("aria-disabled") === "true") {
    parts.push("disabled");
  }
  if (element.required === true) {
    parts.push("required");
  }
  if (element.readOnly === true && role === "textbox") {
    parts.push("readonly");
  }
  const expanded = element.getAttribute("aria-expanded");
  if (expanded === "true" || (element.tagName === "SUMMARY" && element.parentElement?.open)) {
    parts.push("expanded");
  }
  if (element.ownerDocument.activeElement === element) {
    parts.push("focused");
  }
  return parts.map((part) => ` [${part}]`).join("");
}

// An address of the page's own site as its path: the snapshot names the
// page's address, and every link to the site needs fewer tokens. In a
// frame of another site the whole address stays, so it is not read as one
// of the page's.
function shortAddress(address) {
  if (window !== window.top) {
    return address;
  }
  try {
    const url = new URL(address);
    if (url.origin === location.origin && (url.protocol === "http:" || url.protocol === "https:")) {
      return url.pathname + url.search + url.hash;
    }
  } catch {
    // Not an address: shown as it is.
  }
  return address;
}

// The value a field shows. A password is never read.
function valueOf(element, role) {
  const tag = element.tagName.toUpperCase();
  if (tag === "INPUT" && (element.getAttribute("type") || "").toLowerCase() === "password") {
    return element.value ? "••••" : "";
  }
  if (role === "combobox" && tag === "SELECT") {
    return clean(element.selectedOptions[0]?.textContent);
  }
  if (role === "textbox" || role === "searchbox" || role === "slider") {
    return tag === "INPUT" || tag === "TEXTAREA"
      ? clean(element.value)
      : clean(element.textContent);
  }
  return "";
}

// Returns the entries of a node: {text} or {line, children}.
function entries(node) {
  if (node.nodeType === Node.TEXT_NODE) {
    const text = clean(node.nodeValue);
    return text ? [{ text }] : [];
  }
  if (node.nodeType !== Node.ELEMENT_NODE) {
    return [];
  }
  const element = node;
  const tag = element.tagName.toUpperCase();
  if (SKIPPED.has(tag) || isHidden(element)) {
    return [];
  }
  if (tag === "SLOT") {
    const assigned = element.assignedNodes({ flatten: true });
    return (assigned.length ? assigned : [...element.childNodes]).flatMap(entries);
  }
  const role = roleOf(element);
  if (role && NAMED.has(role)) {
    const name = nameOf(element, role);
    let line = role;
    if (name && !(role === "textbox" && element.isContentEditable)) {
      line += ` "${clip(name, 200).replaceAll('"', "'")}"`;
    }
    line += attributes(element, role);
    const value = valueOf(element, role);
    if (value) {
      line += `: ${clip(value, 200)}`;
    }
    let children = [];
    if (tag === "SELECT") {
      // The options of a closed list have no box, but they can be chosen.
      children = [...element.options].slice(0, 50).map((option) => ({
        line:
          `option "${clip(clean(option.textContent), 200).replaceAll('"', "'")}"` +
          attributes(option, "option"),
        children: [],
      }));
    } else if (tag === "IFRAME") {
      if (isForeign(element)) {
        // Another site's frame: what it said about itself, if it did.
        const lines = frameLines.get(element);
        if (lines) {
          line += ` [frame=${frameName(element)}]`;
          children = lines.length ? [{ raw: lines }] : [];
        }
      } else {
        const inner = element.contentDocument.body;
        children = inner ? childEntries(inner) : [];
      }
    }
    return [{ line, children }];
  }
  let children = childEntries(element);
  const clickable = element.hasAttribute("onclick") || element.tabIndex >= 0;
  if (tag === "LABEL" && element.control) {
    // The text of a label is the name of its field, which the field's own
    // line already says.
    const control = element.control;
    const controlName = isHidden(control) ? "" : nameOf(control, roleOf(control));
    const named = children.filter((child) => child.line !== undefined);
    const repeated = (child) =>
      child.text !== undefined &&
      (child.text === controlName || named.some((field) => field.line.includes(`"${child.text}"`)));
    children = children.filter((child) => !repeated(child));
  }
  if (!role && !clickable) {
    return children;
  }
  let line = role || "generic";
  const label = clean(element.getAttribute("aria-label"));
  if (label) {
    line += ` "${clip(label, 200).replaceAll('"', "'")}"`;
  }
  line += attributes(element, role);
  // Content that is only text goes on the same line.
  if (children.length === 1 && children[0].text !== undefined) {
    return [{ line: `${line}: ${clip(children[0].text, 2000)}`, children: [] }];
  }
  if (children.length === 0 && !clickable && !label) {
    return [];
  }
  // A table cell that holds one element is that element: the row keeps
  // the order of the cells, and a table needs far fewer lines.
  if (
    (role === "cell" || role === "gridcell") &&
    !clickable &&
    !label &&
    children.length === 1 &&
    children[0].line !== undefined
  ) {
    return children;
  }
  return [{ line, children }];
}

function childEntries(element) {
  const source = element.shadowRoot ? element.shadowRoot.childNodes : element.childNodes;
  const merged = [];
  for (const entry of [...source].flatMap(entries)) {
    const last = merged[merged.length - 1];
    if (entry.text !== undefined && last && last.text !== undefined) {
      last.text += " " + entry.text;
    } else {
      merged.push(entry);
    }
  }
  return merged;
}

function renderEntries(list, depth, lines) {
  const indent = "  ".repeat(depth);
  for (const entry of list) {
    if (entry.raw) {
      for (const line of entry.raw) {
        lines.push(indent + line);
      }
    } else if (entry.text !== undefined) {
      lines.push(`${indent}- text: ${clip(entry.text, 2000)}`);
    } else {
      lines.push(`${indent}- ${entry.line}`);
      renderEntries(entry.children, depth + 1, lines);
    }
  }
}

// Cuts text at a line end, so no line is shown in half. A cut answer says
// where the next part starts, for a call with that `offset`.
function limit(whole, maxChars, offset = 0) {
  const text = whole.slice(offset);
  if (text.length <= maxChars) {
    return { text, truncated: false };
  }
  const cut = text.lastIndexOf("\n", maxChars);
  const end = cut > 0 ? cut : maxChars;
  return {
    text: text.slice(0, end).trimEnd(),
    truncated: true,
    next_offset: offset + end + (cut > 0 ? 1 : 0),
    total_chars: whole.length,
  };
}

async function snapshot({ max_chars, offset, depth }) {
  for (const [reference, element] of state.references) {
    if (!element.isConnected) {
      state.references.delete(reference);
    }
  }
  await readFrames(depth || 0);
  const lines = [];
  if (document.body) {
    renderEntries(childEntries(document.body), 0, lines);
  }
  const { text, ...rest } = limit(lines.join("\n"), max_chars, offset);
  return { snapshot: text || (offset ? "" : "- text: (the page is empty)"), ...rest };
}

// ---- Reading -------------------------------------------------------------

const BLOCKS = new Set([
  "ADDRESS",
  "ARTICLE",
  "ASIDE",
  "DETAILS",
  "DIALOG",
  "DIV",
  "DL",
  "DD",
  "DT",
  "FIELDSET",
  "FIGCAPTION",
  "FIGURE",
  "FOOTER",
  "FORM",
  "HEADER",
  "MAIN",
  "NAV",
  "P",
  "SECTION",
  "SUMMARY",
]);

const UNREAD = new Set([...SKIPPED, "SVG", "BUTTON", "INPUT", "SELECT", "TEXTAREA", "IFRAME"]);

function inline(node) {
  if (node.nodeType === Node.TEXT_NODE) {
    return node.nodeValue.replace(/\s+/g, " ");
  }
  if (node.nodeType !== Node.ELEMENT_NODE) {
    return "";
  }
  const tag = node.tagName.toUpperCase();
  if (UNREAD.has(tag) || isHidden(node)) {
    return tag === "BR" ? "\n" : "";
  }
  if (tag === "IMG") {
    const alt = clean(node.getAttribute("alt"));
    const source = node.currentSrc || node.src || "";
    return alt && source && !source.startsWith("data:") ? `![${alt}](${source})` : alt;
  }
  if (tag === "CODE" || tag === "KBD" || tag === "SAMP") {
    const code = node.textContent;
    return code.trim() ? "`" + code.replaceAll("`", "'") + "`" : "";
  }
  const text = [...node.childNodes].map(inline).join("");
  if (!text.trim()) {
    return text;
  }
  if (tag === "A" && node.href && !node.href.startsWith("javascript:")) {
    return `[${clean(text)}](${node.href})`;
  }
  if (tag === "STRONG" || tag === "B") {
    return `**${text.trim()}**`;
  }
  if (tag === "EM" || tag === "I") {
    return `*${text.trim()}*`;
  }
  return text;
}

function hasBlockChild(element) {
  return [...element.children].some((child) => {
    const tag = child.tagName.toUpperCase();
    return (
      BLOCKS.has(tag) ||
      /^H[1-6]$/.test(tag) ||
      ["UL", "OL", "PRE", "BLOCKQUOTE", "TABLE", "HR", "LI", "IFRAME"].includes(tag)
    );
  });
}

function list(element, depth) {
  const ordered = element.tagName.toUpperCase() === "OL";
  const lines = [];
  let number = element.start > 0 ? element.start : 1;
  for (const item of element.children) {
    if (item.tagName.toUpperCase() !== "LI" || isHidden(item)) {
      continue;
    }
    const nested = [];
    let text = "";
    for (const child of item.childNodes) {
      const tag = child.nodeType === Node.ELEMENT_NODE ? child.tagName.toUpperCase() : "";
      if (tag === "UL" || tag === "OL") {
        nested.push(list(child, depth + 1));
      } else if (tag && (BLOCKS.has(tag) || /^H[1-6]$/.test(tag))) {
        text += " " + clean(blocks(child).join(" "));
      } else {
        text += inline(child);
      }
    }
    const marker = ordered ? `${number++}. ` : "- ";
    lines.push("  ".repeat(depth) + marker + clean(text));
    lines.push(...nested.filter(Boolean));
  }
  return lines.join("\n");
}

function table(element) {
  const rows = [...element.querySelectorAll("tr")]
    .filter((row) => row.closest("table") === element && !isHidden(row))
    .map((row) =>
      [...row.children].map((cell) => clean(inline(cell)).replaceAll("|", "\\|")),
    )
    .filter((cells) => cells.length);
  if (!rows.length) {
    return "";
  }
  const width = Math.max(...rows.map((cells) => cells.length));
  const line = (cells) =>
    "| " + Array.from({ length: width }, (_, index) => cells[index] || "").join(" | ") + " |";
  const out = [line(rows[0]), line(Array(width).fill("---"))];
  out.push(...rows.slice(1).map(line));
  return out.join("\n");
}

// Returns the Markdown blocks of an element.
function blocks(element) {
  const tag = element.tagName.toUpperCase();
  if (tag === "IFRAME" && !isHidden(element)) {
    // A frame's content is part of what the page says.
    if (isForeign(element)) {
      const said = frameContent.get(element);
      return said ? [said] : [];
    }
    const inner = element.contentDocument.body;
    return inner ? blocks(inner) : [];
  }
  if (UNREAD.has(tag) || isHidden(element) || (mainOnly && isAround(element))) {
    return [];
  }
  const heading = /^H([1-6])$/.exec(tag);
  if (heading) {
    const text = clean(inline(element));
    return text ? ["#".repeat(Number(heading[1])) + " " + text] : [];
  }
  if (tag === "UL" || tag === "OL") {
    const text = list(element, 0);
    return text ? [text] : [];
  }
  if (tag === "PRE") {
    const code = element.textContent.replace(/\n+$/, "");
    return code.trim() ? ["```\n" + code + "\n```"] : [];
  }
  if (tag === "BLOCKQUOTE") {
    const inner = blocksOfChildren(element).join("\n\n");
    return inner
      ? [
          inner
            .split("\n")
            .map((line) => (line ? "> " + line : ">"))
            .join("\n"),
        ]
      : [];
  }
  if (tag === "TABLE") {
    const text = table(element);
    return text ? [text] : [];
  }
  if (tag === "HR") {
    return ["---"];
  }
  if (tag === "SLOT") {
    const assigned = element.assignedNodes({ flatten: true });
    if (assigned.length) {
      return blocksOfNodes(assigned);
    }
  }
  return blocksOfChildren(element);
}

function blocksOfChildren(element) {
  if (!element.shadowRoot && !hasBlockChild(element)) {
    const text = [...element.childNodes]
      .map(inline)
      .join("")
      .split("\n")
      .map(clean)
      .filter(Boolean)
      .join("\n");
    return text ? [text] : [];
  }
  return blocksOfNodes(element.shadowRoot ? element.shadowRoot.childNodes : element.childNodes);
}

function blocksOfNodes(nodes) {
  const out = [];
  let run = "";
  const flush = () => {
    const text = clean(run);
    if (text) {
      out.push(text);
    }
    run = "";
  };
  for (const child of nodes) {
    if (child.nodeType === Node.ELEMENT_NODE) {
      const tag = child.tagName.toUpperCase();
      const isBlock =
        BLOCKS.has(tag) ||
        /^H[1-6]$/.test(tag) ||
        ["UL", "OL", "PRE", "BLOCKQUOTE", "TABLE", "HR", "SLOT", "IFRAME"].includes(tag) ||
        child.shadowRoot ||
        hasBlockChild(child);
      if (isBlock) {
        flush();
        out.push(...blocks(child));
        continue;
      }
    }
    run += inline(child);
  }
  flush();
  return out;
}

// ---- Main content --------------------------------------------------------

// Set while a page is read without what surrounds its content.
let mainOnly = false;

const AROUND_TAGS = new Set(["NAV", "ASIDE", "FOOTER", "HEADER"]);
const AROUND_ROLES = new Set([
  "navigation",
  "banner",
  "contentinfo",
  "complementary",
  "search",
  "dialog",
  "alertdialog",
]);

// Whether an element is navigation, a sidebar, a banner or a footer. A
// header or footer inside an article belongs to the article.
function isAround(element) {
  const role = element.getAttribute("role");
  if (role && AROUND_ROLES.has(role)) {
    return true;
  }
  const tag = element.tagName.toUpperCase();
  if (tag === "NAV" || tag === "ASIDE") {
    return true;
  }
  return AROUND_TAGS.has(tag) && !element.closest("article, main, [role=main]");
}

// The length of an element's text outside links and surroundings.
function contentLength(element) {
  let length = 0;
  for (const paragraph of element.querySelectorAll("p, pre, li, blockquote, td")) {
    if (paragraph.closest("nav, aside, footer, [role=navigation], [role=complementary]")) {
      continue;
    }
    let text = clean(paragraph.textContent).length;
    for (const link of paragraph.querySelectorAll("a")) {
      text -= clean(link.textContent).length;
    }
    length += Math.max(text, 0);
  }
  return length;
}

// The element that holds the page's main content: the one the page names,
// else the smallest element that still has most of the page's text.
function mainContent() {
  const body = document.body;
  if (!body) {
    return null;
  }
  const named = [...document.querySelectorAll("main, [role=main]")].filter(
    (element) => !isHidden(element),
  );
  if (named.length === 1) {
    return named[0];
  }
  const articles = [...document.querySelectorAll("article")].filter(
    (element) => !isHidden(element) && !element.parentElement?.closest("article"),
  );
  if (articles.length === 1) {
    return articles[0];
  }
  const whole = contentLength(body);
  let best = body;
  for (;;) {
    let next = null;
    for (const child of best.children) {
      if (!isHidden(child) && !isAround(child) && contentLength(child) >= whole * 0.7) {
        next = child;
        break;
      }
    }
    if (!next) {
      return best;
    }
    best = next;
  }
}

// What the frames of other sites said when asked to read themselves.
let frameContent = new Map();

// The HTML of an element with the documents of its frames in it: each
// `<iframe>` of the copy carries its document as `srcdoc`, so the HTML
// shows the frames without loading them. Frames of other sites are asked
// for their own HTML.
async function htmlWithFrames(node, depth) {
  const copy = node.cloneNode(true);
  const frames = [...node.querySelectorAll("iframe")];
  const copies = [...copy.querySelectorAll("iframe")];
  await Promise.all(
    frames.map(async (frame, index) => {
      const target = copies[index];
      if (!target || depth >= MAX_FRAME_DEPTH || isHidden(frame)) {
        return;
      }
      let inner = null;
      if (isForeign(frame)) {
        try {
          inner = (
            await callFrame(frame, "read", {
              format: "html",
              max_chars: 2000000,
              offset: 0,
              main: false,
              depth: depth + 1,
            })
          ).content;
        } catch {
          // A frame that does not answer keeps its address only.
        }
      } else if (frame.contentDocument?.documentElement) {
        inner = await htmlWithFrames(frame.contentDocument.documentElement, depth + 1);
      }
      if (inner) {
        target.setAttribute("srcdoc", inner);
      }
    }),
  );
  return copy.outerHTML;
}

async function read({ format, max_chars, offset, main, depth }) {
  const root = main ? mainContent() : document.body;
  frameContent = new Map();
  // The HTML of a frame is another document: it goes into its `<iframe>`
  // below, not into the page's text.
  if (format !== "html" && root && (depth || 0) < MAX_FRAME_DEPTH) {
    await Promise.all(
      foreignFrames(root).map(async (frame) => {
        try {
          const said = await callFrame(frame, "read", {
            format,
            max_chars: 2000000,
            offset: 0,
            main: false,
            depth: (depth || 0) + 1,
          });
          if (said.content) {
            frameContent.set(frame, said.content);
          }
        } catch {
          // A frame that does not answer has nothing to add.
        }
      }),
    );
  }
  let content = "";
  if (format === "html") {
    const top = main ? root : document.documentElement;
    content = top ? await htmlWithFrames(top, depth || 0) : "";
  } else if (format === "text") {
    // The page's own text, then what its frames say: the engine's text
    // of a page leaves its frames out.
    const parts = [(root?.innerText || "").replace(/\n{3,}/g, "\n\n").trim()];
    const inner = (scope) => {
      for (const frame of scope.querySelectorAll("iframe")) {
        if (isHidden(frame)) {
          continue;
        }
        if (isForeign(frame)) {
          parts.push(frameContent.get(frame) || "");
        } else if (frame.contentDocument.body) {
          parts.push(frame.contentDocument.body.innerText.replace(/\n{3,}/g, "\n\n").trim());
          inner(frame.contentDocument);
        }
      }
    };
    if (root) {
      inner(root);
    }
    content = parts.filter(Boolean).join("\n\n");
  } else {
    mainOnly = Boolean(main);
    try {
      content = root ? blocks(root).join("\n\n") : "";
    } finally {
      mainOnly = false;
    }
  }
  const { text, ...rest } = limit(content, max_chars, offset);
  return { format, content: text, ...rest };
}

// ---- Extract -------------------------------------------------------------

const MAX_EXTRACT_ITEMS = 500;

function typesOf(schema) {
  const type = schema?.type;
  if (Array.isArray(type)) {
    return type;
  }
  if (type) {
    return [type];
  }
  return schema?.properties ? ["object"] : schema?.items ? ["array"] : ["string"];
}

// The page's structured data: every JSON-LD object, flattened.
function structuredData() {
  const found = [];
  const add = (value) => {
    if (Array.isArray(value)) {
      value.forEach(add);
    } else if (value && typeof value === "object") {
      found.push(value);
      add(value["@graph"]);
    }
  };
  for (const script of document.querySelectorAll('script[type="application/ld+json"]')) {
    try {
      add(JSON.parse(script.textContent));
    } catch {
      // A page with broken structured data has none.
    }
  }
  return found;
}

function rawOf(element, schema) {
  const attribute = schema.attribute;
  if (attribute) {
    const raw = element.getAttribute(attribute);
    if (raw !== null && ["href", "src", "action", "poster"].includes(attribute)) {
      try {
        return new URL(raw, document.baseURI).href;
      } catch {
        return raw;
      }
    }
    return raw;
  }
  const tag = element.tagName.toUpperCase();
  if (tag === "INPUT" && element.type === "password") {
    return null;
  }
  if (tag === "META") {
    return element.getAttribute("content");
  }
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
    return element.type === "checkbox" || element.type === "radio"
      ? String(element.checked)
      : element.value;
  }
  if (tag === "IMG") {
    return element.currentSrc || element.src || element.alt;
  }
  if (tag === "TIME" && element.dateTime) {
    return element.dateTime;
  }
  return clean(element.textContent);
}

// A value the page names without a selector: structured data, an
// `itemprop`, then a meta tag.
function named(scope, name) {
  if (scope === document) {
    for (const data of structuredData()) {
      const value = data[name];
      if (value !== undefined && value !== null && typeof value !== "object") {
        return String(value);
      }
    }
  }
  const escaped = CSS.escape(name);
  const marked = scope.querySelector(`[itemprop="${escaped}"]`);
  if (marked) {
    return (
      marked.getAttribute("content") ||
      marked.getAttribute("datetime") ||
      marked.getAttribute("href") ||
      clean(marked.textContent)
    );
  }
  if (scope !== document) {
    return null;
  }
  if (name === "title") {
    return document.title || null;
  }
  if (name === "url") {
    return location.href;
  }
  const meta = document.querySelector(
    `meta[name="${escaped}"], meta[property="og:${escaped}"], meta[property="${escaped}"]`,
  );
  return meta ? meta.getAttribute("content") : null;
}

function convert(raw, schema, path, problems) {
  if (raw === null || raw === undefined) {
    return null;
  }
  const types = typesOf(schema);
  const text = String(raw).trim();
  let value = text;
  if (types.includes("number") || types.includes("integer")) {
    // The first number in the text, with either decimal mark.
    const match = /-?\d[\d.,\u00a0 ]*/.exec(text);
    let digits = match ? match[0].replace(/[\u00a0 ]/g, "").replace(/[.,]+$/, "") : "";
    const comma = digits.lastIndexOf(",");
    const dot = digits.lastIndexOf(".");
    if (comma > dot) {
      // A comma followed by three digits and no dot groups thousands.
      digits =
        dot < 0 && /,\d{3}$/.test(digits) && !/^-?0,/.test(digits)
          ? digits.replace(/,/g, "")
          : digits.replace(/\./g, "").replace(",", ".");
    } else {
      digits = digits.replace(/,/g, "");
    }
    const number = Number(digits);
    if (!digits || !Number.isFinite(number)) {
      problems.push(`${path}: “${clip(text, 40)}” is not a number`);
      return null;
    }
    value = types.includes("integer") ? Math.trunc(number) : number;
  } else if (types.includes("boolean")) {
    if (/^(true|yes|on|1|checked)$/i.test(text)) {
      value = true;
    } else if (/^(false|no|off|0|)$/i.test(text)) {
      value = false;
    } else {
      value = true;
    }
  }
  if (Array.isArray(schema.enum) && !schema.enum.includes(value)) {
    const same = schema.enum.find(
      (choice) => String(choice).toLowerCase() === String(value).toLowerCase(),
    );
    if (same === undefined) {
      problems.push(`${path}: “${clip(text, 40)}” is not one of the allowed values`);
      return null;
    }
    value = same;
  }
  return value;
}

function extractValue(schema, scope, name, path, problems) {
  const types = typesOf(schema);
  const within = scope === document ? document : scope;
  if (types.includes("array")) {
    const items = schema.items || {};
    if (!schema.selector) {
      problems.push(`${path}: an array needs a selector`);
      return [];
    }
    const matched = [...within.querySelectorAll(schema.selector)].slice(0, MAX_EXTRACT_ITEMS);
    return matched.map((element, index) => {
      const at = `${path}[${index}]`;
      if (typesOf(items).includes("object")) {
        return extractValue(items, element, null, at, problems);
      }
      const inner = items.selector ? element.querySelector(items.selector) : element;
      return inner ? convert(rawOf(inner, items), items, at, problems) : null;
    });
  }
  if (types.includes("object")) {
    const inner = schema.selector ? within.querySelector(schema.selector) : scope;
    const result = {};
    for (const [key, property] of Object.entries(schema.properties || {})) {
      result[key] = inner
        ? extractValue(property || {}, inner, key, path ? `${path}.${key}` : key, problems)
        : null;
    }
    return result;
  }
  let raw = null;
  if (schema.selector) {
    const element = within.querySelector(schema.selector);
    raw = element ? rawOf(element, schema) : null;
  } else if (schema.attribute && scope !== document) {
    raw = rawOf(scope, schema);
  } else if (name) {
    raw = named(scope, name);
  }
  return convert(raw, schema, path, problems);
}

function missingOf(schema, value, path, out) {
  if (value === null || value === undefined) {
    out.push(path || "(the whole value)");
    return;
  }
  if (Array.isArray(value)) {
    value.forEach((item, index) => missingOf(schema.items || {}, item, `${path}[${index}]`, out));
    return;
  }
  if (typeof value === "object") {
    for (const [key, property] of Object.entries(schema.properties || {})) {
      missingOf(property || {}, value[key], path ? `${path}.${key}` : key, out);
    }
  }
}

// The value of a property that names a frame: read inside that frame.
async function extractInFrame(property, name, problems) {
  const { frame: selector, ...inside } = property;
  let frame;
  try {
    frame = document.querySelector(selector);
  } catch {
    throw new Failure("invalid_params", `“${selector}” is not a CSS selector.`);
  }
  if (!frame || frame.tagName.toUpperCase() !== "IFRAME") {
    problems.push(`${name}: no frame matches “${clip(String(selector), 80)}”`);
    return null;
  }
  // Inside the frame the value is the one property of an object.
  const wrapped = { type: "object", properties: { [name]: inside } };
  if (!isForeign(frame)) {
    const found = [];
    const value = extractValue(wrapped, frame.contentDocument, null, "", found);
    problems.push(...found);
    return value[name];
  }
  let result;
  try {
    result = await callFrame(frame, "extract", { schema: wrapped });
  } catch (problem) {
    problems.push(`${name}: ${problem.message}`);
    return null;
  }
  problems.push(...(result.problems || []));
  return result.value?.[name] ?? null;
}

async function extract({ schema }) {
  if (!typesOf(schema).includes("object") && !typesOf(schema).includes("array")) {
    throw new Error("The schema must describe an object or an array.");
  }
  const problems = [];
  let value;
  try {
    // Properties that name a frame are read there; the rest here.
    const here = { ...schema, properties: {} };
    const framed = [];
    for (const [name, property] of Object.entries(schema.properties || {})) {
      if (property && typeof property.frame === "string") {
        framed.push([name, property]);
      } else {
        here.properties[name] = property;
      }
    }
    value = extractValue(here, document, null, "", problems);
    for (const [name, property] of framed) {
      value[name] = await extractInFrame(property, name, problems);
    }
  } catch (error) {
    if (error instanceof Failure) {
      throw error;
    }
    if (error instanceof DOMException && error.name === "SyntaxError") {
      throw new Error(`A selector in the schema is not valid CSS: ${error.message}`);
    }
    throw error;
  }
  const missing = [];
  missingOf(schema, value, "", missing);
  return { value, missing: missing.slice(0, 100), problems: problems.slice(0, 100) };
}

// This document and the documents of its frames of the same site,
// through open shadow roots.
function sameSiteDocuments(root, found = [root]) {
  for (const element of root.querySelectorAll("*")) {
    if (element.shadowRoot) {
      sameSiteDocuments(element.shadowRoot, found);
    }
    if (element.tagName.toUpperCase() === "IFRAME" && !isForeign(element) && !isHidden(element)) {
      const inner = element.contentDocument;
      if (inner?.body) {
        found.push(inner);
        sameSiteDocuments(inner, found);
      }
    }
  }
  return found;
}

// Whether an element matches the selector, or the text shows, in this
// document or in a frame. Frames of other sites are asked as `snapshot`
// asks them. The answer names the frame that matched, as references name
// it ("f1", "f1.f2"), or is null for this document; false when nothing
// matched.
async function check({ selector, text, depth = 0 }) {
  const matches = (root) => {
    if (selector !== undefined) {
      try {
        return root.querySelector(selector) !== null;
      } catch {
        throw new Failure("invalid_params", `“${selector}” is not a CSS selector.`);
      }
    }
    const shown = root.body ? root.body.innerText : root.host?.innerText;
    return (shown || "").includes(text);
  };
  if (sameSiteDocuments(document).some(matches)) {
    return { frame: null };
  }
  if (depth >= MAX_FRAME_DEPTH || !document.body) {
    return false;
  }
  const frames = foreignFrames(document);
  const answers = await Promise.all(
    frames.map(async (frame) => {
      try {
        return JSON.parse(
          await askFrame(frame, "check", { selector, text, depth: depth + 1 }),
        ).ok;
      } catch {
        return false;
      }
    }),
  );
  const index = answers.findIndex((answer) => answer && typeof answer === "object");
  if (index < 0) {
    return false;
  }
  const inner = answers[index].frame;
  const name = frameName(frames[index]);
  return { frame: inner ? `${name}.${inner}` : name };
}

// ---- Input ---------------------------------------------------------------

// Scrolls the element into view and checks that a person could use it.
function prepare(element) {
  element.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
  if (!isVisible(element)) {
    throw new Failure("not_actionable", `The ${describe(element)} is not visible.`);
  }
  if (element.disabled === true || element.getAttribute("aria-disabled") === "true") {
    throw new Failure("not_actionable", `The ${describe(element)} is disabled.`);
  }
  const box = element.getBoundingClientRect();
  const view = element.ownerDocument.defaultView;
  const x = Math.min(Math.max(box.left + box.width / 2, 0), view.innerWidth - 1);
  const y = Math.min(Math.max(box.top + box.height / 2, 0), view.innerHeight - 1);
  return { x, y, view };
}

// Whether the client emulates a touch screen: set for each input call.
let touching = false;

function pointer(element, type, at) {
  const Kind = type.startsWith("pointer") ? at.view.PointerEvent : at.view.MouseEvent;
  element.dispatchEvent(
    new Kind(type, {
      bubbles: true,
      cancelable: true,
      composed: true,
      view: at.view,
      clientX: at.x,
      clientY: at.y,
      button: 0,
      buttons: type.endsWith("down") ? 1 : 0,
      pointerType: touching ? "touch" : "mouse",
      isPrimary: true,
    }),
  );
}

// A finger on the element and off it again, as a touch screen reports a
// tap before the mouse events it also sends.
function tap(element, at) {
  const view = at.view;
  let touch;
  try {
    touch = new view.Touch({
      identifier: 1,
      target: element,
      clientX: at.x,
      clientY: at.y,
      pageX: at.x + view.scrollX,
      pageY: at.y + view.scrollY,
      radiusX: 10,
      radiusY: 10,
      force: 1,
    });
  } catch {
    // WebKitGTK has no Touch constructor, only the older factory.
    try {
      const doc = element.ownerDocument;
      touch = doc.createTouch(
        view,
        element,
        1,
        at.x + view.scrollX,
        at.y + view.scrollY,
        at.x + view.screenX,
        at.y + view.screenY,
      );
    } catch {
      touch = null;
    }
  }
  for (const [type, touches] of [
    ["touchstart", [touch]],
    ["touchend", []],
  ]) {
    // WebKitGTK takes touch lists, not arrays.
    const list = (items) => {
      const doc = element.ownerDocument;
      try {
        return doc.createTouchList ? doc.createTouchList(...items) : items;
      } catch {
        return items;
      }
    };
    const present = touch ? touches.filter(Boolean) : [];
    const init = {
      bubbles: true,
      cancelable: true,
      composed: true,
      view,
      touches: list(present),
      targetTouches: list(present),
      changedTouches: list(touch ? [touch] : []),
    };
    let event;
    try {
      event = new view.TouchEvent(type, init);
    } catch {
      event = new view.UIEvent(type, init);
    }
    element.dispatchEvent(event);
  }
}

// ---- :hover for script input ---------------------------------------------
//
// Events from a script do not move the engine's pointer, so `:hover` does
// not apply. Each style sheet the page may read gets, after every rule
// with `:hover`, a copy for the attribute below, which the hovered
// element and its ancestors carry.
const HOVER = "data-bitter-hover";
const hoverDone = (state.hoverDone ||= new WeakSet());

function hoverRules(rules, owner) {
  for (let index = 0; index < rules.length; index += 1) {
    const rule = rules[index];
    if (hoverDone.has(rule)) {
      continue;
    }
    hoverDone.add(rule);
    if (rule.cssRules && typeof rule.insertRule === "function" && !rule.selectorText) {
      hoverRules(rule.cssRules, rule);
      continue;
    }
    const selector = rule.selectorText;
    if (!selector || !selector.includes(":hover")) {
      continue;
    }
    const copy = `${selector.replaceAll(":hover", `[${HOVER}]`)} { ${rule.style.cssText} }`;
    try {
      owner.insertRule(copy, index + 1);
      hoverDone.add(rules[index + 1]);
      index += 1;
    } catch {
      // A selector the engine does not take back.
    }
  }
}

function hoverSheets(root) {
  const sheets = [...root.styleSheets, ...(root.adoptedStyleSheets || [])];
  for (const sheet of sheets) {
    let rules;
    try {
      rules = sheet.cssRules;
    } catch {
      continue; // Another site's sheet: not readable.
    }
    hoverRules(rules, sheet);
  }
}

function showHover(element) {
  for (const old of document.querySelectorAll(`[${HOVER}]`)) {
    old.removeAttribute(HOVER);
  }
  for (const frameDocument of sameSiteDocuments(document).slice(1)) {
    for (const old of frameDocument.querySelectorAll?.(`[${HOVER}]`) || []) {
      old.removeAttribute(HOVER);
    }
  }
  if (!element) {
    return;
  }
  hoverSheets(element.ownerDocument);
  let node = element;
  while (node) {
    if (node.nodeType === Node.ELEMENT_NODE) {
      node.setAttribute(HOVER, "");
    }
    if (node.getRootNode?.() instanceof ShadowRoot && !node.parentNode?.host) {
      hoverSheets(node.getRootNode());
    }
    node = node.parentNode instanceof ShadowRoot ? node.parentNode.host : node.parentNode;
  }
}

// The element a target names and the place in it to act on. A target can
// also be a place in the page area: the element is then the one there.
function aim(target) {
  if (target.x !== undefined) {
    const element = document.elementFromPoint(target.x, target.y);
    if (!element) {
      throw new Failure(
        "no_such_element",
        `The place ${target.x},${target.y} is outside the page area.`,
      );
    }
    return { element, at: { x: target.x, y: target.y, view: window } };
  }
  const element = resolve(target);
  return { element, at: prepare(element) };
}

// Refuses an element that another one covers at the place to act on.
function uncovered(element, at) {
  const top = element.ownerDocument.elementFromPoint(at.x, at.y);
  const related = (other) =>
    other === element || element.contains(other) || other.contains(element);
  if (top && !related(top) && !(top.closest("label")?.control === element)) {
    throw new Failure(
      "not_actionable",
      `The ${describe(element)} is covered by ${describe(top)}.`,
    );
  }
}

// For input the browser sends itself: where the target is in the page
// area, after the same checks.
function locate({ target, covered }) {
  const { element, at } = aim(target);
  if (covered) {
    uncovered(element, at);
  }
  let { x, y, view } = at;
  // A place inside a frame, as the top document sees it.
  while (view !== window && view.frameElement) {
    const box = view.frameElement.getBoundingClientRect();
    x += box.left;
    y += box.top;
    view = view.parent;
  }
  state.seen = [];
  state.handled = {};
  state.navigations = [];
  return { x, y, what: describe(element) };
}

// Where an element is in the page area, for a picture of it. A frame
// around the page area's width tells the browser the picture's scale.
function rect({ target }) {
  const { element } = aim(target);
  let box = element.getBoundingClientRect();
  let { left, top } = box;
  let view = element.ownerDocument.defaultView;
  while (view !== window && view.frameElement) {
    const frame = view.frameElement.getBoundingClientRect();
    left += frame.left;
    top += frame.top;
    view = view.parent;
  }
  const x = Math.max(left, 0);
  const y = Math.max(top, 0);
  const width = Math.min(left + box.width, innerWidth) - x;
  const height = Math.min(top + box.height, innerHeight) - y;
  if (width <= 0 || height <= 0) {
    throw new Failure("not_actionable", `The ${describe(element)} has no visible area.`);
  }
  return { x, y, width, height, viewport: innerWidth };
}

// Whether a click or a form submission since the last `locate` loads
// another page.
function outcome() {
  const navigates =
    (state.seen || []).some(leaves) || (state.navigations || []).some(leavesByScript);
  state.seen = [];
  state.navigations = [];
  return { navigates };
}

// How many input events of a type this document has handled since the
// last `locate` or `focus`: the browser waits for these instead of a
// fixed time.
function handled({ type }) {
  return { count: state.handled?.[type] || 0 };
}

// Puts the keyboard focus on an element, or says where it is.
function focus({ target }) {
  let element = document.activeElement || document.body;
  if (target) {
    ({ element } = aim(target));
    if (typeof element.focus === "function") {
      element.focus({ preventScroll: true });
    }
  }
  state.seen = [];
  state.handled = {};
  state.navigations = [];
  return { what: describe(element) };
}

function click({ target, double }) {
  const { element, at } = aim(target);
  // Named before the click: the page may change it.
  const what = describe(element);
  uncovered(element, at);
  if (touching) {
    tap(element, at);
  }
  for (const type of ["pointerover", "mouseover", "pointerdown", "mousedown"]) {
    pointer(element, type, at);
  }
  // The pointer is over the element now, as after a person's click; a
  // tap leaves nothing hovered.
  showHover(touching ? null : element);
  if (typeof element.focus === "function") {
    element.focus({ preventScroll: true });
  }
  pointer(element, "pointerup", at);
  pointer(element, "mouseup", at);
  // click() also runs what a click does: following a link, sending a
  // form, changing a check box.
  element.click();
  if (double) {
    for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup"]) {
      pointer(element, type, at);
    }
    element.click();
    pointer(element, "dblclick", at);
    return { message: `Double-clicked the ${what}.`, pointer: [at.x, at.y] };
  }
  return { message: `Clicked the ${what}.`, pointer: [at.x, at.y] };
}

// The element the pointer was last moved over, to tell it when it leaves.
let hovered = state.hovered || null;

function hover({ target }) {
  const { element, at } = aim(target);
  if (hovered && hovered !== element && hovered.isConnected) {
    const from = { ...at, view: hovered.ownerDocument.defaultView };
    pointer(hovered, "pointerout", from);
    pointer(hovered, "mouseout", from);
    hovered.dispatchEvent(new from.view.MouseEvent("mouseleave", { view: from.view }));
  }
  const what = describe(element);
  state.hovered = hovered = element;
  for (const type of ["pointerover", "mouseover", "pointermove", "mousemove"]) {
    pointer(element, type, at);
  }
  showHover(element);
  element.dispatchEvent(
    new at.view.MouseEvent("mouseenter", { view: at.view, clientX: at.x, clientY: at.y }),
  );
  return { message: `Moved the pointer over the ${what}.`, pointer: [at.x, at.y] };
}

function scroll({ target, dx, dy }) {
  const element = target ? resolve(target) : null;
  if (element && dx === 0 && dy === 0) {
    element.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    return { message: `Brought the ${describe(element)} into view.` };
  }
  const box = element || document.scrollingElement || document.documentElement;
  const before = [box.scrollLeft, box.scrollTop];
  box.scrollBy({ left: dx, top: dy, behavior: "instant" });
  const moved = [box.scrollLeft - before[0], box.scrollTop - before[1]];
  const what = element ? `the ${describe(element)}` : "the page";
  return {
    message:
      moved[0] === 0 && moved[1] === 0
        ? `Could not scroll ${what} further that way.`
        : `Scrolled ${what} by ${moved[0]} and ${moved[1]} pixels, to ${box.scrollLeft}, ${box.scrollTop}.`,
    x: box.scrollLeft,
    y: box.scrollTop,
  };
}

function setValue(element, value) {
  const view = element.ownerDocument.defaultView;
  const prototype =
    element.tagName === "TEXTAREA"
      ? view.HTMLTextAreaElement.prototype
      : view.HTMLInputElement.prototype;
  // The prototype's setter: a page framework may have replaced the
  // element's own, to notice only what a person types.
  Object.getOwnPropertyDescriptor(prototype, "value").set.call(element, value);
}

function notify(element, inputType, data) {
  const view = element.ownerDocument.defaultView;
  element.dispatchEvent(
    new view.InputEvent("input", { bubbles: true, composed: true, inputType, data }),
  );
}

function fill({ target, value }) {
  const element = resolve(target);
  prepare(element);
  const tag = element.tagName.toUpperCase();
  const type = (element.getAttribute("type") || "text").toLowerCase();
  const view = element.ownerDocument.defaultView;
  if (tag === "SELECT") {
    throw new Failure("invalid_params", "This is a list: use select-option.");
  }
  if (tag === "INPUT" && ["checkbox", "radio", "button", "submit", "reset", "file", "image"].includes(type)) {
    throw new Failure("invalid_params", `A ${type} field takes no text: use click.`);
  }
  if (tag === "INPUT" || tag === "TEXTAREA") {
    if (element.readOnly) {
      throw new Failure("not_actionable", `The ${describe(element)} is read-only.`);
    }
    element.focus({ preventScroll: true });
    setValue(element, value);
    notify(element, "insertReplacementText", value);
    element.dispatchEvent(new view.Event("change", { bubbles: true }));
  } else if (element.isContentEditable) {
    element.focus({ preventScroll: true });
    element.textContent = value;
    notify(element, "insertReplacementText", value);
  } else {
    throw new Failure("not_actionable", `The ${describe(element)} takes no text.`);
  }
  return { message: `Filled the ${describe(element)}.` };
}

function selectOption({ target, value }) {
  const element = resolve(target);
  prepare(element);
  if (element.tagName.toUpperCase() !== "SELECT") {
    throw new Failure("invalid_params", `The ${describe(element)} is not a list of options.`);
  }
  const options = [...element.options];
  const option =
    options.find((item) => item.value === value) ||
    options.find((item) => clean(item.textContent) === clean(value));
  if (!option) {
    const known = options
      .slice(0, 20)
      .map((item) => `“${clean(item.textContent)}”`)
      .join(", ");
    throw new Failure("no_such_element", `No option “${value}”. The options are: ${known}.`);
  }
  if (option.disabled) {
    throw new Failure("not_actionable", `The option “${value}” is disabled.`);
  }
  element.focus({ preventScroll: true });
  option.selected = true;
  const view = element.ownerDocument.defaultView;
  element.dispatchEvent(new view.Event("input", { bubbles: true }));
  element.dispatchEvent(new view.Event("change", { bubbles: true }));
  return { message: `Selected “${clean(option.textContent)}” in the ${describe(element)}.` };
}

const KEY_CODES = {
  Enter: 13,
  Tab: 9,
  Escape: 27,
  Backspace: 8,
  Delete: 46,
  ArrowLeft: 37,
  ArrowUp: 38,
  ArrowRight: 39,
  ArrowDown: 40,
  Home: 36,
  End: 35,
  PageUp: 33,
  PageDown: 34,
  " ": 32,
};

function keyInit(text) {
  const parts = text.length > 1 ? text.split("+") : [text];
  let key = parts.pop() || "+";
  const names = { Space: " ", Esc: "Escape", Return: "Enter", Ctrl: "Control", Cmd: "Meta" };
  key = names[key] || key;
  const modifiers = new Set(parts.map((part) => names[part] || part));
  for (const modifier of modifiers) {
    if (!["Control", "Shift", "Alt", "Meta"].includes(modifier)) {
      throw new Failure("invalid_params", `“${modifier}” is not a modifier key.`);
    }
  }
  if (key.length > 1 && !(key in KEY_CODES) && !/^F\d{1,2}$/.test(key)) {
    throw new Failure(
      "invalid_params",
      `“${key}” is not a key this browser can press. Use names such as Enter, Tab, Escape, ArrowDown, or one character.`,
    );
  }
  let code = key;
  if (key === " ") {
    code = "Space";
  } else if (/^[a-z]$/i.test(key)) {
    code = "Key" + key.toUpperCase();
  } else if (/^[0-9]$/.test(key)) {
    code = "Digit" + key;
  }
  const keyCode = KEY_CODES[key] ?? (key.length === 1 ? key.toUpperCase().charCodeAt(0) : 0);
  return {
    key,
    code,
    keyCode,
    which: keyCode,
    bubbles: true,
    cancelable: true,
    composed: true,
    ctrlKey: modifiers.has("Control"),
    shiftKey: modifiers.has("Shift"),
    altKey: modifiers.has("Alt"),
    metaKey: modifiers.has("Meta"),
  };
}

function focusable(root) {
  return [
    ...root.querySelectorAll(
      "a[href], button, input, select, textarea, summary, [tabindex], [contenteditable='true']",
    ),
  ].filter((item) => item.tabIndex >= 0 && !item.disabled && isVisible(item));
}

// What the key does when the page does not handle it itself.
function defaultAction(element, init) {
  const tag = element.tagName.toUpperCase();
  const editable =
    (tag === "INPUT" && roleOf(element) !== "button" && !["checkbox", "radio"].includes(element.type)) ||
    tag === "TEXTAREA";
  const plain = !init.ctrlKey && !init.altKey && !init.metaKey;
  if (init.key === "Enter" && plain) {
    if (tag === "INPUT" && editable && element.form) {
      element.form.requestSubmit();
    } else if (tag === "TEXTAREA") {
      setValue(element, element.value + "\n");
      notify(element, "insertLineBreak", null);
    } else if (["A", "BUTTON", "SUMMARY"].includes(tag) || roleOf(element) === "button") {
      element.click();
    }
  } else if (init.key === " " && plain && ["button", "checkbox", "radio"].includes(roleOf(element))) {
    element.click();
  } else if (init.key === "Tab" && plain) {
    const items = focusable(element.ownerDocument);
    const index = items.indexOf(element);
    const next = items[(index + (init.shiftKey ? -1 : 1) + items.length) % items.length];
    next?.focus();
  } else if (init.key.length === 1 && plain && editable && !element.readOnly) {
    setValue(element, element.value + init.key);
    notify(element, "insertText", init.key);
  } else if (init.key === "Backspace" && plain && editable && !element.readOnly) {
    setValue(element, element.value.slice(0, -1));
    notify(element, "deleteContentBackward", null);
  } else if (element.isContentEditable && plain && init.key.length === 1) {
    element.textContent += init.key;
    notify(element, "insertText", init.key);
  }
}

function press({ key, target }) {
  const init = keyInit(key);
  let element;
  if (target) {
    element = resolve(target);
    prepare(element);
    if (typeof element.focus === "function") {
      element.focus({ preventScroll: true });
    }
  } else {
    element = document.activeElement || document.body;
    // The focus may be inside a frame of the same site.
    while (element?.tagName === "IFRAME") {
      let inner = null;
      try {
        inner = element.contentDocument?.activeElement;
      } catch {
        inner = null;
      }
      if (!inner) {
        break;
      }
      element = inner;
    }
  }
  const view = element.ownerDocument.defaultView;
  const event = (type) => new view.KeyboardEvent(type, { ...init, view });
  if (element.dispatchEvent(event("keydown"))) {
    if (init.key.length === 1 || init.key === "Enter") {
      element.dispatchEvent(event("keypress"));
    }
    defaultAction(element, init);
  }
  element.dispatchEvent(event("keyup"));
  return { message: `Pressed ${key} on the ${describe(element)}.` };
}

function type({ target, text }) {
  const { what } = focus({ target });
  for (const character of text) {
    press({ key: character === "\n" ? "Enter" : character });
  }
  return { message: `Typed ${[...text].length} characters into the ${what}.` };
}

function drag({ from, to }) {
  const start = aim(from);
  const what = describe(start.element);
  uncovered(start.element, start.at);
  for (const kind of ["pointerover", "mouseover", "pointerdown", "mousedown"]) {
    pointer(start.element, kind, start.at);
  }
  const end = aim(to);
  const where = describe(end.element);
  const source = start.element.closest("[draggable='true']");
  if (source) {
    // The page uses drag and drop: its events carry the data.
    const data = new DataTransfer();
    const tell = (element, kind, at) =>
      element.dispatchEvent(
        new at.view.DragEvent(kind, {
          bubbles: true,
          cancelable: true,
          composed: true,
          dataTransfer: data,
          clientX: at.x,
          clientY: at.y,
        }),
      );
    tell(source, "dragstart", start.at);
    tell(end.element, "dragenter", end.at);
    tell(end.element, "dragover", end.at);
    tell(end.element, "drop", end.at);
    tell(source, "dragend", end.at);
  } else {
    for (const kind of ["pointermove", "mousemove"]) {
      pointer(start.element, kind, start.at);
      pointer(end.element, kind, end.at);
    }
  }
  pointer(end.element, "pointerup", end.at);
  pointer(end.element, "mouseup", end.at);
  return { message: `Dragged the ${what} to the ${where}.`, pointer: [end.at.x, end.at.y] };
}

async function fillForm({ fields }) {
  for (const [index, [target, value]] of fields.entries()) {
    try {
      const framed = inFrame(target);
      if (framed) {
        await callFrame(framed.frame, "fill_form", { fields: [[framed.target, value]] });
        continue;
      }
      const element = resolve(target);
      const tag = element.tagName.toUpperCase();
      const kind = (element.getAttribute("type") || "").toLowerCase();
      if (tag === "SELECT") {
        selectOption({ target, value });
      } else if (tag === "INPUT" && (kind === "checkbox" || kind === "radio")) {
        const wanted = !["false", "0", "off", "no", ""].includes(value.toLowerCase());
        if (element.checked !== wanted) {
          click({ target });
        }
      } else {
        fill({ target, value });
      }
    } catch (problem) {
      const name = target.ref || target.selector || target.text;
      // A frame names the field as it knows it: once is enough.
      const message = String(problem.message).replace(/^Field 1 \([^)]*\): /, "");
      throw new Failure(
        problem.kind || "script_error",
        `Field ${index + 1} (${name}): ${message}`,
      );
    }
  }
  return { message: `Filled ${fields.length} fields.`, filled: fields.length };
}

// Opens the file chooser of a file field, whose files the browser gives;
// with `check`, only checks that the field takes `count` files.
function openChooser({ target, count, check }) {
  const element = resolve(target);
  const isFileField =
    element.tagName.toUpperCase() === "INPUT" &&
    (element.getAttribute("type") || "").toLowerCase() === "file";
  if (!isFileField) {
    throw new Failure("invalid_params", `The ${describe(element)} is not a file field.`);
  }
  if (element.disabled) {
    throw new Failure("not_actionable", `The ${describe(element)} is disabled.`);
  }
  if (count > 1 && !element.multiple) {
    throw new Failure("invalid_params", "This file field takes one file.");
  }
  if (!check) {
    element.click();
  }
  return { what: describe(element), files: element.files?.length || 0 };
}

function upload({ target, files }) {
  const element = resolve(target);
  const isFileField =
    element.tagName.toUpperCase() === "INPUT" &&
    (element.getAttribute("type") || "").toLowerCase() === "file";
  if (!isFileField) {
    throw new Failure("invalid_params", `The ${describe(element)} is not a file field.`);
  }
  if (element.disabled) {
    throw new Failure("not_actionable", `The ${describe(element)} is disabled.`);
  }
  if (files.length > 1 && !element.multiple) {
    throw new Failure("invalid_params", "This file field takes one file.");
  }
  const data = new DataTransfer();
  for (const file of files) {
    const bytes = Uint8Array.from(atob(file.base64), (character) => character.charCodeAt(0));
    data.items.add(new File([bytes], file.name, { type: file.mime }));
  }
  element.files = data.files;
  const view = element.ownerDocument.defaultView;
  element.dispatchEvent(new view.Event("input", { bubbles: true, composed: true }));
  element.dispatchEvent(new view.Event("change", { bubbles: true }));
  const names = files.map((file) => file.name).join(", ");
  return { message: `Gave ${names} to the ${describe(element)}.` };
}

// ---- Measuring and checking ------------------------------------------------

// The entries of one kind the engine kept, or null when it does not
// measure that kind.
function entriesOf(type) {
  if (!PerformanceObserver.supportedEntryTypes?.includes(type)) {
    return null;
  }
  return new Promise((found) => {
    const seen = [];
    const observer = new PerformanceObserver((list) => seen.push(...list.getEntries()));
    try {
      observer.observe({ type, buffered: true });
    } catch {
      found(null);
      return;
    }
    // Buffered entries arrive in the next task.
    setTimeout(() => {
      seen.push(...observer.takeRecords());
      observer.disconnect();
      found(seen);
    }, 60);
  });
}

// What the start script of the agent's world (vitals.js) measured for this
// document; null when the document was loaded before automation began.
function vitals() {
  return globalThis.__bitterAgentVitals ?? null;
}

// Cumulative layout shift as Chrome reports it: the largest sum of
// unexpected shifts in a window of at most 5 seconds with gaps under 1
// second. Also the largest of those shifts.
function layoutShift(shifts) {
  let best = 0;
  let sum = 0;
  let first = 0;
  let previous = 0;
  let open = false;
  let worst = null;
  for (const shift of shifts) {
    if (shift.input) {
      continue;
    }
    if (open && (shift.at - previous >= 1000 || shift.at - first >= 5000)) {
      open = false;
    }
    if (!open) {
      open = true;
      sum = 0;
      first = shift.at;
    }
    sum += shift.value;
    previous = shift.at;
    best = Math.max(best, sum);
    if (!worst || shift.value > worst.value) {
      worst = shift;
    }
  }
  return { value: Math.round(best * 1000) / 1000, worst };
}

// The layout shift metric and the list of the largest shifts since a time.
function shiftReport(measured, since = 0) {
  if (!measured) {
    return {
      metric: {
        name: "Cumulative layout shift",
        value: null,
        unit: "",
        about: "measured from the tab's next load",
      },
      shifts: [],
    };
  }
  const shifts = measured.shifts.filter((shift) => shift.at >= since);
  const { value, worst } = layoutShift(shifts);
  const where = (element) =>
    element.isConnected ? describe(element) : "an element no longer on the page";
  const listed = [...shifts]
    .sort((a, b) => b.value - a.value)
    .slice(0, 5)
    .map((shift) => ({
      at_ms: Math.round(shift.at - since),
      value: Math.round(shift.value * 10000) / 10000,
      expected: shift.input,
      elements: shift.sources.map((source) => ({
        element: where(source.element),
        from: source.from,
        to: source.to,
      })),
    }));
  return {
    metric: {
      name: "Cumulative layout shift",
      value,
      unit: "",
      about: worst
        ? `measured; largest shift ${Math.round(worst.value * 10000) / 10000}: ${where(
            worst.sources[0].element,
          )}`
        : "measured",
    },
    shifts: listed,
  };
}

// Interaction to next paint from the engine's event timing: the longest
// time from an input to the next paint, or for 50 interactions or more,
// the one after every 50 longest.
function interactionReport(measured, since = 0, countBefore = 0) {
  const name = "Interaction to next paint";
  if (!measured || !PerformanceObserver.supportedEntryTypes?.includes("event")) {
    return { name, value: null, unit: "ms", about: measured ? "" : "measured from the tab's next load" };
  }
  const timed = [...measured.interactions.values()]
    .filter((entry) => entry.at >= since)
    .sort((a, b) => b.duration - a.duration);
  const count = Math.max(timed.length, (performance.interactionCount ?? 0) - countBefore);
  if (!timed.length) {
    return {
      name,
      value: null,
      unit: "ms",
      about: count
        ? `${count} interaction(s), each painted within 16 ms`
        : "no interaction with the page yet",
    };
  }
  const pick = timed[Math.min(timed.length - 1, Math.floor(count / 50))];
  const target = pick.target?.isConnected ? describe(pick.target) : "an element no longer on the page";
  return {
    name,
    value: Math.round(pick.duration),
    unit: "ms",
    about: `${pick.name} on ${target}; ${count} interaction(s)`,
  };
}

// The long tasks of the load, from the timer of the start script.
function longTasks(measured) {
  if (!measured) {
    return { name: "Long tasks", value: null, unit: "", about: "measured from the tab's next load" };
  }
  const blocked = measured.pauses.reduce((sum, pause) => sum + pause.ms, 0);
  return {
    name: "Long tasks",
    value: measured.pauses.length,
    unit: "",
    about: `measured until 10 s after the load; ${blocked} ms blocked in all`,
  };
}

// Metrics without a value whose reason is that the engine lacks them.
function notMeasured(metrics) {
  return metrics.filter((metric) => metric.value === null && !metric.about).map((metric) => metric.name);
}

async function measure() {
  const round = (value) => (typeof value === "number" ? Math.round(value * 10) / 10 : null);
  const navigation = performance.getEntriesByType("navigation")[0];
  const paints = performance.getEntriesByType("paint");
  const paint = (name) => round(paints.find((entry) => entry.name === name)?.startTime);
  const largest = await entriesOf("largest-contentful-paint");
  const measured = vitals();
  const shifted = shiftReport(measured);
  const lcp = largest?.at(-1);
  const resources = performance.getEntriesByType("resource");
  const bytes = (entry) => entry.transferSize || entry.encodedBodySize || 0;
  const row = (entry) => ({
    url: clip(entry.name, 300),
    duration_ms: Math.round(entry.duration),
    bytes: bytes(entry),
  });
  const top = (order) => [...resources].sort(order).slice(0, 5).map(row);
  const metrics = [
    { name: "Time to first byte", value: round(navigation?.responseStart), unit: "ms" },
    { name: "First contentful paint", value: paint("first-contentful-paint"), unit: "ms" },
    {
      name: "Largest contentful paint",
      value: largest === null ? null : round(lcp?.startTime ?? null),
      unit: "ms",
      about: lcp?.element ? describe(lcp.element) : "",
    },
    shifted.metric,
    longTasks(measured),
    interactionReport(measured),
    { name: "DOM content loaded", value: round(navigation?.domContentLoadedEventEnd), unit: "ms" },
    { name: "Load", value: round(navigation?.loadEventEnd || null), unit: "ms" },
    { name: "Requests", value: resources.length + (navigation ? 1 : 0), unit: "" },
    {
      name: "Transferred",
      value: resources.reduce((sum, entry) => sum + bytes(entry), navigation ? bytes(navigation) : 0),
      unit: "bytes",
    },
    { name: "Elements", value: document.getElementsByTagName("*").length, unit: "" },
  ];
  return {
    metrics,
    shifts: shifted.shifts,
    slowest: top((a, b) => b.duration - a.duration),
    largest: top((a, b) => bytes(b) - bytes(a)).filter((entry) => entry.bytes > 0),
    not_measured: notMeasured(metrics),
  };
}

// ---- A recording of the page's work ---------------------------------------
//
// The engine does not report long tasks. A timer that should fire every
// 50 ms shows them all the same: when the page's thread is busy, the
// timer is late, and by how much is how long the page did not answer.

const SAMPLE_MS = 50;

function recordStart() {
  recordEnd();
  const watch = {
    began: performance.now(),
    last: performance.now(),
    pauses: [],
    added: 0,
    removed: 0,
    interactions: performance.interactionCount ?? 0,
  };
  watch.timer = setInterval(() => {
    const now = performance.now();
    const late = now - watch.last - SAMPLE_MS;
    if (late >= 50 && watch.pauses.length < 1000) {
      watch.pauses.push({ at: Math.round(watch.last - watch.began), ms: Math.round(late) });
    }
    watch.last = now;
  }, SAMPLE_MS);
  watch.observer = new MutationObserver((changes) => {
    for (const change of changes) {
      watch.added += change.addedNodes.length;
      watch.removed += change.removedNodes.length;
    }
  });
  watch.observer.observe(document, { childList: true, subtree: true });
  state.watch = watch;
  return { message: "Recording what the page does from now on. End it with `perf --record stop`." };
}

function recordEnd() {
  const watch = state.watch;
  if (watch) {
    clearInterval(watch.timer);
    watch.observer.disconnect();
    state.watch = null;
  }
  return watch;
}

async function recordStop() {
  const watch = recordEnd();
  if (!watch) {
    // The page that was recorded is gone: a navigation replaced it.
    // What this page did since it started is what can be told.
    return { ...(await measure()), navigated: true };
  }
  const ended = performance.now();
  const bytes = (entry) => entry.transferSize || entry.encodedBodySize || 0;
  const during = performance
    .getEntriesByType("resource")
    .filter((entry) => entry.startTime >= watch.began);
  const row = (entry) => ({
    url: clip(entry.name, 300),
    duration_ms: Math.round(entry.duration),
    bytes: bytes(entry),
    at_ms: Math.round(entry.startTime - watch.began),
  });
  const top = (order) => [...during].sort(order).slice(0, 5).map(row);
  const longest = watch.pauses.reduce((most, pause) => (pause.ms > most.ms ? pause : most), {
    at: 0,
    ms: 0,
  });
  const shifted = shiftReport(vitals(), watch.began);
  const metrics = [
    { name: "Recorded", value: Math.round(ended - watch.began), unit: "ms" },
    {
      name: "Pauses of the page",
      value: watch.pauses.length,
      unit: "",
      about: watch.pauses.length
        ? `${watch.pauses.reduce((sum, pause) => sum + pause.ms, 0)} ms in all`
        : "",
    },
    {
      name: "Longest pause",
      value: longest.ms,
      unit: "ms",
      about: longest.ms ? `${longest.at} ms into the recording` : "",
    },
    { name: "Requests", value: during.length, unit: "" },
    {
      name: "Transferred",
      value: during.reduce((sum, entry) => sum + bytes(entry), 0),
      unit: "bytes",
    },
    { name: "Nodes added", value: watch.added, unit: "" },
    { name: "Nodes removed", value: watch.removed, unit: "" },
    shifted.metric,
    interactionReport(vitals(), watch.began, watch.interactions),
  ];
  return {
    metrics,
    pauses: watch.pauses.slice(0, 50),
    shifts: shifted.shifts,
    slowest: top((a, b) => b.duration - a.duration),
    largest: top((a, b) => bytes(b) - bytes(a)).filter((entry) => entry.bytes > 0),
    not_measured: notMeasured(metrics),
  };
}

// Checks the page for common accessibility problems, with the roles and
// names the snapshot uses.
function audit() {
  const problems = [];
  const report = (rule, message, element) => {
    if (problems.length < 100) {
      problems.push({ rule, message, ref: element ? referenceOf(element) : "" });
    }
  };
  if (!clean(document.documentElement.getAttribute("lang"))) {
    report("document-language", "The page names no language (the lang attribute of html).");
  }
  if (!clean(document.title)) {
    report("document-title", "The page has no title.");
  }
  const ids = new Map();
  let level = 0;
  for (const element of document.querySelectorAll("*")) {
    if (isHidden(element)) {
      continue;
    }
    const tag = element.tagName.toUpperCase();
    const role = roleOf(element);
    const what = describe(element);
    if (element.id) {
      if (ids.has(element.id)) {
        report("duplicate-id", `The id “${element.id}” is used more than once.`, element);
      }
      ids.set(element.id, element);
    }
    if (tag === "IMG" && !element.hasAttribute("alt") && role === "img" && !nameOf(element, role)) {
      report("image-alt", "The image has no text alternative (alt).", element);
    } else if (
      ["textbox", "searchbox", "combobox", "listbox", "checkbox", "radio", "slider"].includes(role) &&
      !nameOf(element, role)
    ) {
      report("field-name", `The ${role} has no label.`, element);
    } else if ((role === "button" || role === "link") && !nameOf(element, role)) {
      report(`${role}-name`, `The ${role} has no text or label.`, element);
    } else if (tag === "IFRAME" && !nameOf(element, role)) {
      report("frame-title", "The frame has no title.", element);
    }
    if (role === "heading") {
      const now = Number(element.getAttribute("aria-level") || tag.slice(1)) || 0;
      if (level && now > level + 1) {
        report("heading-order", `The ${what} skips from level ${level} to level ${now}.`, element);
      }
      level = now || level;
    }
    if (element.tabIndex > 0) {
      report("tab-order", `The ${what} has a positive tabindex, which changes the tab order.`, element);
    }
  }
  return { problems, checked: document.querySelectorAll("*").length };
}

// ---- Request phases ------------------------------------------------------

// How long each request of the page spent in each phase, as the page's
// own timing entries say. A site that does not allow its timing to be
// read gives zeros for the phases, and they are left out.
function timings() {
  const round = (value) => Math.max(0, Math.round(value));
  const entries = [
    ...performance.getEntriesByType("navigation"),
    ...performance.getEntriesByType("resource"),
  ].map((entry) => {
    const phase = { url: entry.name === "document" ? location.href : entry.name };
    phase.start_ms = round(entry.startTime);
    if (entry.requestStart > 0) {
      phase.dns_ms = round(entry.domainLookupEnd - entry.domainLookupStart);
      phase.connect_ms = round(entry.connectEnd - entry.connectStart);
      phase.tls_ms =
        entry.secureConnectionStart > 0 ? round(entry.connectEnd - entry.secureConnectionStart) : 0;
      phase.wait_ms = round(entry.responseStart - entry.requestStart);
      phase.receive_ms = round(entry.responseEnd - entry.responseStart);
    }
    phase.total_ms = round(entry.duration);
    if (entry.nextHopProtocol) {
      phase.protocol = entry.nextHopProtocol;
    }
    if (entry.transferSize > 0) {
      phase.transferred = entry.transferSize;
    }
    return phase;
  });
  return { entries };
}

// ---- Local storage -------------------------------------------------------

// Reads the local storage, the session storage, the IndexedDB databases,
// the caches and the service workers of the page's site, or writes them.
// With `frames`, the frames of other sites below are read too, each as
// the page's site keeps it for them. `frame_writes` are given to those
// frames: each writes the one of its own origin.
async function storage({
  items,
  session,
  indexed_db: databases,
  cache_storage: cached,
  service_workers: workers,
  only_origin: onlyOrigin,
  frames,
  frame_writes: frameWrites,
  depth = 0,
}) {
  let stores;
  try {
    stores = [window.localStorage, window.sessionStorage];
  } catch {
    stores = null;
  }
  if (!stores || location.origin === "null") {
    return { origin: null, items: {}, session: {}, indexed_db: [] };
  }
  if (onlyOrigin !== undefined && onlyOrigin !== location.origin) {
    return { origin: location.origin, skipped: true };
  }
  if (frameWrites?.length && depth < MAX_FRAME_DEPTH) {
    await Promise.all(
      foreignFrames(document).flatMap((frame) =>
        frameWrites.map((entry) =>
          callFrame(frame, "storage", {
            items: entry.local_storage,
            session: entry.session_storage,
            indexed_db: entry.indexed_db,
            cache_storage: entry.cache_storage,
            service_workers: entry.service_workers,
            only_origin: entry.origin,
            frame_writes: frameWrites,
            depth: depth + 1,
          }).catch(() => null),
        ),
      ),
    );
  }
  if (items || session || databases || cached || workers) {
    let written = 0;
    for (const [store, given] of [
      [stores[0], items],
      [stores[1], session],
    ]) {
      for (const [key, value] of Object.entries(given || {})) {
        store.setItem(key, value);
        written += 1;
      }
    }
    if (cached?.length) {
      await cachesWrite(cached);
    }
    if (workers?.length) {
      workersWrite(workers);
    }
    if (!databases?.length) {
      return { origin: location.origin, written };
    }
    // The page may keep a database open: the saved one replaces it when
    // the page lets go of it, at the latest when it is left.
    const waited = await Promise.race([
      idbWrite(databases).then(
        () => "written",
        (problem) => `not written: ${problem?.message || problem}`,
      ),
      new Promise((done) => setTimeout(() => done("waiting"), 3000)),
    ]);
    return { origin: location.origin, written, indexed_db: waited };
  }
  if (frameWrites?.length) {
    return { origin: location.origin, written: 0 };
  }
  const read = (store) => {
    const found = {};
    for (let index = 0; index < store.length; index += 1) {
      const key = store.key(index);
      found[key] = store.getItem(key);
    }
    return found;
  };
  const { databases: saved, skipped } = await idbRead();
  const { caches: cacheList, skipped: cacheSkipped } = await cachesRead();
  const result = {
    origin: location.origin,
    items: read(stores[0]),
    session: read(stores[1]),
    indexed_db: saved,
    indexed_db_skipped: skipped,
    cache_storage: cacheList,
    cache_storage_skipped: cacheSkipped,
    service_workers: await workersRead(),
  };
  if (frames && depth < MAX_FRAME_DEPTH && document.body) {
    const answers = await Promise.all(
      foreignFrames(document).map((frame) =>
        callFrame(frame, "storage", { frames: true, depth: depth + 1 }).catch(() => null),
      ),
    );
    result.frames = answers
      .filter((answer) => answer?.origin)
      .flatMap((answer) => [answer, ...(answer.frames || [])].map(({ frames: _, ...rest }) => rest));
  }
  return result;
}

// ---- Dispatch ------------------------------------------------------------

const operations = {
  snapshot,
  timings,
  record_start: recordStart,
  record_stop: recordStop,
  listen,
  read,
  storage,
  extract,
  check,
  click,
  hover,
  scroll,
  fill,
  select_option: selectOption,
  press,
  type,
  drag,
  fill_form: fillForm,
  upload,
  open_chooser: openChooser,
  locate,
  measure,
  audit,
  count_text: countText,
  rect,
  outcome,
  handled,
  focus,
};

// Whether a click or a form submission, as it ended, loads another page.
// The browser then waits for that page instead of guessing.
// What is remembered of an event while it is dispatched: its path is
// gone afterwards.
function remember(event) {
  return { event, path: event.composedPath() };
}

function leaves({ event, path }) {
  return leavesThePage(event, path);
}

// Records, for the input the browser sends itself, the clicks and form
// submissions of this document.
if (!state.listening) {
  state.listening = true;
  state.seen = [];
  const keep = (event) => {
    if (state.seen.length < 50) {
      state.seen.push(remember(event));
    }
  };
  addEventListener("click", keep, true);
  addEventListener("submit", keep, true);
  // An event counts as handled once every listener of the page has run:
  // a task queued while it is dispatched runs after them.
  state.handled = {};
  const count = (event) => {
    const handled = state.handled;
    setTimeout(() => {
      handled[event.type] = (handled[event.type] || 0) + 1;
    }, 0);
  };
  addEventListener("click", count, true);
  addEventListener("keyup", count, true);
  // A navigation a listener starts, by script or by a link: the browser
  // waits for its page instead of a fixed time.
  state.navigations = [];
  if (typeof navigation === "object" && navigation) {
    navigation.addEventListener("navigate", (event) => {
      if (state.navigations.length < 10) {
        state.navigations.push(event);
      }
    });
  }
}

// Whether a navigation the page started loads another document: not one
// within this document, a download, one the page cancelled, or one it
// took over (the address then already shows its destination).
function leavesByScript(event) {
  return (
    !event.defaultPrevented &&
    !event.destination.sameDocument &&
    !event.downloadRequest &&
    !event.hashChange &&
    location.href !== event.destination.url
  );
}

function leavesThePage(event, path) {
  if (event.defaultPrevented) {
    return false;
  }
  if (event.type === "submit") {
    const form = event.target;
    const action = String(form.action || "");
    return form.target !== "_blank" && !action.startsWith("javascript:");
  }
  const link = path.find((node) => node.tagName?.toUpperCase() === "A" && node.hasAttribute("href"));
  if (!link || link.target === "_blank" || link.hasAttribute("download")) {
    return false;
  }
  let target;
  try {
    target = new URL(link.href, document.baseURI);
  } catch {
    return false;
  }
  if (!["http:", "https:"].includes(target.protocol)) {
    return false;
  }
  const here = new URL(location.href);
  const samePage =
    target.origin === here.origin &&
    target.pathname === here.pathname &&
    target.search === here.search;
  return !(samePage && target.hash);
}

try {
  const run = operations[operation];
  touching = false;
  if (!run) {
    throw new Failure("internal", `The page script has no operation “${operation}”.`);
  }
  const seen = [];
  const note = (event) => seen.push(remember(event));
  // A navigation the page's listeners start while the operation runs.
  const navigationsBefore = (state.navigations ||= []).length;
  addEventListener("click", note, true);
  addEventListener("submit", note, true);
  let result;
  try {
    const given = JSON.parse(input);
    touching = given.touch === true;
    const framed = inFrame(given.target);
    const [from, to] = [inFrame(given.from), inFrame(given.to)];
    if (from || to) {
      // A drag inside one frame is that frame's; from one document to
      // another there is nothing a script can drag.
      if (!from || !to || from.frame !== to.frame) {
        throw new Failure(
          "invalid_params",
          "A drag by script stays inside one document: both ends must be in the same frame.",
        );
      }
      result = await callFrame(from.frame, operation, {
        ...given,
        from: from.target,
        to: to.target,
      });
    } else if (framed) {
      result = await forward(operation, given, framed);
    } else {
      // A text that names nothing here may name an element of a frame of
      // another site, which then does the work.
      const elsewhere =
        given.target?.text !== undefined ? await textFrame(given.target.text) : null;
      result = elsewhere
        ? await forward(operation, given, { frame: elsewhere, target: given.target })
        : await run(given);
    }
  } finally {
    removeEventListener("click", note, true);
    removeEventListener("submit", note, true);
  }
  if (
    result &&
    typeof result === "object" &&
    (seen.some(leaves) || state.navigations.slice(navigationsBefore).some(leavesByScript))
  ) {
    result.navigates = true;
  }
  return JSON.stringify({ ok: result });
} catch (problem) {
  const kind = problem instanceof Failure ? problem.kind : "script_error";
  return JSON.stringify({ error: { kind, message: String(problem.message || problem) } });
}
