// This helper lives only in the isolated editor world. The score is a
// display hint: the engine, not this parser, resolves the cascade.
node => {
  const state = globalThis.bitterDeclarations ??= {disabled:new WeakMap(), rows:new Map(), next:0};
  function toggle(id) {
    const row = state.rows.get(id);
    if (!row) throw new Error('Rules changed. Refresh and try again.');
    const {style,name,value,priority} = row;
    let off = state.disabled.get(style);
    if (!off) state.disabled.set(style,off = new Map());
    if (off.has(name)) {
      const saved = off.get(name);
      if (style.cssText === saved.after) style.cssText = saved.before;
      else style.setProperty(name,saved.value,saved.priority);
      off.delete(name);
    } else {
      if (style.getPropertyValue(name) !== value || style.getPropertyPriority(name) !== priority)
        throw new Error('The declaration changed. Refresh to inspect it.');
      const before = style.cssText;
      style.removeProperty(name);
      off.set(name,{value,priority,before,after:style.cssText});
    }
  }
  function register(style, entries) {
    for (const [name,saved] of state.disabled.get(style) || []) {
      if (entries.length >= 120) break;
      entries.push({name,value:saved.value,important:!!saved.priority,disabled:true});
    }
    for (const entry of entries) {
      entry.token = ++state.next;
      state.rows.set(entry.token,{style,name:entry.name,value:entry.value,priority:entry.important?'important':''});
    }
  }
  // Split only at top-level commas; complex nth expressions are
  // deliberately left unscored. A choice of a pseudo-element never
  // matches the element itself.
  function score(input, match, depth=0) {
    if (depth>12 || /&/.test(input) || (!match && /::/.test(input))) return null;
    const choices=[];
    let a=0,b=0,c=0,start=0;
    for (let i=0;i<=input.length;) {
      const ch=input[i];
      if (i===input.length || ch===',') {
        if (!match || node.matches(input.slice(start,i))) choices.push([a,b,c]);
        a=b=c=0;start=++i;continue;
      }
      if (/[\s>+~*]/.test(ch)) { i++;continue; }
      if (ch==='[') {
        const attr=input.slice(i).match(/^\[(?:"[^"]*"|'[^']*'|[^\]"'])*\]/);
        if (!attr) return null;
        b++;i+=attr[0].length;continue;
      }
      const part=input.slice(i).match(/^::[\w-]+(\([^()]*\))?/);
      if (part) { i+=part[0].length;continue; }
      const token=input.slice(i).match(/^([#.:]?)((?:[\w-]|[^\0-\x7f]|\\[0-9a-f]{1,6}\s?|\\.)+)/i);
      if (!token) return null;
      i+=token[0].length;
      if (token[1]===':') {
        if (input[i]!=='(') {b++;continue;}
        const fn=token[2].toLowerCase();
        const first=++i;
        let level=1;
        while (i<input.length && level) {
          if (input[i]==='(') level++;
          if (input[i]===')') level--;
          if (/['"]/.test(input[i])) return null;
          i++;
        }
        if (level) return null;
        if (fn==='where') continue;
        if (!['is','not','has'].includes(fn)) return null;
        const inner=score(input.slice(first,i-1),false,depth+1);
        if (!inner) return null;
        a+=inner[0]; b+=inner[1]; c+=inner[2];
      } else if (token[1]==='#') a++;
      else if (token[1]==='.') b++;
      else c++;
    }
    return choices.sort((x,y)=>y[0]-x[0]||y[1]-x[1]||y[2]-x[2])[0];
  }
  function specificity(selector) {
    if (selector==='element.style') return 'inline';
    try { return score(selector,true)?.join('–') || ''; } catch { return ''; }
  }
  function parentValues(fields) {
    const parent=node.parentElement;
    if (!parent) return null;
    const own=getComputedStyle(node), inherited=getComputedStyle(parent), values={};
    for (const name of ['color','font-family','font-size','font-weight','line-height','letter-spacing','text-align','visibility','cursor']) {
      const value=inherited.getPropertyValue(name);
      if (!fields.has(name) && value && own.getPropertyValue(name)===value) values[name]=value.slice(0,256);
    }
    return {from:parent.localName+(parent.id?'#'+parent.id.slice(0,64):''),values};
  }
  return {toggle,register,specificity,parentValues,reset:()=>state.rows.clear()};
}
