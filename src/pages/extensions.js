// What the permissions in a manifest mean for the user. The others are listed by their name.
const MEANING = {
  tabs: 'See the addresses and titles of all tabs',
  webNavigation: 'See which pages you visit',
  history: 'Read and change the history of the page engine',
  cookies: 'Read and change cookies, which keep you signed in to its sites',
  webRequest: 'See what its sites load and send',
  webRequestBlocking: 'Block or change what its sites load',
  declarativeNetRequest: 'Block what sites load',
  declarativeNetRequestWithHostAccess: 'Block or change what its sites load',
  downloads: 'Start and manage downloads',
  clipboardRead: 'Read what you copied',
  clipboardWrite: 'Change what you copied',
  geolocation: 'Know your location',
  notifications: 'Show notifications',
  nativeMessaging: 'Talk to other programs on this PC',
  proxy: 'Change how you connect to the internet, and so see what you do there',
  privacy: 'Change privacy settings of the page engine',
  debugger: 'Read and change everything in all tabs',
  management: 'See and turn off other extensions',
  desktopCapture: 'Record the screen',
  tabCapture: 'Record what tabs show and play',
  userScripts: 'Run scripts that you add on its sites',
  activeTab: 'Read and change the page in view when you use the extension',
};
const EVERYWHERE = /^(<all_urls>|(\*|https?):\/\/\*\/.*)$/;
const isSite = (text) => text === '<all_urls>' || text.includes('://');
// Manifests are written by others, and may have anything anywhere.
const texts = (list) => (Array.isArray(list) ? list.filter((text) => typeof text === 'string') : []);
const plain = (site) => site.replace(/^[^:]*:\/\//, '').replace(/\/\*?$/, '').replace(/^\*\./, '');

const describe = (names, sites) => {
  const lines = [];
  if (sites.some((site) => EVERYWHERE.test(site))) lines.push('Read and change everything on all sites, also what you type');
  else if (sites.length) lines.push(`Read and change everything on ${[...new Set(sites.map(plain))].join(', ')}`);
  const known = names.filter((name) => Object.hasOwn(MEANING, name));
  const others = names.filter((name) => !Object.hasOwn(MEANING, name));
  lines.push(...known.map((name) => MEANING[name]));
  if (others.length) lines.push(`Other permissions: ${others.join(', ')}`);
  return lines;
};
const list = (title, lines) => [el('h3', {}, title), el('ul', {}, ...lines.map((line) => el('li', {}, line)))];
const permissions = (m) => {
  const all = texts(m.permissions), more = [...texts(m.optional_permissions), ...texts(m.optional_host_permissions)];
  const scripts = Array.isArray(m.content_scripts) ? m.content_scripts : [];
  const sites = [...all.filter(isSite), ...texts(m.host_permissions), ...scripts.flatMap((s) => texts(s?.matches))];
  const now = describe(all.filter((name) => !isSite(name)), sites);
  const later = describe(more.filter((name) => !isSite(name)), more.filter(isSite));
  return [
    ...(now.length ? list('It may', now) : [el('p', {}, 'It asks for no permissions.')]),
    ...(later.length ? list('It may ask later to', later) : []),
  ];
};
// What of the extension this browser has no place for.
const missing = (m) => [
  (m.action ?? m.browser_action) && !popup(m) && 'Its button does nothing here.',
  m.side_panel && 'Its side panel does not show here.',
  m.chrome_url_overrides && 'It cannot replace pages of the browser.',
].filter(Boolean);
const popup = (m) => (m.action ?? m.browser_action ?? m.page_action)?.default_popup;
const options = (m) => m.options_ui?.page ?? m.options_page;

const settle = async () => {
  do {
    await new Promise((done) => setTimeout(done, 200));
    await refresh();
  } while (data.busy);
};
const act = async (form) => {
  const answer = await post('/extensions', new URLSearchParams(form));
  if (!answer.ok) $('status').textContent = await answer.text();
  else await settle();
};
const open = (id, page) => post('/open', new URL(page, `chrome-extension://${id}/`).href);

// The list is there, so what takes time now is something else.
let loaded = false;
let removing;
// Which ones show what they may do.
const unfolded = new Set();
const card = (all) => {
  const { id, name, on, manifest } = all;
  const m = manifest ?? {};
  const pages = [['Open', popup(m)], ['Options', options(m)]].filter(([, page]) => typeof page === 'string');
  const about = el('span', {}, name, el('small', {}, m.version ? `Version ${m.version}` : ''));
  const row = el('div', {}, about);
  const { store, asks } = all;
  if (!store) about.append(el('small', {}, 'It is not from a store, so it is not updated.'));
  if (asks) about.append(el('small', {}, `Version ${asks} wants to do more.`));
  if (on === null && !data.busy) about.append(el('small', {}, 'It does not run, as its files have changed. Remove it and add it again.'));
  else {
    for (const line of missing(m)) about.append(el('small', {}, line));
    if (on) row.append(...pages.map(([label, page]) => el('button', { ariaLabel: `${label}: ${name}`, onclick: () => open(id, page) }, label)));
  }
  if (asks) row.append(el('button', { ariaLabel: `Review the update of ${name}`, onclick: () => act({ do: 'renew', id }) }, 'Review update'));
  const remove = el('button', {
    ariaLabel: `Remove ${name}`,
    onclick: () => {
      removing = id;
      $('which').textContent = `${name} and what it has saved on this PC. This can't be undone.`;
      $('sheet').returnValue = '';
      $('sheet').showModal();
    },
  }, 'Remove');
  row.append(remove);
  if (on !== null) {
    const toggle = el('input', { type: 'checkbox', role: 'switch', ariaLabel: `${name} is on`, checked: on, onchange: () => act({ do: toggle.checked ? 'on' : 'off', id }) });
    toggle.dataset.key = `on${id}`;
    row.append(toggle);
  }
  const details = el('details', { open: unfolded.has(id), ontoggle: () => unfolded[details.open ? 'add' : 'delete'](id) },
    el('summary', {}, 'What it may do'), ...(manifest ? permissions(m) : [el('p', {}, 'Its files can\'t be read.')]));
  return el('section', { className: 'group' }, row, details);
};

render = () => {
  for (const id of ['about', 'file', 'folder', 'updates']) $(id).hidden = data.private;
  $('private').hidden = !data.private;
  $('file').disabled = $('folder').disabled = data.busy;
  $('updates').querySelector('input').checked = data.updates;
  $('status').textContent = data.busy && loaded ? 'One moment…' : data.problem;
  if (data.private) return;
  loaded ||= !data.busy;
  $('extensions').replaceChildren(...(data.all.length ? data.all.map(card) : [el('p', { className: 'quiet' }, data.busy ? '' : 'Extensions you add show up here.')]));
  if (data.offer && !$('offer').open) {
    const { name, manifest: m } = data.offer;
    const known = data.all.some((e) => e.name === name);
    $('offer-title').textContent = known ? `Update “${name}”?` : `Add “${name}”?`;
    $('offer').querySelector('.main').textContent = known ? 'Update' : 'Add';
    $('wants').replaceChildren(...permissions(m));
    if (!(m.manifest_version >= 3)) $('wants').append(el('p', {}, 'It is made for older browsers, so parts of it may not work.'));
    $('offer').returnValue = '';
    $('offer').showModal();
  }
};
render();
if (data.busy) settle();
$('file').onclick = () => act({ do: 'file' });
$('folder').onclick = () => act({ do: 'folder' });
$('updates').querySelector('input').onchange = async (event) => {
  await post('/settings', new URLSearchParams({ set: 'extension-updates', value: event.target.checked ? 'on' : 'off' }));
  await refresh();
};
$('offer').onclose = () => act({ do: $('offer').returnValue === 'add' ? 'add' : 'cancel' });
$('sheet').onclose = () => $('sheet').returnValue === 'remove' && act({ do: 'remove', id: removing });
