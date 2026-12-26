const sections = [...document.querySelectorAll('section')];
const LAST = 'last-section';
const go = () => {
  const wanted = location.hash.slice(1) || localStorage.getItem(LAST);
  const at = sections.find((s) => s.id === wanted) ?? sections[0];
  if (!location.hash) history.replaceState(null, '', `#${at.id}`);
  localStorage.setItem(LAST, at.id);
  for (const s of sections) s.hidden = s !== at;
  for (const a of document.querySelectorAll('.sections a')) {
    if (a.hash === `#${at.id}`) a.setAttribute('aria-current', 'true');
    else a.removeAttribute('aria-current');
  }
  scrollTo(0, 0);
};
addEventListener('hashchange', go);
go();

$('defaults').append(...data.permissions.map(([id, title]) => el('label', {}, el('span', {}, title),
  el('select', { name: id }, new Option('Ask me', 'ask'), new Option('Block', 'block')))));
$('only-private').hidden = !data.private;
// Windows only knows a browser that was installed.
$('default').hidden = !data.installed;

const fields = [...document.querySelectorAll('.group [name]')];
const send = async (form, done = '') => {
  const answer = await post('/settings', new URLSearchParams(form));
  const text = await answer.text();
  $('status').textContent = answer.ok ? text || done : text;
  await refresh();
  // Shows what is kept, also if nothing changed.
  render();
};
const option = (value, text) => el('option', { value }, text);
document.querySelector('[name=zoom]').append(
  ...[50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200].map((z) => option(z, `${z}%`)));
document.querySelector('[name=search]').append(...data.engines.map(([id, title]) => option(id, title)));
for (const field of fields) {
  field.onchange = () => send({
    set: field.name,
    value: field.type === 'checkbox'
      ? (field.checked ? field.dataset.on ?? 'on' : field.dataset.off ?? 'off')
      : field.value,
  });
}

$('browsers').append(...data.browsers.map((title) => el('div', {},
  el('span', {}, title, el('small', {}, `Adds the bookmarks${title === 'Firefox' ? ' and history' : ''} that you do not have yet.`)),
  el('button', { ariaLabel: `Import from ${title}`, onclick: () => send({ import: title }) }, 'Import'))));
$('browsers').append(el('div', {},
  el('span', {}, 'Bookmarks from a file', el('small', {}, 'Other browsers can export them.')),
  el('a', { href: '/bookmarks' }, 'Open bookmarks')), el('div', {},
  el('span', {}, 'Passwords from a file', el('small', {}, 'Other browsers can export them as a CSV file.')),
  el('a', { href: '/passwords' }, 'Open passwords')));

$('shortcuts').append(...[
  ['New tab', 'Ctrl+T'], ['Close tab', 'Ctrl+W'], ['Reopen closed tab', 'Ctrl+Shift+T'],
  ['Next tab', 'Ctrl+Tab'], ['Previous tab', 'Ctrl+Shift+Tab'], ['Open tabs', 'Ctrl+Shift+A'],
  ['New window', 'Ctrl+N'], ['New private window', 'Ctrl+Shift+N'], ['Address', 'Ctrl+L'], ['Next part of the window', 'F6'], ['Menu', 'Alt+F'],
  ['Back', 'Alt+Left'], ['Forward', 'Alt+Right'], ['New tab page', 'Alt+Home'], ['Reload', 'Ctrl+R or F5'],
  ['Bookmark page', 'Ctrl+D'], ['Bookmarks', 'Ctrl+Shift+O'], ['History', 'Ctrl+H'], ['Downloads', 'Ctrl+J'],
  ['Find in page', 'Ctrl+F'], ['Next match', 'F3'], ['Previous match', 'Shift+F3'],
  ['Zoom in', 'Ctrl+Plus'], ['Zoom out', 'Ctrl+Minus'], ['Reset zoom', 'Ctrl+0'],
  ['Save page', 'Ctrl+S'], ['Print', 'Ctrl+P'], ['Reader view', 'F9'], ['Full screen', 'F11'], ['Developer tools', 'F12'],
].map(([what, keys]) => el('div', {}, el('dt', {}, what), el('dd', {}, keys))));

