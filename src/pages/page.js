// Shared by all pages. Titles and addresses come from sites, so they only ever
// become text and attributes, never HTML.
const $ = (id) => document.getElementById(id);
let json = $('data').textContent;
let data = JSON.parse(json);

const el = (tag, props, ...children) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...children);
  return e;
};
// Empty for the browser's own pages.
const host = (url) => (URL.canParse(url) && !url.startsWith(location.origin) ? new URL(url).host.replace(/^www\./, '') : '');
const name = (page) => page.title || host(page.url);
// Without an icon it is the first letter of `text`.
const icon = (page, text = host(page.url) || name(page)) => {
  const box = el('span', { className: 'icon', ariaHidden: 'true' });
  const letter = () => (box.textContent = (text.match(/[\p{L}\p{N}]/u)?.[0] ?? '?').toUpperCase());
  const src = '/icon?' + new URLSearchParams({ site: page.url.split('/', 3).join('/') });
  const image = el('img', { alt: '', draggable: false, src });
  image.onerror = () => {
    image.onerror = letter;
    // A bookmark, which has a folder, may never have been visited. Other pages have not asked for
    // their site to be contacted.
    if (page.folder !== undefined && host(page.url)) image.src = `https://${new URL(page.url).host}/favicon.ico`;
    else letter();
  };
  box.append(image);
  return box;
};
const row = (page, detail = host(page.url)) =>
  el('a', { className: 'row', href: page.url, draggable: false, title: page.url },
    icon(page), el('span', {}, name(page)), el('span', { className: 'quiet' }, detail));
// A button with just an icon. `key` finds it again after its list changed.
const button = (glyph, label, about, key, onclick, disabled = false) => {
  const e = el('button', { title: label, ariaLabel: `${label}: ${about}`, disabled, onclick }, el('i', {}, glyph));
  e.dataset.key = key;
  return e;
};
const matcher = (text) => {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  return (...parts) => words.every((word) => parts.join(' ').toLowerCase().includes(word));
};

const still = (values) => values.motion === 'reduce' || matchMedia('(prefers-reduced-motion: reduce)').matches;

const post = (path, body) =>
  fetch(path, { method: 'POST', headers: { 'X-Rust-Browser': '1' }, body });

const show = (text) => {
  if (text === json) return;
  json = text;
  data = JSON.parse(json);
  // The element with the keyboard is replaced by its successor.
  const key = document.activeElement?.dataset.key;
  render();
  if (key) document.querySelector(`[data-key="${CSS.escape(key)}"]`)?.focus();
};
const refresh = async () => {
  const query = new URLSearchParams(wanted());
  const answer = await fetch(`${location.pathname.replace(/\/$/, '')}/data?${query}`);
  const text = await answer.text();
  // Something else may be wanted by now.
  if (answer.ok && query.toString() === new URLSearchParams(wanted()).toString()) show(text);
};
// Each page sets how to draw `data`, and may say which part of it to get.
let render;
let wanted = () => ({});
// Another tab, window or the bar may have changed something.
addEventListener('focus', refresh);
document.addEventListener('visibilitychange', () => document.hidden || refresh());

document.querySelector(`.side a[href="${location.pathname}"]`)?.setAttribute('aria-current', 'page');
