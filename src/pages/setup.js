// Shown on the first start, and from Settings. Each answer is kept at once, like on the settings page.
const root = document.documentElement;
const steps = [...document.querySelectorAll('section')];
const EASE = 'cubic-bezier(.2, .8, .2, 1)';
const calm = () => still(data.values);
const send = async (form) => {
  const answer = await post('/settings', new URLSearchParams(form));
  $('status').textContent = answer.ok ? '' : await answer.text();
  await refresh();
  render();
};

// For screen readers, as it is in view elsewhere.
const tell = (text) => $('status').replaceChildren(el('span', { className: 'spoken' }, text));

const THEMES = [['system', 'Same as Windows'], ['light', 'Light'], ['dark', 'Dark'], ['dusk', 'Dusk'], ['evergreen', 'Evergreen'],
  ['atlantic', 'Atlantic'], ['merlot', 'Burgundy'], ['sandstone', 'Sandstone'], ['sage', 'Sage']];
const radio = (name, value) => el('input', { type: 'radio', className: 'spoken', name, value });
$('themes').append(...THEMES.map(([id, title]) => {
  const tile = el('label', { className: 'tile' }, radio('theme', id));
  tile.dataset.theme = id;
  tile.insertAdjacentHTML('beforeend', `<svg viewBox="0 0 320 46" preserveAspectRatio="none" aria-hidden="true">
    <path fill="var(--far)" d="M0 12C40 12 60 26 110 26S210 6 250 6S300 14 320 14V46H0Z"/>
    <path fill="var(--mid)" d="M0 28C50 28 70 14 130 14S230 34 270 34S310 26 320 26V46H0Z"/>
    <path fill="var(--near)" d="M0 30C40 30 80 42 140 42S250 28 320 28V46H0Z"/></svg>`);
  tile.append(el('span', {}, title));
  return tile;
}));
$('engines').append(...data.engines.map(([id, title]) => el('label', { className: 'pick' }, radio('search', id), title)));
// Windows only knows a browser that was installed.
$('default').hidden = !data.installed;
for (const b of document.querySelectorAll('[data-open]')) b.onclick = () => send({ open: b.dataset.open });

// Shows the theme before the browser has changed the rest.
const paint = (theme) => {
  const tile = document.querySelector(`.tile[data-theme=${theme}]`);
  const apply = () => {
    root.dataset.theme = theme;
    root.style.colorScheme = theme === 'system' ? '' : getComputedStyle(tile).colorScheme;
  };
  if (calm()) return apply();
  const box = tile.getBoundingClientRect();
  root.style.setProperty('--x', `${box.x + box.width / 2}px`);
  root.style.setProperty('--y', `${box.y + box.height / 2}px`);
  // The next choice may end it early.
  document.startViewTransition(apply).finished.catch(() => {});
};
const fields = [...document.querySelectorAll('section [name]')];
for (const field of fields) {
  field.onchange = () => {
    if (field.name === 'theme') paint(field.value);
    send({
      set: field.name,
      value: field.type === 'checkbox'
        ? (field.checked ? field.dataset.on ?? 'on' : field.dataset.off ?? 'off')
        : field.value,
    });
  };
}
render = () => {
  document.body.classList.toggle('still', calm());
  for (const field of fields) {
    const value = data.values[field.name];
    if (field.type === 'checkbox') field.checked = value === (field.dataset.on ?? 'on');
    else if (field.type === 'radio') field.checked = value === field.value;
    else field.value = value;
  }
  for (const part of ['favorites', 'report', 'recent']) $('mini').querySelector(`.${part}`).classList.toggle('off', data.values[part] === 'off');
  $('mini').querySelector('.weather').classList.toggle('off', !data.values.place);
  showPlace();
};
render();

