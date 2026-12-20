const ICONS = {
  back: 'M9.5 3.5 5 8l4.5 4.5',
  forward: 'M6.5 3.5 11 8l-4.5 4.5',
  reload: 'M12.6 6A5 5 0 1 0 13 8.6M13 3v3.2H9.8',
  home: 'M3 7.5 8 3l5 4.5M4.5 6.5V13h7V6.5',
  top: 'M4 3h8M8 13V6M5 9l3-3 3 3',
};

let state = { items: [], name: 'Untab', app: false };
let title = '';
let values = [];
let selected = null;

// ---- Items -----------------------------------------------------------------

function svg(path) {
  const ns = 'http://www.w3.org/2000/svg';
  const element = document.createElementNS(ns, 'svg');
  element.setAttribute('viewBox', '0 0 16 16');
  element.append(document.createElementNS(ns, 'path'));
  element.firstChild.setAttribute('d', path);
  return element;
}

// Site icons usually inherit their colour, so give them ours. They are shown
// as images on purpose: scripts inside an SVG image never run.
function siteIcon(source) {
  const parsed = new DOMParser().parseFromString(source, 'image/svg+xml').documentElement;
  if (parsed.localName !== 'svg') return null;
  const ink = getComputedStyle(document.querySelector('header')).color;
  parsed.setAttribute('color', ink);
  if (!parsed.hasAttribute('fill')) parsed.setAttribute('fill', ink);
  const data = encodeURIComponent(new XMLSerializer().serializeToString(parsed));
  return make('img', { src: `data:image/svg+xml,${data}`, alt: '' });
}

const BUILT_IN_TEXT = {
  back: () => t('bar.back'), forward: () => t('bar.forward'), reload: () => t('bar.reload'),
  home: () => t('bar.home'), top: () => t('bar.top'),
};

/** The value of the pin at this position among all items. */
const valueAt = (index) =>
  values[state.items.slice(0, index).filter((item) => item.kind === 'site').length];

function itemElement(item, index) {
  const isSite = item.kind === 'site';
  const value = isSite ? valueAt(index) ?? { found: false } : { found: true };
  const isButton = item.kind !== 'title' && (item.button || !isSite);
  const element = make(isButton && !state.editing ? 'button' : 'div', { className: `item ${item.kind}` });
  element.dataset.index = index;

  const icon = isSite ? value.icon && siteIcon(value.icon) : ICONS[item.kind] && svg(ICONS[item.kind]);
  const text = item.name || (item.kind === 'title' ? title || state.name
    : isSite ? value.text || value.label || '…' : BUILT_IN_TEXT[item.kind]());
  const showIcon = icon && ['auto', 'icon', 'both'].includes(item.show);
  const showText = item.show !== 'hidden' && (!showIcon || item.show === 'both');
  if (showIcon) element.append(icon);
  if (showText) element.append(make('span', { textContent: text }));

  if (item.kind !== 'title') {
    label(element, value.found ? item.name || value.label || text : t('bar.missing'));
  }
  element.classList.toggle('missing', !value.found);
  element.classList.toggle('pressed', item.kind === 'top' && !!state.onTop);
  element.classList.toggle('selected', state.editing && index === selected);
  if (state.editing) {
    element.tabIndex = 0;
  } else if (isButton) {
    element.disabled = !value.found || !!value.disabled;
    element.addEventListener('click', () => command('run', { index }));
  }
  return element;
}

function showItems() {
  const focused = [...$('items').children].indexOf(document.activeElement);
  $('items').replaceChildren(...state.items.map(itemElement));
  if (focused >= 0) $('items').children[focused]?.focus();
}

// Only touch what changed: replacing a button between mouse down and mouse up
// would swallow the click, and a track timer changes every second.
function showItem(index) {
  const old = $('items').children[index];
  if (!old || old.classList.contains('dragged')) return;
  const focused = old === document.activeElement;
  const element = itemElement(state.items[index], index);
  old.replaceWith(element);
  if (focused) element.focus();
}

function showValues(next) {
  const before = values;
  values = next;
  let pin = -1;
  state.items.forEach((item, index) => {
    if (item.kind !== 'site') return;
    pin += 1;
    if (JSON.stringify(before[pin]) !== JSON.stringify(next[pin])) showItem(index);
  });
}

// ---- Colour ----------------------------------------------------------------

/** Any CSS colour as [red, green, blue], or null. */
function rgb(color) {
  if (!color || !CSS.supports('color', color)) return null;
  const context = make('canvas', { width: 1, height: 1 }).getContext('2d');
  context.fillStyle = color;
  context.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = context.getImageData(0, 0, 1, 1).data;
  return a > 127 ? [r, g, b] : null;
}

function showColor() {
  const root = document.documentElement.style;
  const color = state.app ? rgb(state.color) ?? rgb(state.siteColor) : null;
  if (color) {
    const [r, g, b] = color.map((c) => (c / 255 <= 0.04045 ? c / 3294.6 : ((c / 255 + 0.055) / 1.055) ** 2.4));
    root.setProperty('--bar', `rgb(${color.join(' ')})`);
    root.setProperty('--ink', 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.18 ? '#16171a' : '#f2f1ee');
  } else {
    root.removeProperty('--bar');
    root.removeProperty('--ink');
  }
}

// ---- Editor ----------------------------------------------------------------

const saveItems = (items) => command('set-items', { items });

