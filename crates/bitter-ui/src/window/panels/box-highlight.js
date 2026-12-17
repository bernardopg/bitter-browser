// A short Web Animation leaves neither helper nodes nor inline declarations.
(selector, layer) => {
  globalThis.bitterBoxFlash?.cancel();
  const node = document.querySelector(selector);
  if (!node) return;
  const style = getComputedStyle(node);
  const edges = ["top", "right", "bottom", "left"];
  const widths = (group, suffix = "") => edges.map(side =>
    Math.max(0, parseFloat(style.getPropertyValue(`${group}-${side}${suffix}`)) || 0));
  const frame = {};
  if (layer === "border") frame.borderColor = "#e5a50a";
  if (layer === "content") {
    frame.backgroundClip = "content-box";
    frame.backgroundColor = "#3584e480";
  }
  if (layer === "margin" || layer === "padding") {
    const inset = layer === "padding";
    const color = inset ? "inset #33d17a88" : "#ff780088";
    const offsets = widths(layer);
    const sign = inset ? -1 : 1;
    frame.boxShadow = [[0,-1],[1,0],[0,1],[-1,0]].map(([x,y], i) =>
      `${sign*x*offsets[i]}px ${sign*y*offsets[i]}px 0 ${color}`).join(",");
  }
  globalThis.bitterBoxFlash = node.animate([frame, frame], {duration: 900});
}
