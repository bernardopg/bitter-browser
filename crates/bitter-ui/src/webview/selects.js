// Marks the drop-down lists whose background the page sets, for
// selects.css. Runs in a script world of its own; see selects.rs.
(() => {
  const lists = document.getElementsByTagName("select");
  // What the engine gives a list the page does not color: light and dark.
  const own = new Set(["rgb(255, 255, 255)", "rgb(30, 30, 30)"]);
  const native = new Set(["auto", "menulist", "menulist-button"]);
  const seen = new WeakSet();
  let waiting = false, all = false;
  // Whole pixels, one of the rules that selects.rs writes.
  const pixels = size => Math.min(64, Math.round(parseFloat(size) || 0));
  const mark = list => {
    seen.add(list);
    const marked = list.hasAttribute("data-bitter-select");
    const style = getComputedStyle(list);
    if (!marked && !native.has(style.appearance)) return;
    const image = marked
      ? list.hasAttribute("data-bitter-image")
      : style.backgroundImage !== "none";
    const colored = !list.multiple && list.size < 2 && (image || !own.has(style.backgroundColor));
    if (colored === marked) return;
    if (colored) {
      const end = pixels(style.paddingInlineEnd);
      list.setAttribute("data-bitter-start", pixels(style.paddingInlineStart));
      if (image) list.setAttribute("data-bitter-image", "");
      list.setAttribute("data-bitter-select", end);
    } else {
      for (const name of ["select", "start", "image"]) list.removeAttribute("data-bitter-" + name);
    }
  };
  const look = () => {
    waiting = false;
    for (const list of lists) if (all || !seen.has(list)) mark(list);
    all = false;
  };
  // Once per frame, before it is painted, and only when something changed.
  const soon = every => {
    all ||= every;
    if (waiting) return;
    waiting = true;
    requestAnimationFrame(look);
  };
  new MutationObserver(() => soon(false)).observe(document, {childList: true, subtree: true});
  // Colors change with a late style sheet and with a theme on the root.
  const theme = new MutationObserver(() => soon(true));
  const root = () => {
    for (const element of [document.documentElement, document.body])
      if (element) theme.observe(element, {attributes: true});
    soon(true);
  };
  root();
  document.addEventListener("DOMContentLoaded", root);
  document.addEventListener("load", event => {
    if (/^(link|style)$/i.test(event.target.localName ?? "")) soon(true);
  }, true);
  addEventListener("load", () => soon(true));
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => soon(true));
})();
