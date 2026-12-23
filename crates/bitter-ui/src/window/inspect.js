// Shared by the GTK panels and the isolated debugger. Arguments are JSON data.
// `limit` caps the storage entries read and `clip` the length of a value;
// `list` reads every entry after a change, not only the key changed.
({panel, selector = "body", key = "", value = "", action = "read", area = "local", limit = 100, clip = 4096, list = false, tree = false, external = [], edit}, editor, outline) => {
  if (panel === "Elements") {
    const undoing = tree && action === 'dom' && edit.op === 'undo';
    const nodes = document.querySelectorAll(undoing ? 'body' : selector);
    let node = nodes[0];
    if (!node) throw new Error("No element matches this selector");
    if (tree && action === "branch") {
      // Opening a branch leaves the selection and its styles alone.
      outline.change(node, edit);
      return {lines: outline.lines()};
    }
    if (tree && action === 'toggle') {
      editor(node).toggle(edit);
    } else if (tree && action === 'dom') {
      const history = globalThis.bitterUndo ??= [];
      const target = node;
      const parent = target.parentElement, next = target.nextSibling;
      const safe = /^(div|span|p|section|article|header|footer|main|aside|nav|h[1-6]|ol|ul|li|strong|em|small|b|i|label|button|a|pre|code|blockquote|figure|figcaption)$/;
      if (undoing) {
        const undo = history.pop();
        if (!undo) throw new Error('No DOM edit to undo');
        node = undo();
      } else if (edit.op === 'add') {
        const tag = edit.tag.trim().toLowerCase();
        if (!safe.test(tag) || !(safe.test(node.localName) || node === document.body))
          throw new Error('Choose a content container and a basic HTML tag');
        const child = document.createElement(tag);
        child.textContent = edit.text;
        target.append(child);
        history.push(() => { if (child.parentElement === target) child.remove(); return target; });
        node = child;
      } else if (!parent || target === document.body || !document.body?.contains(target)) {
        throw new Error('Select an element inside the body');
      } else if (edit.op === 'text') {
        if (target.childElementCount || !safe.test(target.localName)) throw new Error('Select a text-only HTML element');
        const before = Array.from(target.childNodes);
        target.textContent = edit.text;
        history.push(() => { target.replaceChildren(); for (const child of before) target.append(child); return target; });
      } else {
        if (edit.op === 'remove') { target.remove(); node = parent; }
        else if (edit.op === 'up' && target.previousElementSibling) parent.insertBefore(target,target.previousElementSibling);
        else if (edit.op === 'down' && target.nextElementSibling) parent.insertBefore(target,target.nextElementSibling.nextSibling);
        else throw new Error('No sibling in that direction');
        history.push(() => {
          if (!parent.isConnected) return document.body;
          parent.insertBefore(target,next?.parentNode === parent ? next : null);
          return target;
        });
      }
      if (history.length > 25) history.shift();
      if (!node.isConnected) node = document.body;
    } else if (tree && (action === "select" || action === "highlight")) {
      // Paint only a temporary outline. No overlay nodes or inline styles
      // are added to the page, even when selection changes rapidly.
      const mark = (el, color) => el.animate(
        [{outline: "2px solid " + color}, {outline: "2px solid transparent"}],
        {duration: 1500, easing: "ease-in"}
      );
      mark(node, "#3584e4");
      if (action === "highlight" && getComputedStyle(node).display.includes("grid")) {
        for (let i = 0; i < Math.min(100, node.children.length); i++)
          mark(node.children[i], "#9141ac");
      }
    } else if (action !== "read") {
      if (!key) throw new Error("Enter a CSS property");
      if (action === "remove") node.style.removeProperty(key);
      else {
        const important = tree && /!important\s*$/i.test(value);
        const raw = important ? value.replace(/!important\s*$/i, "").trimEnd() : value;
        if (!CSS.supports(key, raw)) throw new Error("Unsupported property or value");
        node.style.setProperty(key, raw, important ? "important" : "");
      }
    }
    const styles = getComputedStyle(node);
    const box = node.getBoundingClientRect();
    const properties = [key, "display","position","color","background-color","font","width","height","padding","border","margin"];
    let layout, rules, partial, inherited;
    if (tree) {
      const cascade = editor?.(node);
      cascade?.reset();
      const opaque = new WeakSet();
      const sides = (group, suffix = "") => ["top", "right", "bottom", "left"].map(
        side => styles.getPropertyValue(group + "-" + side + suffix)
      );
      const border = sides("border", "-width"), padding = sides("padding");
      const content = (size, axis) => {
        if (styles.boxSizing !== "border-box" || !size.endsWith("px")) return size;
        const inset = i => parseFloat(border[i]) + parseFloat(padding[i]);
        return Math.max(0, parseFloat(size) - inset(axis) - inset(axis+2)) + "px";
      };
      layout = {
        margin: sides("margin"), border, padding,
        width: content(styles.width, 1), height: content(styles.height, 0),
        cssWidth: styles.width, cssHeight: styles.height,
        display: styles.display, sizing: styles.boxSizing,
        columns: styles.gridTemplateColumns.slice(0, 512),
        rows: styles.gridTemplateRows.slice(0, 512), gap: styles.gap
      };
      const flex = styles.display.includes("flex");
      if (flex || styles.display.includes("grid")) {
        layout.flow = flex ? `${styles.flexDirection} · ${styles.flexWrap}` : styles.gridAutoFlow;
        layout.justify = styles.justifyContent;
        layout.align = styles.alignItems;
        if (!flex) layout.areas = styles.gridTemplateAreas.slice(0, 512);
        if (box.width && box.height) {
          // Preserve DOM numbering even when order, wrapping or a span moves
          // an item. Read actual border boxes rather than guessing track sizes.
          layout.items = [];
          layout.limited = node.children.length > 100;
          for (let i = 0; i < Math.min(node.children.length, 100); i++) {
            const child = node.children[i];
            const position = getComputedStyle(child).position;
            if (position === "absolute" || position === "fixed") continue;
            const rect = child.getBoundingClientRect();
            if (!rect.width || !rect.height) continue;
            layout.items.push({index: i + 1, name: child.localName.slice(0, 48),
              x: rect.left - box.left, y: rect.top - box.top,
              width: rect.width, height: rect.height});
          }
        }
      }
      // Bound both traversal and the number of native widgets created.
      rules = [];
      partial = false;
      // Let WebKit settle selector specificity, layer order, importance and
      // source order. The temporary sheet contains only CSSOM selectors and
      // random custom properties with integer IDs, never author values.
      const bodies = new Map(external);
      const mirror = new CSSStyleSheet();
      const prefix = "--bitter-" + crypto.getRandomValues(new Uint32Array(4)).join("-") + "-";
      const markers = new Map(), claims = [], inline = new Map(), priorities = new Set();
      const insert = (parent, text) => {
        const index = parent.insertRule(text, parent.cssRules.length);
        return parent.cssRules[index];
      };
      // Large sites have tens of thousands of rules (YouTube: 26,000), and
      // the ones that win are often the last. Time is what counts.
      let remaining = 200000, budget = 600, layered = false;
      let until = performance.now() + 600;
      const spent = () => --remaining < 0 || !budget || (remaining % 256 === 0 && performance.now() > until);
      const collect = (selector, style, parent, href) => {
        const declarations = [], byName = new Map();
        let target;
        if (parent) {
          target = insert(parent, ":not(*) {}");
          target.selectorText = selector;
        }
        // WebKit enumerates longhands. Group them for display, but compare
        // each longhand separately so a shorthand can be partly overridden.
        const groups = new Map();
        const probe = document.createElement("span").style;
        for (const shorthand of ["font", "margin", "padding", "border", "gap", "background"]) {
          const serialized = style.getPropertyValue(shorthand);
          if (!serialized || serialized.length > 1024) continue;
          probe.cssText = "";
          probe.setProperty(shorthand, serialized);
          for (let j = 0; j < probe.length; j++) {
            const field = probe.item(j);
            if (style.getPropertyValue(field) === probe.getPropertyValue(field))
              groups.set(field, shorthand);
          }
        }
        for (let i = 0; i < Math.min(512, style.length); i++) {
          const field = style.item(i);
          const name = groups.get(field) || field;
          let entry = byName.get(name);
          if (!entry) {
            if (!budget) { partial = true; break; }
            const value = style.getPropertyValue(name);
            if (name.length > 256 || value.length > 1024) { partial = true; continue; }
            budget--;
            entry = {name, value, important: !!style.getPropertyPriority(name), wins: 0, fields: 0};
            declarations.push(entry);
            byName.set(name, entry);
          }
          entry.fields++;
          const id = String(claims.length + 1);
          claims.push({field, entry, id});
          if (!markers.has(field)) markers.set(field, prefix + markers.size);
          const priority = style.getPropertyPriority(field);
          if (priority) priorities.add(id);
          if (target) target.style.setProperty(markers.get(field), id, priority);
          else inline.set(field, id);
        }
        if (style.length > 512) partial = true;
        if (cascade && !opaque.has(style.parentRule?.parentStyleSheet)) {
          const count = declarations.length;
          cascade.register(style,declarations);
          if (declarations.length > count+budget) { declarations.length=count+budget; partial=true; }
          budget -= declarations.length-count;
        }
        if (parent && parent !== mirror && !scopes.has(parent)) layered = true;
        if (declarations.length) rules.push({selector: selector.slice(0, 512), href, declarations, specificity:cascade?.specificity(selector)});
      };
      collect("element.style", node.style, null, "");
      const layerName = name => name.split(".").map(part => CSS.escape(part)).join(".");
      // :is() gives the nesting selector its parent's list specificity.
      // Never rewrite ampersands in quoted strings or escaped identifiers.
      const nested = (outer, inner) => {
        if (!outer) return inner;
        if (outer.length + inner.length > 4096 || /["'\\,]/.test(inner)) return null;
        if (!inner.includes("&")) return ":is(" + outer + ") " + inner;
        if (inner.indexOf("&") !== inner.lastIndexOf("&")) return null;
        return inner.replace("&", () => ":is(" + outer + ")");
      };
      // Whether a rule inside @container or @scope applies depends on the
      // sizes around the element and on its ancestors. The engine answers
      // that: a first pass (`asked` is a map) only gathers the questions,
      // and `ask` puts them all to the engine at once.
      let asked = null;
      const answers = new Map(), scopes = new WeakSet();
      const applies = (selector, around) => {
        if (!around.length) return !asked && node.matches(selector);
        const key = around.join("{") + "{" + selector;
        if (!asked) {
          if (answers.get(key) === undefined) partial = true;
          return !!answers.get(key);
        }
        if (asked.size < 2000) asked.set(key, {selector, around});
        return false;
      };
      const ask = () => {
        const questions = new CSSStyleSheet();
        // The element's place in the document: a rule for it alone keeps
        // the answers of its ancestors, which it would inherit, away.
        let place = "";
        for (let at = node; at !== document.documentElement; at = at.parentElement)
          place = ">:nth-child(" + (1 + Array.prototype.indexOf.call(at.parentElement.children, at)) + ")" + place;
        const own = insert(questions, ":root" + place + " {}");
        const names = new Map();
        for (const [key, {selector, around}] of asked) {
          const name = prefix + "asked-" + names.size;
          try {
            questions.insertRule(around.map(part => part + "{").join("") + selector + "{" + name + ":1 !important}" + "}".repeat(around.length), questions.cssRules.length);
            own.style.setProperty(name, "0");
            names.set(key, name);
          } catch { /* No answer: the rule counts as not read. */ }
        }
        const before = [...document.adoptedStyleSheets];
        try {
          document.adoptedStyleSheets = [...before, questions];
          const resolved = getComputedStyle(node);
          for (const [key, name] of names) answers.set(key, resolved.getPropertyValue(name).trim() === "1");
        } finally {
          document.adoptedStyleSheets = before;
        }
      };
      const visit = (list, depth, parent, href, outer = "", around = []) => {
        if (depth > 12) { partial = true; return; }
        for (const rule of list) {
          if (spent()) { partial = true; remaining = 0; break; }
          if (rule instanceof CSSStyleRule) {
            const selector = nested(outer, rule.selectorText);
            if (!selector) { partial = true; continue; }
            if (applies(selector, around)) collect(selector, rule.style, parent, href);
            if (rule.cssRules?.length) visit(rule.cssRules, depth+1, parent, href, selector, around);
          } else if (rule.constructor.name === "CSSNestedDeclarations") {
            // Directly in @scope, they are for the root of the scope.
            const selector = outer || (around.length ? ":where(:scope)" : "");
            if (selector && applies(selector, around)) collect(selector, rule.style, parent, href);
          } else if (rule instanceof CSSMediaRule) {
            if (matchMedia(rule.conditionText).matches) visit(rule.cssRules, depth+1, parent, href, outer, around);
          } else if (rule instanceof CSSSupportsRule) {
            if (CSS.supports(rule.conditionText)) visit(rule.cssRules, depth+1, parent, href, outer, around);
          } else if (rule.constructor.name === "CSSContainerRule") {
            const condition = "@container " + [rule.containerName, rule.containerQuery].filter(Boolean).join(" ");
            visit(rule.cssRules, depth+1, parent, href, outer, [...around, condition]);
          } else if (rule.constructor.name === "CSSScopeRule") {
            // Inside a style rule, & in the scope's limits is that rule.
            if (outer) { partial = true; continue; }
            const scope = "@scope" + (rule.start ? " (" + rule.start + ")" : "") + (rule.end ? " to (" + rule.end + ")" : "");
            // The nearer scope wins, so the copy keeps the scope.
            const copy = asked ? parent : insert(parent, scope + " {}");
            if (!asked && (parent === mirror || scopes.has(parent))) scopes.add(copy);
            visit(rule.cssRules, depth+1, copy, href, "", [...around, scope]);
          } else if (rule instanceof CSSImportRule) {
            if (rule.styleSheet && (!rule.media.length || matchMedia(rule.media.mediaText).matches)) {
              const dest = rule.layerName == null || asked ? parent : insert(parent, "@layer " + layerName(rule.layerName) + " {}");
              sheet(rule.styleSheet, depth+1, dest);
            }
          } else if (rule.constructor.name === "CSSLayerStatementRule") {
            if (!asked) insert(parent, "@layer " + Array.from(rule.nameList, layerName).join(",") + ";");
          } else if (rule.constructor.name === "CSSLayerBlockRule") {
            const layer = asked ? parent : insert(parent, "@layer " + layerName(rule.name) + " {}");
            visit(rule.cssRules, depth+1, layer, href, outer, around);
          } else if (rule.constructor.name === "CSSStartingStyleRule") {
            // What an element changes from when it first appears, never
            // what it has now.
          } else if (rule.cssRules && !(rule instanceof CSSKeyframesRule)) {
            partial = true;
          }
        }
      };
      const parsed = new Map();
      const sheet = (source, depth, parent) => {
        if (source.disabled || (source.media.length && !matchMedia(source.media.mediaText).matches)) return;
        try {
          let list;
          try { list = source.cssRules; } catch {
            const css = bodies.get(source.href);
            if (css === undefined) { partial = true; return; }
            // This parser is detached. An opaque stylesheet is never
            // adopted, inserted in the DOM or requested a second time.
            let copy = parsed.get(source);
            if (!copy) {
              copy = new CSSStyleSheet();
              opaque.add(copy);
              copy.replaceSync(css);
              parsed.set(source, copy);
            }
            if (/@import\b/i.test(css)) partial = true;
            list = copy.cssRules;
          }
          visit(list, depth, parent, source.href || "");
        } catch { partial = true; }
      };
      const original = [...document.adoptedStyleSheets];
      const walk = () => {
        for (const sources of [document.styleSheets, original]) {
          for (const source of sources) {
            if (spent()) { partial = true; remaining = 0; break; }
            sheet(source, 0, mirror);
          }
        }
      };
      asked = new Map();
      walk();
      if (asked.size) ask();
      asked = null;
      remaining = 200000;
      until = performance.now() + 600;
      walk();
      if (claims.length) {
        try {
          document.adoptedStyleSheets = [...original, mirror];
          const resolved = getComputedStyle(node);
          const winners = new Map();
          for (const [field, marker] of markers) {
            let winner = resolved.getPropertyValue(marker).trim();
            const local = inline.get(field);
            if (local && (priorities.has(local) || !priorities.has(winner))) winner = local;
            if (!winner) partial = true;
            winners.set(field, winner);
          }
          for (const {field, entry, id} of claims) {
            if (winners.get(field) === id) entry.wins++;
          }
        } finally {
          document.adoptedStyleSheets = original;
        }
      }
      // The rule that wins comes first, as in other browsers: the inline
      // style, then higher specificity, then later in the source. With
      // cascade layers, only the source order is known here.
      const rank = rule => rule.selector === "element.style" ? [Infinity]
        : layered || !rule.specificity ? [0] : rule.specificity.split("–").map(Number);
      const higher = (a, b) => {
        const [x, y] = [rank(a), rank(b)];
        const at = x.findIndex((n, i) => n !== (y[i] ?? 0));
        return at < 0 ? 0 : (y[at] ?? 0) - x[at];
      };
      rules = rules.reverse().sort(higher);
      inherited = cascade?.parentValues(markers);
      // Include final values even for inherited properties and animation
      // results, which have no winning declaration on the selected node.
      properties.push(...markers.keys());
      properties.push("box-sizing", "gap", "grid-template-columns", "grid-template-rows", "line-height", "opacity", "overflow", "z-index");
    }
    return {
      inherited, selectedPath: tree && action === 'dom' ? outline.path(node) : undefined,
      rules, partial, layout, lines: tree ? outline.lines(node) : undefined, matches: action === 'dom' ? 1 : nodes.length, element: node.tagName, id: node.id,
      attributes: Object.fromEntries(Array.from(node.attributes).slice(0,100).map(a=>[a.name,a.value.slice(0,1024)])),
      box: {x:box.x, y:box.y, width:box.width, height:box.height},
      computed: Object.fromEntries([...new Set(properties.filter(Boolean))].slice(0, 180)
        .map(k => [k, styles.getPropertyValue(k).slice(0, 4096)])),
      children: tree ? undefined : Array.from(node.children).slice(0,100).map(c=>c.tagName+(c.id?"#"+c.id:"")),
      html: tree ? undefined : node.outerHTML.slice(0,8192)
    };
  }
  if (panel === "Storage") {
    if (area === "cookies") {
      if (action !== "read") {
        if (!/^[a-zA-Z0-9_-]+$/.test(key)) throw new Error("Invalid cookie name");
        document.cookie = key+"="+encodeURIComponent(value)+"; Path=/; SameSite=Lax"+(action==="remove"?"; Max-Age=0":"");
      }
      return {origin:location.origin, cookies:document.cookie.slice(0,32768)};
    }
    const store = area === "local" ? localStorage : sessionStorage;
    if (action === "set") store.setItem(key, value);
    if (action === "remove") store.removeItem(key);
    if (action === "clear") store.clear();
    const keys = key && !list ? [key] : Array.from({length:Math.min(store.length,limit)},(_,i)=>store.key(i));
    return {origin:location.origin,area,total:store.length,entries:keys.map(k=>[k,store.getItem(k)?.slice(0,clip) ?? null])};
  }
  // Only the native dock in its private inspection world uses this range.
  const now = performance.now();
  if (action === "start") globalThis.__bitterRangeStart = now;
  const from = action === "stop" ? globalThis.__bitterRangeStart ?? now : 0;
  if (action === "stop") delete globalThis.__bitterRangeStart;
  const entries = action === "start" ? [] : performance.getEntries().filter(e => e.startTime >= from && e.startTime <= now);
  return {
    timeOrigin:performance.timeOrigin, elapsedMs:performance.now(), nodes:document.getElementsByTagName("*").length,
    navigation:performance.getEntriesByType("navigation")[0]?.toJSON(),
    total:entries.length,entries:entries.slice(-100).map(e=>({
      type:e.entryType, name:e.name.slice(0,1024), startMs:e.startTime-from, durationMs:e.duration,
      initiator:e.initiatorType, bytes:e.transferSize
    }))
  };
}
