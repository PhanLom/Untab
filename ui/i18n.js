// Texts live in locales/<language>.json. To translate, copy en.json and
// change the values; keys missing from a translation fall back to English.
const LANGUAGE = 'en';

const loadLocale = (language) =>
  fetch(`/locales/${language}.json`).then((r) => (r.ok ? r.json() : {})).catch(() => ({}));

const texts = Promise.all([loadLocale('en'), LANGUAGE === 'en' ? {} : loadLocale(LANGUAGE)])
  .then(([english, local]) => ({ ...english, ...local }));

async function translatePage() {
  const all = await texts;
  const t = (key, values = {}) =>
    (all[key] ?? key).replace(/\{(\w+)\}/g, (_, name) => values[name] ?? '');
  for (const element of document.querySelectorAll('[data-text]')) {
    element.textContent = t(element.dataset.text);
  }
  for (const element of document.querySelectorAll('[data-label]')) {
    element.title = t(element.dataset.label);
    element.setAttribute('aria-label', element.title);
  }
  return t;
}

const command = (cmd, values = {}) => window.ipc.postMessage(JSON.stringify({ cmd, ...values }));
