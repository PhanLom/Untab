const SUGGESTIONS = [
  ['YouTube', 'https://www.youtube.com/'],
  ['YouTube Music', 'https://music.youtube.com/'],
];
const SMALL_SIZES = [16, 20, 24, 32, 40, 48, 64];

let state = { apps: [] };

// ---- Icons -----------------------------------------------------------------

const loadImage = (source) => new Promise((resolve, reject) => {
  const image = new Image();
  image.onload = () => resolve(image);
  image.onerror = reject;
  image.src = source;
});

function canvas(size) {
  const element = make('canvas', { width: size, height: size });
  const context = element.getContext('2d', { willReadFrequently: true });
  context.imageSmoothingQuality = 'high';
  return [element, context];
}

function tile(context, color) {
  context.fillStyle = color;
  context.beginPath();
  context.roundRect(8, 8, 240, 240, 52);
  context.fill();
}

/** Any image as a 256 pixel canvas. */
async function iconFromImage(source) {
  const image = await loadImage(source);
  const [element, context] = canvas(256);
  const width = image.naturalWidth || 256;
  const height = image.naturalHeight || 256;
  // A bare favicon would be a blur at this size; it looks better on a tile.
  const small = Math.max(width, height) < 64 && !source.startsWith('data:image/svg');
  if (small) tile(context, '#f1efe9');
  const box = small ? 144 : 256;
  const scale = box / Math.max(width, height);
  const [w, h] = [width * scale, height * scale];
  context.drawImage(image, (256 - w) / 2, (256 - h) / 2, w, h);
  return element;
}

/** A coloured initial, for sites without a usable icon. */
function iconFromName(name) {
  const [element, context] = canvas(256);
  const hue = [...name].reduce((sum, c) => (sum * 31 + c.codePointAt(0)) % 360, 7);
  tile(context, `hsl(${hue} 45% 38%)`);
  context.fillStyle = '#fff';
  context.font = '600 136px "Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif';
  context.textAlign = 'center';
  context.textBaseline = 'middle';
  context.fillText(([...name.trim()][0] ?? '?').toUpperCase(), 128, 138);
  return element;
}

function base64(bytes) {
  let text = '';
  for (let i = 0; i < bytes.length; i += 8192) text += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return btoa(text);
}

/** The form untab.exe expects. */
function iconData(source) {
  return {
    png: source.toDataURL('image/png').split(',')[1],
    bitmaps: SMALL_SIZES.map((size) => {
      // Halving step by step keeps small sizes crisp.
      let current = source;
      while (current.width / 2 >= size * 1.01) {
        const [half, context] = canvas(current.width / 2);
        context.drawImage(current, 0, 0, half.width, half.height);
        current = half;
      }
      const [element, context] = canvas(size);
      context.drawImage(current, 0, 0, size, size);
      return { size, rgba: base64(context.getImageData(0, 0, size, size).data) };
    }),
  };
}

async function firstUsableIcon(sources) {
  for (const source of sources) {
    try { return await iconFromImage(source); } catch { /* try the next one */ }
  }
  return null;
}

// ---- Looking up sites ------------------------------------------------------

let lastTicket = 0;
const waiting = new Map();

const lookUp = (url) => new Promise((resolve) => {
  waiting.set(++lastTicket, resolve);
  command('look-up', { ticket: lastTicket, url });
});

// ---- App list --------------------------------------------------------------

let menuApp = null;

function openMenu(app, button, x, y) {
  menuApp = app;
  const menu = $('menu');
  menu.showPopover();
  menu.style.left = `${Math.min(x, innerWidth - menu.offsetWidth - 8)}px`;
  menu.style.top = `${Math.min(y, innerHeight - menu.offsetHeight - 8)}px`;
  button.setAttribute('aria-expanded', 'true');
  menu.addEventListener('toggle', () => button.setAttribute('aria-expanded', 'false'), { once: true });
  menu.querySelector('button').focus();
}

