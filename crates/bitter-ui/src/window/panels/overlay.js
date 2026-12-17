// Return drawing coordinates in viewport CSS pixels. Do not insert nodes,
// change styles or install listeners in the inspected document.
selector => {
  const node = document.querySelector(selector);
  if (!node) return null;
  const style = getComputedStyle(node);
  const rect = node.getBoundingClientRect();
  const {left, top, width, height} = rect;
  const boxes = [[left, top, width, height]];
  const lines = [], labels = [];
  const grid = style.display.includes('grid');
  const flex = style.display.includes('flex');
  if (grid || flex) {
    for (let i = 0; i < Math.min(node.children.length, 100); i++) {
      const child = node.children[i];
      if (['fixed', 'absolute'].includes(getComputedStyle(child).position)) continue;
      const r = child.getBoundingClientRect();
      if (r.width && r.height) boxes.push([r.left, r.top, r.width, r.height]);
    }
  }
  const result = {boxes, lines, labels};
  if (!grid && !flex) return result;
  // A transformed bounding rectangle does not identify the track axes.
  for (let el = node; el; el = el.parentElement) {
    const s = getComputedStyle(el);
    if (s.transform !== 'none' || s.rotate !== 'none' || s.scale !== 'none') return result;
  }
  const inset = side => parseFloat(style[`padding${side}`]) + parseFloat(style[`border${side}Width`]);
  const x = left + inset('Left') - node.scrollLeft;
  const y = top + inset('Top') - node.scrollTop;
  const w = width - inset('Left') - inset('Right');
  const h = height - inset('Top') - inset('Bottom');
  const rtl = style.direction === 'rtl';
  if (style.writingMode !== 'horizontal-tb' || w <= 0 || h <= 0) return result;
  if (flex) {
    const row = style.flexDirection.startsWith('row');
    const reverse = style.flexDirection.endsWith('reverse');
    const wrap = style.flexWrap === 'wrap-reverse';
    const dx = (row ? reverse : wrap) !== rtl ? -1 : 1;
    const dy = (row ? wrap : reverse) ? -1 : 1;
    const a = x + (dx < 0 ? w : 0), b = y + (dy < 0 ? h : 0);
    for (const [u, v, name] of [[dx, 0, row ? 'main' : 'cross'], [0, dy, row ? 'cross' : 'main']]) {
      const endX = a + u*w, endY = b + v*h;
      lines.push([a,b,endX,endY]);
      for (const sign of [-1,1]) lines.push([endX,endY,endX-u*9+v*sign*5,endY-v*9+u*sign*5]);
      labels.push([(a+endX)/2 - (v ? dx*25 : 0), (b+endY)/2 - (u ? dy*14 : 0), name]);
    }
    return result;
  }
  // WebKit serializes resolved tracks as pixels, optionally with [names].
  // Skip unsupported serializations instead of inventing evenly spaced lines.
  function tracks(raw, gap, extent, alignment, flip) {
    const parts = raw.replace(/\[[^\]]*\]/g, ' ').trim().split(/\s+/);
    if (parts.length > 128 || !parts.every(p => /^\d+(\.\d+)?px$/.test(p))) return [];
    const sizes = parts.map(parseFloat);
    const n = sizes.length;
    let space = gap.endsWith('%') ? extent * parseFloat(gap)/100 : parseFloat(gap) || 0;
    const free = extent - sizes.reduce((a,b) => a+b,0) - space*(n-1);
    let offset = 0;
    if (alignment === 'center') offset = free/2;
    if (['end','flex-end',flip ? 'left' : 'right'].includes(alignment)) offset = free;
    if (free > 0 && alignment === 'space-between' && n > 1) space += free/(n-1);
    if (free > 0 && alignment === 'space-around') { space += free/n; offset = free/(2*n); }
    if (free > 0 && alignment === 'space-evenly') { offset = free/(n+1); space += offset; }
    const pos = v => flip ? extent-v : v;
    const points = [pos(offset)];
    sizes.forEach((size,i) => {
      offset += size;
      points.push(pos(offset + (i+1<n ? space/2 : 0)));
      offset += space;
    });
    return points;
  }
  const cols = tracks(style.gridTemplateColumns, style.columnGap, w, style.justifyContent, rtl);
  const rows = tracks(style.gridTemplateRows, style.rowGap, h, style.alignContent, false);
  cols.forEach((v,i) => { lines.push([x+v,y,x+v,y+h]); labels.push([x+v,y-14,String(i+1)]); });
  rows.forEach((v,i) => { lines.push([x,y+v,x+w,y+v]); labels.push([x-19,y+v,String(i+1)]); });
  const areas = new Map();
  const template = style.gridTemplateAreas;
  if (template.length > 16384) return result;
  for (const [j,line] of (template.match(/"[^"]*"/g) || []).entries()) {
    if (j+1 >= rows.length) break;
    line.slice(1,-1).trim().split(/\s+/).forEach((name,i) => {
      if (/^\.+$/.test(name) || i+1 >= cols.length) return;
      const area = areas.get(name) || [i,j];
      areas.set(name, [area[0],area[1],i+1,j+1]);
    });
  }
  for (const [name,[l,t,r,b]] of areas) {
    if (labels.length >= 320) break;
    labels.push([x+(cols[l]+cols[r])/2,y+(rows[t]+rows[b])/2,name.slice(0,32)]);
  }
  return result;
}