function showEditor() {
  const editing = !!state.editing;
  document.body.classList.toggle('editing', editing);
  $('editor').hidden = !editing;
  if (!editing) return;

  $('built-in').replaceChildren(...Object.keys(ICONS).map((kind) => {
    const present = state.items.some((item) => item.kind === kind);
    const button = make('button', {}, svg(ICONS[kind]));
    label(button, BUILT_IN_TEXT[kind]());
    button.setAttribute('aria-pressed', present);
    button.addEventListener('click', () => {
      const titleAt = state.items.findIndex((item) => item.kind === 'title');
      selected = null;
      saveItems(present ? state.items.filter((item) => item.kind !== kind)
        : state.items.toSpliced(titleAt, 0, { kind }));
    });
    return button;
  }));

  $('match').checked = !state.color;
  $('color').disabled = !state.color;
  const shown = rgb(state.color) ?? rgb(getComputedStyle(document.querySelector('header')).backgroundColor);
  $('color').value = `#${shown.map((c) => c.toString(16).padStart(2, '0')).join('')}`;

  const item = state.items[selected];
  $('selected').hidden = !item;
  $('nothing-selected').hidden = !!item;
  if (!item) return;
  const isTitle = item.kind === 'title';
  if (document.activeElement !== $('name')) $('name').value = item.name ?? '';
  $('name').placeholder = isTitle ? title || state.name
    : item.kind === 'site' ? valueAt(selected)?.text || valueAt(selected)?.label || '' : BUILT_IN_TEXT[item.kind]();
  $('show').value = item.show ?? 'auto';
  for (const option of $('show').options) {
    option.hidden = isTitle ? !['auto', 'hidden'].includes(option.value) : option.value === 'hidden';
  }
  $('remove').hidden = isTitle;
}

function change(values) {
  if (state.items[selected]) saveItems(state.items.with(selected, { ...state.items[selected], ...values }));
}

$('done').addEventListener('click', () => command('edit', { on: false }));
$('match').addEventListener('change', () =>
  command('set-color', { color: $('match').checked ? null : $('color').value }));
$('color').addEventListener('change', () => command('set-color', { color: $('color').value }));
$('name').addEventListener('change', () => change({ name: $('name').value.trim() }));
$('show').addEventListener('change', () => change({ show: $('show').value }));
$('remove').addEventListener('click', () => {
  const items = state.items.toSpliced(selected, 1);
  selected = null;
  saveItems(items);
});
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && state.editing) command('edit', { on: false });
});

function move(from, to) {
  if (to < 0 || to >= state.items.length || from === to) return;
  const items = state.items.toSpliced(from, 1);
  items.splice(to, 0, state.items[from]);
  selected = to;
  saveItems(items);
}

$('items').addEventListener('keydown', (event) => {
  const index = Number(event.target.closest('.item')?.dataset.index);
  if (!state.editing || Number.isNaN(index)) return;
  if (event.key === 'ArrowLeft') move(index, index - 1);
  else if (event.key === 'ArrowRight') move(index, index + 1);
  else if (event.key === 'Enter' || event.key === ' ') { selected = index; showItems(); showEditor(); }
  else return;
  event.preventDefault();
});

$('items').addEventListener('pointerdown', (event) => {
  const element = event.target.closest('.item');
  if (!state.editing || event.button !== 0 || !element) return;
  const from = Number(element.dataset.index);
  const startX = event.clientX;
  $('items').setPointerCapture(event.pointerId);

  const drag = (move) => {
    if (Math.abs(move.clientX - startX) > 4) element.classList.add('dragged');
    if (!element.classList.contains('dragged')) return;
    const others = [...$('items').children].filter((other) => other !== element);
    const next = others.find((other) => {
      const box = other.getBoundingClientRect();
      return move.clientX < box.left + box.width / 2;
    });
    if (next !== element.nextElementSibling) $('items').insertBefore(element, next ?? null);
  };
  const drop = () => {
    $('items').removeEventListener('pointermove', drag);
    const dragged = element.classList.contains('dragged');
    const to = [...$('items').children].indexOf(element);
    element.classList.remove('dragged');
    if (dragged && to !== from) move(from, to);
    else { selected = from; showItems(); showEditor(); }
  };
  $('items').addEventListener('pointermove', drag);
  $('items').addEventListener('lostpointercapture', drop, { once: true });
});

// The browser would otherwise start dragging the icon as a picture.
document.addEventListener('dragstart', (event) => event.preventDefault());

// ---- Window ----------------------------------------------------------------

window.untab = {
  receive(message) {
    switch (message.type) {
      case 'state':
        state = { items: [{ kind: 'title', show: 'auto' }], ...message };
        if (message.selected != null) selected = message.selected;
        if (!state.editing) selected = null;
        if (values.length !== state.items.filter((item) => item.kind === 'site').length) values = [];
        $('edit').hidden = !state.app;
        showColor();
        showItems();
        showEditor();
        break;
      case 'title':
        title = message.title;
        showItem(state.items.findIndex((item) => item.kind === 'title'));
        break;
      case 'values': showValues(message.values); break;
      case 'site-color':
        state.siteColor = message.color;
        showColor();
        showItems();
        showEditor();
        break;
      case 'maximized':
        label($('maximize'), message.value ? t('bar.restore') : t('bar.maximize'));
        $('resize-top').hidden = message.value;
        break;
    }
  },
};

$('edit').addEventListener('click', () => command('edit', { on: !state.editing }));
$('minimize').addEventListener('click', () => command('minimize'));
$('maximize').addEventListener('click', () => command('toggle-maximize'));
$('close').addEventListener('click', () => command('close'));

$('resize-top').addEventListener('mousedown', (event) => event.button === 0 && command('resize-top'));
document.querySelector('header').addEventListener('mousedown', (event) => {
  if (event.button !== 0 || event.target.closest('button') || (state.editing && event.target.closest('.item'))) return;
  command(event.detail === 2 ? 'toggle-maximize' : 'drag');
});
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', showItems);

loadTexts().then(() => command('ready'));