function appElement(app) {
  const image = make('img', { alt: '', src: app.hasIcon ? `/icons/${app.id}.png?${app.build}` : iconFromName(app.name).toDataURL() });
  const open = make('button', { className: `tile${app.running ? ' running' : ''}` }, image,
    make('span', { textContent: app.name }), make('span', { className: 'host', textContent: app.host }));
  open.title = app.running ? `${app.name} (${t('apps.running')})` : app.name;
  open.addEventListener('click', () => { showError(null); command('open', { id: app.id }); });

  const more = make('button', { className: 'more plain' });
  more.innerHTML = '<svg viewBox="0 0 16 16"><circle cx="3.5" cy="8" r="1.3"/><circle cx="8" cy="8" r="1.3"/><circle cx="12.5" cy="8" r="1.3"/></svg>';
  label(more, t('apps.more', { name: app.name }));
  more.setAttribute('aria-haspopup', 'menu');
  more.addEventListener('click', () => {
    const box = more.getBoundingClientRect();
    openMenu(app, more, box.left, box.bottom + 4);
  });

  const item = make('li', {}, open, more);
  item.addEventListener('contextmenu', (event) => {
    event.preventDefault();
    openMenu(app, more, event.clientX, event.clientY);
  });
  return item;
}

function showError(error) {
  $('error').hidden = !error;
  $('error').textContent = error ? t('error.failed', { error }) : '';
}

let shownApps = '';
function showState(next) {
  state = next;
  // Rebuilding on every focus change would close menus and lose the keyboard.
  const key = JSON.stringify(state.apps);
  if (key !== shownApps) {
    shownApps = key;
    $('apps').replaceChildren(...state.apps.map(appElement));
  }
  $('empty').hidden = state.apps.length > 0;
  $('language').replaceChildren(...state.languages.map(({ code, name }) =>
    make('option', { value: code, textContent: name, selected: code === state.language })));
  $('interface-reset').hidden = !state.customized;
  $('updates').checked = state.updates;
  $('aside').hidden = !state.setAside;
  showUpdate();
  $('version').textContent = t('preferences.version', state);
  adoptApps();
}

// Apps made by the first test build have no icon and no program yet.
const adopted = new Set();
async function adoptApps() {
  for (const app of state.apps.filter((app) => !app.hasIcon && !adopted.has(app.id))) {
    adopted.add(app.id);
    const { icons = [] } = await lookUp(app.url);
    const icon = await firstUsableIcon(icons) ?? iconFromName(app.name);
    command('set-icon', { id: app.id, icon: iconData(icon) });
  }
}

const menuAction = (id, action) => $(id).addEventListener('click', () => {
  $('menu').hidePopover();
  action(menuApp);
});
menuAction('menu-settings', (app) => openForm({ app }));
menuAction('menu-another', (app) => openForm({ copyOf: app }));
menuAction('menu-folder', (app) => command('open-folder', { id: app.id }));
menuAction('menu-remove', openRemove);
$('menu').addEventListener('keydown', (event) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (!step) return;
  event.preventDefault();
  const buttons = [...$('menu').querySelectorAll('button')];
  buttons.at((buttons.indexOf(document.activeElement) + step) % buttons.length).focus();
});

// ---- Add and settings ------------------------------------------------------

/** What the open form is about; replaced every time it opens. */
let form = null;

const chosen = (name) => document.querySelector(`input[name="${name}"]:checked`).value;
const choose = (name, value) => { document.querySelector(`input[name="${name}"][value="${value}"]`).checked = true; };

function showFormError(text) {
  $('form-error').hidden = !text;
  $('form-error').textContent = text ?? '';
}

function setIcon(icon) {
  form.icon = icon;
  $('icon-preview').src = icon.toDataURL();
}

/** Keeps the initial in step with the name until there is a real icon. */
function showInitial() {
  if (!form.icon && !form.app) $('icon-preview').src = iconFromName($('name').value || $('url').value || '?').toDataURL();
}

