const $ = (id) => document.getElementById(id);
let t = (key) => key;
let title = '';
let items = [];
let values = [];
let editing = false;

function showTitle() {
  $('title').textContent = editing ? t('titlebar.editing') : title;
}

// Site icons usually inherit their colour, so give them ours. They are shown
// as images on purpose: scripts inside an SVG image never run.
function iconUrl(svg) {
  const parsed = new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement;
  if (parsed.localName !== 'svg') return null;
  const colour = getComputedStyle(document.body).color;
  parsed.setAttribute('color', colour);
  if (!parsed.hasAttribute('fill')) parsed.setAttribute('fill', colour);
  return `data:image/svg+xml,${encodeURIComponent(new XMLSerializer().serializeToString(parsed))}`;
}

function itemElement(item, value, index) {
  const element = document.createElement(item.button || editing ? 'button' : 'div');
  element.className = `item${item.button ? '' : ' info'}${value.found ? '' : ' missing'}`;
  const icon = value.icon && iconUrl(value.icon);
  if (icon) {
    element.append(Object.assign(document.createElement('img'), { src: icon, alt: '' }));
  } else {
    const label = value.text || value.label || '…';
    element.append(Object.assign(document.createElement('span'), { textContent: label }));
  }
  element.title = editing ? t('titlebar.remove')
    : value.found ? value.label || value.text : t('titlebar.missing');
  element.setAttribute('aria-label', element.title);
  if (item.button && !editing) element.disabled = !value.found || value.disabled;
  if (item.button || editing) {
    element.addEventListener('click', () => command(editing ? 'remove' : 'click', { index }));
  }
  return element;
}

function showItems() {
  $('items').replaceChildren(
    ...items.map((item, index) => itemElement(item, values[index] ?? { found: false }, index)));
}

// Only touch what changed: replacing a button between mouse down and mouse up
// would swallow the click, and a track timer changes every second.
function showValues(next) {
  next.slice(0, items.length).forEach((value, index) => {
    if (JSON.stringify(value) === JSON.stringify(values[index])) return;
    const old = $('items').children[index];
    const element = itemElement(items[index], value, index);
    const focused = old === document.activeElement;
    old.replaceWith(element);
    if (focused) element.focus();
  });
  values = next;
}

window.untab = {
  receive(message) {
    switch (message.type) {
      case 'init':
        title ||= message.name ?? 'Untab';
        for (const id of ['back', 'reload', 'edit']) $(id).hidden = message.name === null;
        showTitle();
        break;
      case 'title': title = message.title; showTitle(); break;
      case 'items': items = message.items; values = []; showItems(); break;
      case 'values': showValues(message.values); break;
      case 'editing':
        editing = message.value;
        document.body.classList.toggle('editing', editing);
        showTitle();
        showItems();
        break;
      case 'maximized':
        $('maximize').title = t(message.value ? 'titlebar.restore' : 'titlebar.maximize');
        $('maximize').setAttribute('aria-label', $('maximize').title);
        $('resize-top').hidden = message.value;
        break;
    }
  },
};

const BUTTONS = {
  back: 'back', reload: 'reload', edit: 'toggle-edit',
  minimize: 'minimize', maximize: 'toggle-maximize', close: 'close',
};
for (const [id, name] of Object.entries(BUTTONS)) $(id).addEventListener('click', () => command(name));

$('resize-top').addEventListener('mousedown', (event) => event.button === 0 && command('resize-top'));
document.addEventListener('mousedown', (event) => {
  if (event.button !== 0 || event.target.closest('button, #resize-top')) return;
  command(event.detail === 2 ? 'toggle-maximize' : 'drag');
});

translatePage().then((translate) => { t = translate; command('ready'); });