// One thing to bring along. `bring` asks the browser for it.
const thing = (title, about, label, bring) => {
  const says = el('small', {}, about);
  const start = el('button', { ariaLabel: `${label}: ${title}` }, label);
  const row = el('div', {}, el('span', {}, title, says), start);
  start.onclick = () => bring(async (path, form) => {
    start.disabled = true;
    const answer = await post(path, new URLSearchParams(form));
    says.textContent = await answer.text();
    start.disabled = false;
    if (!answer.ok) return;
    const done = el('span', { className: 'done' });
    done.innerHTML = '<svg width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m3.5 9.5 4 4 7-8.5"/></svg>Added';
    start.replaceWith(done);
    // The keyboard was on the button.
    $('next').focus();
    tell(says.textContent);
  });
  return row;
};
$('browsers').append(
  ...data.browsers.map((title) => thing(title, title === 'Firefox' ? 'Bookmarks and history' : 'Bookmarks', 'Import',
    (ask) => ask('/settings', { import: title }))),
  thing('Passwords', 'From a CSV file that you exported in your other browser.', 'Choose file', (ask) => {
    $('file').value = '';
    $('file').onchange = async () => ask('/passwords', { do: 'import', file: await $('file').files[0].text() });
    $('file').click();
  }));

let at = 0;
// The parts of a step come in one after the other, from where the wave goes.
const enter = (step, way) => [...step.children].forEach((part, i) => part.animate(
  [{ opacity: 0, transform: `translateX(${70 * way}px)` }, {}],
  { duration: 620, delay: 90 + 70 * i, easing: EASE, fill: 'backwards' }));
const turn = (to) => {
  const [old, now, way] = [steps[at], steps[to], Math.sign(to - at)];
  at = to;
  const last = at === steps.length - 1;
  document.body.classList.toggle('end', at === 0 || last);
  document.body.style.setProperty('--at', at / (steps.length - 1));
  $('back').hidden = at === 0;
  $('skip').hidden = last;
  $('next').textContent = at === 0 ? 'Get started' : last ? 'Start browsing' : 'Continue';
  $('status').textContent = '';
  now.hidden = now.inert = false;
  if (!way) return;
  tell(`Step ${at} of ${steps.length - 1}: ${now.querySelector('h1').textContent}`);
  now.scrollTop = 0;
  old.inert = true;
  if (calm()) return void (old.hidden = true);
  // Another step may be in view by the time it is gone.
  old.animate([{}, { opacity: 0, transform: `translateX(${-50 * way}px)` }], { duration: 200, easing: 'ease-in' })
    .onfinish = () => (old.hidden = steps[at] !== old);
  enter(now, way);
  // Leans into it.
  $('rider').animate([{ rotate: '0deg' }, { rotate: `${9 * way}deg`, offset: 0.35 }, { rotate: `${-4 * way}deg`, offset: 0.8 }, { rotate: '0deg' }],
    { duration: 1500, easing: 'ease-in-out' });
};

const leave = async () => {
  await post('/settings', new URLSearchParams({ set: 'setup', value: 'done' }));
  location.replace('/');
};
// A wave takes it all away, and leaves the color of the new tab page.
const wash = async () => {
  const rise = (part, more) => part.animate([{}, { transform: 'translateY(calc(-100vh - 60px))' }],
    { duration: 950, easing: 'cubic-bezier(.6, 0, .3, 1)', fill: 'forwards', ...more });
  document.querySelector('.sea').style.zIndex = 1;
  rise(document.querySelector('.tide'));
  await rise(document.querySelector('.beach'), { delay: 330 }).finished;
};
let searched = '';
$('next').onclick = async () => {
  // A town that was only typed is being looked for now, and has to be chosen.
  const town = $('place-name').value.trim();
  if (steps[at].contains($('place-name')) && town && town !== searched) return void (searched = town);
  if (at < steps.length - 1) return turn(at + 1);
  $('next').disabled = true;
  if (!calm()) await wash();
  leave();
};
$('back').onclick = () => turn(at - 1);
$('skip').onclick = leave;

turn(0);
if (!calm()) {
  // The water comes in with the wave on it, and then the words.
  document.querySelector('.tide').animate([{ transform: 'translateY(120px)' }, {}], { duration: 1700, easing: 'cubic-bezier(.2, 1.2, .4, 1)' });
  $('rider').animate([{ transform: 'translateX(-60vw)' }, {}], { duration: 1900, easing: 'cubic-bezier(.2, .9, .3, 1)' });
  for (const [i, part] of [...steps[0].children, document.querySelector('footer')].entries()) {
    part.animate([{ opacity: 0, transform: 'translateX(-60px)' }, {}], { duration: 900, delay: 450 + 160 * i, easing: EASE, fill: 'backwards' });
  }
}
$('next').focus();
