// Runs inside every site. Mirrors chosen elements into the title bar.
// The site can see and change everything here, so keep secrets out of it.
(() => {
  if (window.top !== window || window.__untab) return;

  const css = window.__untabCss;
  delete window.__untabCss;

  const post = (message) => window.ipc.postMessage(JSON.stringify(message));
  const CLICKABLE = 'button, a[href], input, select, summary, [role="button"], [role="tab"], [role="switch"]';
  const MAX_ICON = 16000;

  let items = [];
  let timer = 0;
  let lastValues = '';

  const find = (selector) => {
    try { return document.querySelector(selector); } catch { return null; }
  };
  const clean = (text) => (text || '').replace(/\s+/g, ' ').trim().slice(0, 120);

  const iconOf = (element) => {
    const svg = [...element.querySelectorAll('svg')].find((s) => s.getClientRects().length);
    if (!svg) return null;
    const copy = svg.cloneNode(true);
    const size = svg.getBoundingClientRect();
    if (!copy.getAttribute('viewBox')) copy.setAttribute('viewBox', `0 0 ${size.width} ${size.height}`);
    copy.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
    copy.setAttribute('width', '20');
    copy.setAttribute('height', '20');
    copy.removeAttribute('style');
    const source = new XMLSerializer().serializeToString(copy);
    return source.length <= MAX_ICON ? source : null;
  };

  const valueOf = (item) => {
    const element = find(item.selector);
    if (!element) return { found: false };
    const text = clean(element.innerText || element.value);
    return {
      found: true,
      disabled: !!element.disabled || element.getAttribute('aria-disabled') === 'true',
      text,
      label: clean(element.getAttribute('aria-label') || element.title || text),
      icon: item.button ? iconOf(element) : null,
    };
  };

  const refresh = () => {
    const values = items.map(valueOf);
    const serialized = JSON.stringify(values);
    if (serialized !== lastValues) {
      lastValues = serialized;
      post({ type: 'values', values });
    }
  };

  // Prefer ids, fall back to position in the tree. Labels are avoided because
  // they change with state and language ("Play" / "Pause").
  const selectorFor = (element) => {
    const path = [];
    for (let node = element; node && node !== document.documentElement; node = node.parentElement) {
      if (node.id && !/\d{3,}/.test(node.id)) {
        const byId = `#${CSS.escape(node.id)}`;
        if (document.querySelectorAll(byId).length === 1) { path.unshift(byId); break; }
      }
      const tag = CSS.escape(node.localName);
      const twins = node.parentElement
        ? [...node.parentElement.children].filter((c) => c.localName === node.localName)
        : [node];
      path.unshift(twins.length > 1 ? `${tag}:nth-of-type(${twins.indexOf(node) + 1})` : tag);
    }
    const selector = path.join(' > ');
    return find(selector) === element ? selector : null;
  };

  // Picking: outline the element under the pointer, pin it on click.
  let outline = null;
  let target = null;

  const aim = (event) => {
    const element = document.elementFromPoint(event.clientX, event.clientY);
    if (!element) return;
    target = element.closest(CLICKABLE) || element;
    const box = target.getBoundingClientRect();
    Object.assign(outline.style, {
      left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px`,
    });
  };
  const swallow = (event) => { event.preventDefault(); event.stopImmediatePropagation(); };
  const choose = (event) => {
    swallow(event);
    aim(event);
    const selector = target && selectorFor(target);
    if (selector) post({ type: 'picked', selector, button: target.matches(CLICKABLE) });
  };
  const cancel = (event) => {
    if (event.key === 'Escape') { swallow(event); post({ type: 'cancelled' }); }
  };
  const LISTENERS = [
    ['mousemove', aim], ['click', choose], ['keydown', cancel],
    ['pointerdown', swallow], ['mousedown', swallow], ['pointerup', swallow], ['mouseup', swallow],
  ];

  const setPicking = (picking) => {
    if (picking === !!outline) return;
    if (picking) {
      outline = document.createElement('div');
      Object.assign(outline.style, {
        position: 'fixed', zIndex: 2147483647, pointerEvents: 'none', boxSizing: 'border-box',
        border: '2px solid #ff9d42', background: 'rgba(255, 157, 66, 0.18)', borderRadius: '4px',
      });
      document.documentElement.append(outline);
    } else {
      outline.remove();
      outline = target = null;
    }
    for (const [type, handler] of LISTENERS) {
      window[picking ? 'addEventListener' : 'removeEventListener'](type, handler, true);
    }
  };

  Object.defineProperty(window, '__untab', {
    value: Object.freeze({
      setPicking,
      setItems(next) {
        items = next;
        lastValues = '';
        clearInterval(timer);
        if (items.length) timer = setInterval(refresh, 1000);
        refresh();
      },
      click(index) {
        const element = items[index] && find(items[index].selector);
        if (!element) return;
        element.click();
        setTimeout(refresh, 150);
      },
    }),
  });

  // A constructed sheet works even where the site forbids inline styles.
  const addStyles = () => {
    if (!css?.trim() || document.adoptedStyleSheets.includes(addStyles.sheet)) return;
    addStyles.sheet ||= new CSSStyleSheet();
    addStyles.sheet.replaceSync(css);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, addStyles.sheet];
  };
  addStyles();

  let lastColor = null;
  const sendColor = () => {
    const tag = [...document.querySelectorAll('meta[name="theme-color"]')]
      .find((meta) => !meta.media || matchMedia(meta.media).matches);
    const color = tag?.content ?? '';
    if (color !== lastColor) post({ type: 'color', color: (lastColor = color) });
  };

  const ready = () => {
    addStyles();
    sendColor();
    new MutationObserver(sendColor).observe(document.head, {
      childList: true, subtree: true, attributeFilter: ['content', 'media'],
    });
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', sendColor);
    announce();
  };
  const announce = () => post({
    type: 'ready',
    capabilities: {
      usb: 'usb' in navigator,
      serial: 'serial' in navigator,
      hid: 'hid' in navigator,
      secure: window.isSecureContext,
    },
  });
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', ready, { once: true });
  else ready();
})();