const permit = (permission, site, access) => send({ permission, site, access });
const exceptions = () => {
  const sites = Map.groupBy(data.exceptions, ([, site]) => site);
  $('exceptions').replaceChildren(...[...sites].sort().flatMap(([site, all]) => [
    el('div', {}, el('b', {}, site), el('button', {
      ariaLabel: `Reset ${site}`,
      onclick: async () => { for (const [id] of all) await permit(id, site, 'ask'); },
    }, 'Reset')),
    ...all.sort().map(([id, , access]) => {
      const title = data.permissions.find(([p]) => p === id)[1];
      const choice = el('select', { ariaLabel: `${title} for ${site}`, onchange: () => permit(id, site, choice.value) },
        new Option('Allow', 'allow'), new Option('Block', 'block'), new Option('Ask me', 'ask'));
      choice.value = access;
      return el('label', {}, el('span', {}, title), choice);
    }),
  ]));
  if (!sites.size) $('exceptions').append(el('div', {}, el('span', { className: 'quiet' }, 'None yet.')));
};

render = () => {
  exceptions();
  for (const field of fields) {
    const value = data.values[field.name];
    if (field.type === 'checkbox') field.checked = value === (field.dataset.on ?? 'on');
    // Not while it is being typed in.
    else if (field.tagName !== 'TEXTAREA' || field !== document.activeElement) field.value = value;
  }
  $('folder').textContent = data.folder;
  const place = data.values.place.split(',').slice(2).join(',');
  $('place').replaceChildren(...(place
    ? [`For ${place}, about every 15 minutes from open-meteo.com. `, el('button', { className: 'link', onclick: () => send({ set: 'place', value: '' }) }, 'Remove')]
    : ['For a place that you choose. The name you enter and the position of the place go to open-meteo.com.']));
  $('memory').textContent = `${Math.round(data.memory / 1e6)} MB`;
  $('version').textContent = data.version;
  $('update').textContent = data.update;
  $('engine').textContent = data.engine;
};
render();

// Looks for a place when Enter is pressed. The search takes a while, and the browser says 202 until it is done.
$('place-name').onchange = async ({ target }) => {
  const find = target.value;
  const places = (...found) => {
    $('places').replaceChildren(...found);
    $('places').hidden = !found.length;
  };
  if (!find.trim()) return places();
  $('status').textContent = 'Looking for places…';
  let answer;
  do {
    await new Promise((done) => setTimeout(done, 100));
    answer = await post('/settings', new URLSearchParams({ find }));
  } while (answer.status === 202 && target.value === find);
  if (target.value !== find) return;
  const { results = [] } = answer.ok ? await answer.json() : {};
  if (answer.ok) $('status').textContent = results.length ? '' : 'There is no place with this name.';
  else $('status').textContent = await answer.text();
  places(...results.map((p) => {
    const title = [p.name, p.admin1, p.country].filter(Boolean).join(', ');
    return el('button', {
      onclick: async () => {
        await send({ set: 'place', value: `${p.latitude},${p.longitude},${title}` });
        target.value = '';
        places();
        target.focus();
      },
    }, title);
  }));
};

$('pick').onclick = () => send({ pick: 'folder' });
for (const b of document.querySelectorAll('[data-open]')) b.onclick = () => send({ open: b.dataset.open });

const sheet = $('sheet').querySelector('form');
sheet.elements.sites.onchange = () => ($('signs-out').hidden = !sheet.elements.sites.checked);
$('clear').onclick = () => {
  sheet.reset();
  $('signs-out').hidden = true;
  $('sheet').returnValue = '';
  $('sheet').showModal();
};
$('sheet').onclose = () => {
  if ($('sheet').returnValue === 'clear') send(new FormData(sheet), 'Cleared.');
};
