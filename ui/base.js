// Shared helpers. Texts live in locales/<language>.json.
const $ = (id) => document.getElementById(id);
const make = (tag, properties = {}, ...children) => {
  const element = Object.assign(document.createElement(tag), properties);
  element.append(...children);
  return element;
};
const command = (cmd, values = {}) => window.ipc.postMessage(JSON.stringify({ cmd, ...values }));

let texts = {};
const t = (key, values = {}) =>
  (texts[key] ?? key).replace(/\{(\w+)\}/g, (_, name) => values[name] ?? '');

function label(element, text) {
  element.title = text;
  element.setAttribute('aria-label', text);
}

async function loadTexts() {
  texts = await (await fetch('/texts.json')).json();
  for (const element of document.querySelectorAll('[data-text]')) {
    element.textContent = t(element.dataset.text);
  }
  for (const element of document.querySelectorAll('[data-label]')) {
    label(element, t(element.dataset.label));
  }
  for (const element of document.querySelectorAll('[data-hint]')) {
    element.placeholder = t(element.dataset.hint);
  }
}
