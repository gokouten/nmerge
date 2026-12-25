// 放进每个网页里的脚本：交出网页上的文字、标出差异，把滚动、点击、输入告诉另一栏。
(() => {
  if (window.__nmerge) return;
  const send = (message) => window.nsh.postMessage(JSON.stringify(message));
  let nodes = [];
  // 自己引起的滚动和点击不再往外说，否则几栏会来回带动。
  let quiet = 0;
  // 替别的栏点击时，网页自己又会报一遍输入，也不算。
  let acting = false;
  const hush = (ms) => { quiet = Date.now() + ms; };

  const skipped = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "TEXTAREA", "TITLE"]);
  const shown = (node) => {
    const parent = node.parentElement;
    if (!parent || skipped.has(parent.tagName)) return false;
    return parent.getClientRects().length > 0 && getComputedStyle(parent).visibility !== "hidden";
  };
  const squeeze = (text) => text.replace(/\s+/g, " ").trim();

  // 压缩空白以后的第 `column` 个字，在原来的文字里是第几个。
  const place = (raw, column) => {
    let count = 0, started = false, space = false;
    for (let i = 0; i < raw.length; i++) {
      if (/\s/.test(raw[i])) { space = started; continue; }
      if (space) { if (count === column) return i - 1; count++; space = false; }
      if (count === column) return i;
      started = true;
      count++;
    }
    return raw.trimEnd().length;
  };

  const path = (element) => {
    const steps = [];
    for (let e = element; e && e !== document.documentElement; e = e.parentElement) {
      if (e.id && document.querySelectorAll("#" + CSS.escape(e.id)).length === 1) {
        steps.unshift("#" + CSS.escape(e.id));
        return steps.join(" > ");
      }
      const alike = e.parentElement ? [...e.parentElement.children].filter((c) => c.tagName === e.tagName) : [e];
      steps.unshift(`${e.tagName.toLowerCase()}:nth-of-type(${alike.indexOf(e) + 1})`);
    }
    return steps.length ? "html > " + steps.join(" > ") : "html";
  };
  const find = (selector) => { try { return document.querySelector(selector); } catch { return null; } };
  const ratio = (at, most) => (most > 0 ? at / most : 0);

  let sent = 0;
  document.addEventListener("scroll", (event) => {
    if (Date.now() < quiet) return;
    const now = Date.now();
    const go = () => {
      sent = Date.now();
      const whole = event.target === document;
      const e = whole ? document.scrollingElement : event.target;
      if (!e) return;
      send({ kind: "scroll", path: whole ? "" : path(e), x: ratio(e.scrollLeft, e.scrollWidth - e.clientWidth), y: ratio(e.scrollTop, e.scrollHeight - e.clientHeight) });
    };
    clearTimeout(window.__nmergeScroll);
    if (now - sent > 30) go(); else window.__nmergeScroll = setTimeout(go, 30);
  }, true);
  document.addEventListener("click", (event) => {
    if (!acting && event.isTrusted && event.target instanceof Element) send({ kind: "click", path: path(event.target) });
  }, true);
  document.addEventListener("input", (event) => {
    const e = event.target;
    if (acting || !event.isTrusted || !(e instanceof Element)) return;
    // 密码不往外传。
    if (e.type === "password") return;
    send({ kind: "input", path: path(e), value: "value" in e ? e.value : e.textContent, checked: Boolean(e.checked) });
  }, true);

  const apply = {
    scroll(m) {
      const e = m.path ? find(m.path) : document.scrollingElement;
      if (!e) return;
      hush(150);
      e.scrollTo({ left: m.x * (e.scrollWidth - e.clientWidth), top: m.y * (e.scrollHeight - e.clientHeight), behavior: "instant" });
    },
    click(m) { find(m.path)?.click?.(); },
    input(m) {
      const e = find(m.path);
      if (!e || e.type === "password") return;
      if (e.type === "checkbox" || e.type === "radio") e.checked = m.checked;
      else if ("value" in e) e.value = m.value;
      else e.textContent = m.value;
      e.dispatchEvent(new Event("input", { bubbles: true }));
      e.dispatchEvent(new Event("change", { bubbles: true }));
    },
  };

  // 不往网页里加元素，免得算成网页变了。
  const sheet = new CSSStyleSheet();
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];

  let changed;
  new MutationObserver(() => {
    clearTimeout(changed);
    changed = setTimeout(() => send({ kind: "changed" }), 500);
  }).observe(document.documentElement, { subtree: true, childList: true, characterData: true });

  window.__nmerge = {
    // 网页上看得见的文字，一段一个。
    texts() {
      nodes = [];
      const walk = document.createTreeWalker(document.body ?? document.documentElement, NodeFilter.SHOW_TEXT);
      while (walk.nextNode()) if (squeeze(walk.currentNode.data) && shown(walk.currentNode)) nodes.push(walk.currentNode);
      return nodes.map((n) => squeeze(n.data));
    },
    apply(message) {
      acting = true;
      try { apply[message.kind]?.(message); } finally { acting = false; }
    },
    // `marks` 的每项是一种颜色和它的几段：[第几段文字, 从第几个字, 到第几个字]，没有后两个就是整段。
    mark(marks) {
      if (!window.CSS?.highlights) return;
      let rules = "";
      for (const { name, back, text, places } of marks) {
        const ranges = places.flatMap(([i, from, to]) => {
          const node = nodes[i];
          if (!node?.isConnected) return [];
          const range = new Range();
          range.setStart(node, from == null ? 0 : place(node.data, from));
          range.setEnd(node, to == null ? node.data.length : place(node.data, to));
          return [range];
        });
        CSS.highlights.set(name, new Highlight(...ranges));
        rules += `::highlight(${name}) { background-color: ${back}; color: ${text}; }\n`;
      }
      sheet.replaceSync(rules);
    },
    show(i) {
      const element = nodes[i]?.parentElement;
      if (!element) return;
      hush(300);
      element.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" });
    },
    zoom(percent) { hush(150); document.documentElement.style.zoom = percent / 100; },
    height() { return Math.max(document.documentElement.scrollHeight, document.body?.scrollHeight ?? 0); },
    // 网页本身和它用到的文件。
    resources() {
      const all = new Set([location.href]);
      for (const e of performance.getEntriesByType("resource")) all.add(e.name);
      for (const e of document.querySelectorAll("img[src], script[src]")) all.add(e.src);
      for (const e of document.querySelectorAll("link[rel~=stylesheet][href], link[rel~=icon][href]")) all.add(e.href);
      return [...all].filter((url) => /^https?:/.test(url));
    },
    // 能从网页里清掉的这个网站的数据。
    async forget() {
      for (const one of document.cookie.split(";")) {
        const name = one.split("=")[0].trim();
        if (name) document.cookie = `${name}=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/`;
      }
      localStorage.clear();
      sessionStorage.clear();
      if (window.caches) for (const name of await caches.keys()) await caches.delete(name);
      return true;
    },
  };
  send({ kind: "ready" });
})();
