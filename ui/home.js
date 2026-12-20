const SUGGESTIONS = [
  ['YouTube', 'https://www.youtube.com/'],
  ['YouTube Music', 'https://music.youtube.com/'],
];

const $ = (id) => document.getElementById(id);
const make = (tag, properties) => Object.assign(document.createElement(tag), properties);
let t;

function row(app) {
  const item = make('li');
  const text = make('div');
  text.append(make('strong', { textContent: app.name }), make('small', { textContent: app.url }));
  const open = make('button', { textContent: t('home.open') });
  open.setAttribute('aria-label', `${t('home.open')} ${app.name}`);
  open.addEventListener('click', () => command('open', { id: app.id }));
  item.append(text, open);
  return item;
}

window.untab = {
  receive({ apps, error, version, webview }) {
    $('apps').replaceChildren(...apps.map(row));
    $('empty').hidden = apps.length > 0;
    $('error').hidden = !error;
    $('error').textContent = error ? t('home.error', { error }) : '';
    $('version').textContent = t('home.version', { version, webview: webview ?? '?' });
    const added = new Set(apps.map((app) => app.url));
    const left = SUGGESTIONS.filter(([, url]) => !added.has(url));
    document.querySelector('.suggestions').hidden = left.length === 0;
    $('suggestions').replaceChildren(...left.map(([name, url]) => {
      const button = make('button', { type: 'button', textContent: name });
      button.addEventListener('click', () => command('create', { name, url }));
      return button;
    }));
    if (!error) $('create').reset();
  },
};

$('create').addEventListener('submit', (event) => {
  event.preventDefault();
  command('create', Object.fromEntries(new FormData(event.target)));
});

translatePage().then((translate) => { t = translate; command('ready'); });
