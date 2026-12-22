// The document as the Elements panel lists it: one entry per line of HTML.
// Which branches are open belongs to the nodes, not to the panel, so it
// survives a refresh and the node moving. Runs in the panel's own world.
(() => {
  const state = globalThis.bitterTree ??=
    {open: new WeakSet(), shown: new WeakMap(), touched: false, last: null};
  const LINES = 1000, CHILDREN = 200, INLINE = 160;
  const raw = /^(script|style|pre|textarea)$/;
  const empty = /^(area|base|br|col|embed|hr|img|input|link|meta|source|track|wbr)$/;
  // A form field named "children" hides the form's own property.
  const own = (type, name) => {
    const {get} = Object.getOwnPropertyDescriptor(type.prototype, name);
    return node => get.call(node);
  };
  const children = own(Element, "children"), attributes = own(Element, "attributes");
  const childNodes = own(Node, "childNodes");
  const clip = (text, size) => text.length > size ? text.slice(0, size) + "…" : text;
  const listed = node => node.nodeType === 1 || node.nodeType === 8 ||
    ((node.nodeType === 3 || node.nodeType === 4) && /\S/.test(node.data));
  // Text without the indentation of the source around it.
  const prose = text => clip(text.slice(0, 4000).replace(/\s+/g, " ").trim(), 1000);
  const code = text => {
    const lines = clip(text, 10000).replace(/^\s*\n|\s+$/g, "").split("\n");
    const indent = Math.min(...lines.filter(line => line.trim()).map(line => line.search(/\S/)));
    return lines.map(line => line.slice(indent)).join("\n");
  };
  const position = el => {
    let index = 1;
    for (let other = el.previousElementSibling; other; other = other.previousElementSibling) index++;
    return index;
  };
  const path = el => {
    const steps = [];
    for (; el.parentElement; el = el.parentElement) {
      if (steps.length >= 512) throw new Error("Element nesting exceeds 512 levels");
      steps.unshift(`>:nth-child(${position(el)})`);
    }
    return ":root" + steps.join("");
  };
  const reveal = node => {
    for (let el = node, parent; (parent = el.parentElement); el = parent) {
      state.open.add(parent);
      const index = Array.prototype.indexOf.call(childNodes(parent), el);
      if (index >= (state.shown.get(parent) ?? CHILDREN)) state.shown.set(parent, index + 1);
    }
  };
  // Until the person opens or closes something, a small page is shown whole
  // and a large one down to about a screen of lines.
  const begin = () => {
    const {documentElement: root, body} = document;
    if (root) state.open.add(root);
    if (!body) return;
    state.open.add(body);
    let left = 60 - children(body).length;
    const queue = Array.from(children(body)).slice(0, 60);
    for (let el; (el = queue.shift());) {
      const count = children(el).length;
      if (!count || count > left || el.localName === "svg") continue;
      state.open.add(el);
      left -= count;
      queue.push(...children(el));
    }
  };
  const change = (node, {op, all}) => {
    state.touched = true;
    if (op === "more") {
      state.shown.set(node, (state.shown.get(node) ?? CHILDREN) + CHILDREN);
      return;
    }
    const nodes = [node];
    if (all) for (const el of node.getElementsByTagName("*")) {
      if (nodes.length >= LINES) break;
      nodes.push(el);
    }
    for (const el of nodes) state.open[op === "open" ? "add" : "delete"](el);
  };
  const lines = (node = state.last?.deref()) => {
    if (!node?.isConnected) node = document.body ?? document.documentElement;
    if (!state.touched) begin();
    if (state.last?.deref() !== node) {
      reveal(node);
      state.last = new WeakRef(node);
    }
    const out = [];
    const put = (kind, depth, selector, parts, more) =>
      out.push({kind, depth, selector, parts, ...more});
    const opening = el => {
      const parts = [["mark", "<"], ["tag", el.localName]];
      let count = 0;
      for (const {name, value} of attributes(el)) {
        // The browser's own marks, see webview/selects.rs.
        if (/^data-bitter-(select|start|image)$/.test(name)) continue;
        if (++count > 64) { parts.push(["mark", " …"]); break; }
        parts.push(["name", " " + clip(name, 256)]);
        if (value) parts.push(["mark", '="'], ["value", clip(value, 1024)], ["mark", '"']);
      }
      parts.push(["mark", ">"]);
      return parts;
    };
    const closing = el => [["mark", "</"], ["tag", el.localName], ["mark", ">"]];
    const comment = data => [["comment", `<!--${clip(data, 1000)}-->`]];
    const walk = (el, depth, selector) => {
      const display = children(el).length ? getComputedStyle(el).display : "";
      const badge = /grid/.test(display) ? [["badge", " grid"]] : /flex/.test(display) ? [["badge", " flex"]] : [];
      const more = {current: el === node};
      const first = opening(el);
      const nodes = Array.from(childNodes(el)).filter(listed);
      const only = nodes.length === 1 && nodes[0].nodeType === 3 && nodes[0].data.trim();
      if (!nodes.length) {
        put("open", depth, selector, [...first, ...(empty.test(el.localName) ? [] : closing(el)), ...badge], more);
      } else if (only && only.length <= INLINE && !only.includes("\n")) {
        put("open", depth, selector, [...first, ["text", only], ...closing(el), ...badge], more);
      } else if (!state.open.has(el) || depth >= 512) {
        put("open", depth, selector, [...first, ["mark", "…"], ...closing(el), ...badge], {...more, open: false});
      } else {
        put("open", depth, selector, [...first, ...badge], {...more, open: true});
        const shown = state.shown.get(el) ?? CHILDREN;
        let index = 0;
        for (const [i, child] of nodes.entries()) {
          if (i >= shown) {
            put("more", depth + 1, selector, [], {count: nodes.length - i});
            break;
          }
          if (out.length >= LINES) break;
          if (child.nodeType === 1) {
            walk(child, depth + 1, `${selector}>:nth-child(${++index})`);
          } else if (child.nodeType === 8) {
            put("text", depth + 1, selector, comment(child.data));
          } else {
            const text = raw.test(el.localName) ? code(child.data) : prose(child.data);
            put("text", depth + 1, selector, [["text", text]]);
          }
        }
        put("close", depth, selector, closing(el));
      }
    };
    for (const child of document.childNodes) {
      if (child.nodeType === 10) {
        const id = child.publicId ? ` PUBLIC "${child.publicId}" "${child.systemId}"` : child.systemId ? ` SYSTEM "${child.systemId}"` : "";
        put("text", 0, ":root", [["comment", `<!doctype ${child.name}${clip(id, 512)}>`]]);
      } else if (child.nodeType === 8) put("text", 0, ":root", comment(child.data));
      else if (child.nodeType === 1) walk(child, 0, ":root");
    }
    if (out.length >= LINES) put("cut", 0, ":root", []);
    return out;
  };
  return {change, lines, path};
})()