async function openForm({ app = null, copyOf = null, url = '' } = {}) {
  const source = app ?? copyOf;
  form = { app, icon: null, customIcon: false, customName: !!source, lookedUp: source?.url ?? '', looking: null, busy: false };
  const current = form;
  showFormError(null);
  $('status').textContent = '';
  $('form-title').textContent = app ? t('form.edit') : t('form.add');
  $('submit').textContent = app ? t('form.save') : t('form.create');
  $('submit').disabled = false;
  $('url').value = source?.url ?? url;
  $('name').value = app ? app.name : copyOf ? nextName(copyOf.name) : '';
  choose('close', source?.close ?? 'quit');
  choose('links', source?.links ?? 'here');
  choose('engine', source?.engine ?? 'shared');
  $('engine').hidden = !!app;
  $('desktop').checked = source?.desktop ?? true;
  $('autostart').checked = app?.autostart ?? false;
  $('form').showModal();
  (url ? $('name') : $('url')).focus();
  if (source?.hasIcon) {
    const icon = await iconFromImage(`/icons/${source.id}.png?${source.build}`).catch(() => null);
    if (icon && form === current) {
      $('icon-preview').src = icon.toDataURL();
      if (copyOf) Object.assign(form, { icon, customIcon: true });
    }
  } else {
    showInitial();
  }
  if (url) detect();
}

function nextName(name) {
  const base = name.replace(/ \d+$/, '');
  const taken = new Set(state.apps.map((app) => app.name));
  let number = 2;
  while (taken.has(`${base} ${number}`)) number += 1;
  return `${base} ${number}`;
}

const looksLikeAddress = (text) => /^(https?:\/\/)?[^\s/.]+(\.[^\s/.]+)+|^(https?:\/\/)?localhost\b/i.test(text);

