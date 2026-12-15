// Shared by the GTK panels and the isolated debugger. Arguments are JSON data.
({panel, selector = "body", key = "", value = "", action = "read", area = "local"}) => {
  if (panel === "Elements") {
    const nodes = document.querySelectorAll(selector);
    const node = nodes[0];
    if (!node) throw new Error("No element matches this selector");
    if (action !== "read") {
      if (!key) throw new Error("Enter a CSS property");
      if (action === "remove") node.style.removeProperty(key);
      else {
        if (!CSS.supports(key, value)) throw new Error("Unsupported property or value");
        node.style.setProperty(key, value);
      }
    }
    const styles = getComputedStyle(node);
    const box = node.getBoundingClientRect();
    const properties = key ? [key] : ["display","position","color","background-color","font","width","height","padding","border","margin"];
    return {
      matches: nodes.length, element: node.tagName, id: node.id,
      attributes: Object.fromEntries(Array.from(node.attributes).slice(0,100).map(a=>[a.name,a.value.slice(0,1024)])),
      box: {x:box.x, y:box.y, width:box.width, height:box.height},
      computed: Object.fromEntries(properties.map(k=>[k,styles.getPropertyValue(k)])),
      children: Array.from(node.children).slice(0,100).map(c=>c.tagName+(c.id?"#"+c.id:"")),
      html: node.outerHTML.slice(0,8192)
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
    const keys = key ? [key] : Array.from({length:Math.min(store.length,100)},(_,i)=>store.key(i));
    return {origin:location.origin,area,total:store.length,entries:keys.map(k=>[k,store.getItem(k)?.slice(0,4096) ?? null])};
  }
  const entries = performance.getEntries();
  return {
    timeOrigin:performance.timeOrigin, elapsedMs:performance.now(), nodes:document.getElementsByTagName("*").length,
    navigation:performance.getEntriesByType("navigation")[0]?.toJSON(),
    total:entries.length,entries:entries.slice(-100).map(e=>({
      type:e.entryType, name:e.name.slice(0,1024), startMs:e.startTime, durationMs:e.duration,
      initiator:e.initiatorType, bytes:e.transferSize
    }))
  };
}
