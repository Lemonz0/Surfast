// As many as the server gives when not asked for a number.
const STEP = 200;
let limit = STEP;
wanted = () => ({ text: $('search').value.trim(), limit });

const day = (seconds) => {
  const date = new Date(seconds * 1000);
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(date).setHours(0, 0, 0, 0)) / 864e5);
  return days === 0 ? 'Today' : days === 1 ? 'Yesterday' : date.toLocaleDateString('en', { dateStyle: 'full' });
};
const time = (seconds) => new Date(seconds * 1000).toLocaleTimeString([], { timeStyle: 'short' });
const change = async (form) => {
  const answer = await post('/history', new URLSearchParams(form));
  $('status').textContent = answer.ok ? '' : await answer.text();
  await refresh();
  return answer.ok;
};

render = () => {
  const days = Map.groupBy(data, (p) => day(p.last));
  $('list').replaceChildren(...[...days].flatMap(([title, pages]) => [
    el('h2', {}, title),
    el('ul', {}, ...pages.map((p) => el('li', {},
      row(p, `${host(p.url)} · ${time(p.last)}`),
      button('\ue711', 'Remove', name(p), `remove${p.url}`, () => change({ remove: p.url }))))),
  ]));
  if (!data.length) {
    $('list').append(el('p', {}, wanted().text
      ? 'No visits match.'
      : 'Pages you visit show up here.'));
  }
  $('more').hidden = data.length < limit;
  $('clear').disabled = !data.length && !wanted().text;
};
render();

$('search').oninput = () => {
  limit = STEP;
  refresh();
};
$('more').onclick = () => {
  limit += STEP;
  refresh();
};
$('clear').onclick = () => {
  $('sheet').returnValue = '';
  $('sheet').showModal();
};
$('sheet').onclose = async () => {
  if ($('sheet').returnValue !== 'clear') return;
  if (await change({ hours: $('sheet').querySelector('select').value })) $('status').textContent = 'Cleared.';
};