function detect() {
  const url = $('url').value.trim();
  if (!looksLikeAddress(url) || url === form.lookedUp) return form.looking;
  const current = form;
  form.lookedUp = url;
  $('status').textContent = t('form.looking');
  const looking = lookUp(url).then(async (found) => {
    const icon = await firstUsableIcon(found.icons ?? []);
    if (form !== current || form.lookedUp !== url) return;
    $('status').textContent = found.reached ? '' : t('form.unreachable');
    if (!form.customName) {
      $('name').value = found.name || new URL(/:\/\//.test(url) ? url : `https://${url}`).hostname.replace(/^www\./, '');
    }
    if (!form.customIcon) {
      form.icon = null;
      if (icon) setIcon(icon); else showInitial();
    }
    form.looking = null;
  });
  form.looking = looking;
  return looking;
}

let typing = 0;
$('url').addEventListener('input', () => {
  clearTimeout(typing);
  typing = setTimeout(() => form && detect(), 700);
});
$('url').addEventListener('change', () => detect());
$('name').addEventListener('input', () => {
  form.customName = $('name').value.trim() !== '';
  showInitial();
});

$('icon').addEventListener('click', () => $('icon-file').click());
$('icon-file').addEventListener('change', async () => {
  const [file] = $('icon-file').files;
  $('icon-file').value = '';
  if (!file) return;
  const url = URL.createObjectURL(file);
  try {
    setIcon(await iconFromImage(url));
    form.customIcon = true;
    showFormError(null);
  } catch {
    showFormError(t('error.icon'));
  } finally {
    URL.revokeObjectURL(url);
  }
});

$('form').addEventListener('submit', async (event) => {
  event.preventDefault();
  const current = form;
  if (current.busy) return;
  if (!looksLikeAddress($('url').value.trim())) {
    showFormError(t('form.address.invalid'));
    $('url').focus();
    return;
  }
  showFormError(null);
  Object.assign(current, { busy: true });
  $('submit').disabled = true;
  $('submit').textContent = current.app ? t('form.saving') : t('form.creating');
  await detect();
  if (form !== current || !$('form').open) return;

  const draft = {
    url: $('url').value.trim(),
    name: $('name').value.trim() || $('url').value.trim().replace(/^https?:\/\//, '').split('/')[0],
    close: chosen('close'),
    links: chosen('links'),
    engine: chosen('engine'),
    desktop: $('desktop').checked,
    autostart: $('autostart').checked,
  };
  const icon = current.icon && iconData(current.icon);
  if (current.app) command('update', { id: current.app.id, draft, icon });
  else command('create', { draft, icon: icon ?? iconData(iconFromName(draft.name)) });
});

// ---- Remove ----------------------------------------------------------------

function openRemove(app) {
  $('remove').dataset.id = app.id;
  $('remove-title').textContent = t('remove.title', { name: app.name });
  $('remove-confirm').textContent = t('remove.confirm');
  $('remove-confirm').disabled = false;
  $('remove-error').hidden = true;
  $('remove').showModal();
}

$('remove-confirm').addEventListener('click', () => {
  $('remove-confirm').disabled = true;
  $('remove-confirm').textContent = t('remove.removing');
  command('remove', { id: $('remove').dataset.id });
});

// ---- New versions ----------------------------------------------------------

const UPDATE_BUTTONS = {
  download: ['update.page', 'open-release'],
  available: ['update.install', 'install-update'],
  ready: ['update.restart', 'restart'],
};
let updateButton = null;

function showUpdate() {
  const { update, updated, lastCheck } = state;
  $('updated').hidden = !updated || Boolean(update);
  $('updated-text').textContent = t('update.done', state);
  $('update').hidden = !update;
  if (update) {
    updateButton = UPDATE_BUTTONS[update.step];
    $('update-text').textContent = t(`update.${update.step}`, update);
    $('update-notes').hidden = !['available', 'ready'].includes(update.step);
    $('update-install').hidden = !updateButton;
    $('update-install').disabled = false;
    if (updateButton) $('update-install').textContent = t(updateButton[0]);
  }
  if ($('updates-check').disabled) return;
  const time = lastCheck && new Date(lastCheck)
    .toLocaleString(state.language, { day: 'numeric', month: 'long', hour: 'numeric', minute: '2-digit' });
  $('updates-result').textContent = [
    !update && lastCheck ? t('update.none') : '',
    time ? t('update.last', { time }) : '',
  ].filter(Boolean).join(' ');
}

for (const id of ['update-notes', 'updated-notes']) {
  $(id).addEventListener('click', () => command('open-release'));
}
$('updated-dismiss').addEventListener('click', () => command('dismiss-updated'));
$('update-install').addEventListener('click', () => {
  command(updateButton[1]);
  if (updateButton[1] === 'open-release') return;
  showError(null);
  $('update-install').disabled = true;
  if (updateButton[1] === 'install-update') $('update-install').textContent = t('update.busy');
});

$('updates-check').addEventListener('click', () => {
  $('updates-check').disabled = true;
  $('updates-result').textContent = t('update.checking');
  command('check-updates');
});

function updateChecked({ error }) {
  $('updates-check').disabled = false;
  showUpdate();
  if (error) $('updates-result').textContent = t('error.failed', { error });
  // The news is in the window behind the preferences.
  else if (state.update) $('preferences').close();
}

$('aside-open').addEventListener('click', () => command('open-set-aside'));
$('aside-dismiss').addEventListener('click', () => command('dismiss-set-aside'));

// ---- Everything else -------------------------------------------------------

function jobDone({ job, error }) {
  const text = error && t('error.failed', { error });
  if (job === 'create' || job === 'update') {
    if (!error) return $('form').close();
    if (!$('form').open) return showError(error);
    form.busy = false;
    $('submit').disabled = false;
    $('submit').textContent = form.app ? t('form.save') : t('form.create');
    showFormError(text);
  } else if (job === 'remove') {
    if (!error) return $('remove').close();
    $('remove-confirm').disabled = false;
    $('remove-confirm').textContent = t('remove.confirm');
    $('remove-error').hidden = false;
    $('remove-error').textContent = text;
  } else if (error) {
    if (job === 'install-update') showUpdate();
    showError(error);
  }
}

window.untab = {
  receive(message) {
    if (message.type === 'state') showState(message);
    else if (message.type === 'done') jobDone(message);
    else if (message.type === 'checked') updateChecked(message);
    else if (message.type === 'found') {
      waiting.get(message.ticket)?.(message);
      waiting.delete(message.ticket);
    }
  },
};

$('add').addEventListener('click', () => openForm());
$('preferences-open').addEventListener('click', () => $('preferences').showModal());
for (const button of document.querySelectorAll('[data-close]')) {
  button.addEventListener('click', () => button.closest('dialog').close());
}
$('suggestions').append(...SUGGESTIONS.map(([name, url]) => {
  const button = make('button', { textContent: name });
  button.addEventListener('click', () => openForm({ url }));
  return button;
}));
$('language').addEventListener('change', () => command('set-language', { code: $('language').value }));
$('language-add').addEventListener('click', () => command('open-languages'));
$('updates').addEventListener('change', () => command('set-updates', { on: $('updates').checked }));
$('interface-edit').addEventListener('click', () => command('customize-interface'));
$('interface-reset').addEventListener('click', () => command('reset-interface'));

loadTexts().then(() => command('ready'));
