const SHOWN = 30000;
const DOTS = '••••••••';
// The password in view, which `data` never has.
let shown;
let removing;
const act = async (form, path = '/passwords') => {
  const answer = await post(path, new URLSearchParams(form));
  const text = await answer.text();
  $('status').textContent = answer.ok ? '' : text;
  return { status: answer.status, text };
};
const change = async (form, path) => {
  await act(form, path);
  await refresh();
  render();
};
const hide = () => {
  clearTimeout(shown?.timer);
  shown = undefined;
  render();
};
const reveal = async (id, what) => {
  hide();
  if ((await act({ id, do: what })).status !== 202) return;
  let answer;
  do {
    await new Promise((done) => setTimeout(done, 200));
    answer = await act({ id, do: 'result' });
  } while (answer.status === 202);
  if (answer.status !== 200) return;
  if (what === 'copy') $('status').textContent = 'Copied. It is left out of the clipboard history.';
  else {
    shown = { id, text: answer.text, timer: setTimeout(hide, SHOWN) };
    render();
  }
};
document.addEventListener('visibilitychange', () => document.hidden && shown && hide());

render = () => {
  const matches = matcher($('search').value);
  const logins = data.logins.filter((l) => matches(l.site, l.name));
  $('list').replaceChildren(logins.length
    ? el('ul', {}, ...logins.map((l) => {
      const open = shown?.id === l.id;
      const about = `${l.name} on ${host(l.site)}`;
      return el('li', {},
        el('div', { className: 'row' }, icon({ url: l.site }), el('span', { title: l.site }, host(l.site)), el('span', { className: 'quiet' }, l.name || 'No name')),
        el('span', { className: 'secret', ariaLabel: open ? shown.text : 'Hidden' }, open ? shown.text : DOTS),
        open ? button('\ued1a', 'Hide', about, `show${l.id}`, hide) : button('\ue7b3', 'Show', about, `show${l.id}`, () => reveal(l.id, 'show')),
        button('\ue8c8', 'Copy', about, `copy${l.id}`, () => reveal(l.id, 'copy')),
        button('\ue74d', 'Remove', about, `remove${l.id}`, () => {
          removing = l.id;
          $('which').textContent = `${about}. This can't be undone.`;
          $('sheet').returnValue = '';
          $('sheet').showModal();
        }));
    }))
    : el('p', {}, data.logins.length ? 'No passwords match.' : 'Passwords you save show up here.'));
  $('never').hidden = !data.never.length;
  $('never').querySelector('.group').replaceChildren(...data.never.map((site) => el('div', {}, el('span', {}, host(site)),
    el('button', { ariaLabel: `Offer again for ${host(site)}`, onclick: () => change({ do: 'offer', site }) }, 'Offer again'))));
  for (const field of document.querySelectorAll('[role=switch]')) field.checked = data.values[field.name] === 'on';
};
render();
$('search').oninput = () => render();
for (const field of document.querySelectorAll('[role=switch]')) {
  field.onchange = () => change({ set: field.name, value: field.checked ? 'on' : 'off' }, '/settings');
}
$('import').onclick = () => $('file').click();
$('file').onchange = async () => {
  const [file] = $('file').files;
  if (!file) return;
  const { status, text } = await act({ do: 'import', file: await file.text() });
  $('file').value = '';
  if (status !== 200) return;
  await refresh();
  $('status').textContent = text;
};
$('sheet').onclose = () => $('sheet').returnValue === 'remove' && change({ id: removing, do: 'remove' });
