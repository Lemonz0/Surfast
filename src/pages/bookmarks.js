const { url, title, folder } = $('edit').querySelector('form').elements;
let editing = '';
let dragged;

// Returns whether that worked.
const change = async (form) => {
  const answer = await post('/bookmarks', new URLSearchParams(form));
  const text = await answer.text();
  if (answer.ok) show(text);
  else if ($('edit').open) $('error').textContent = text;
  else say(text);
  return answer.ok;
};
const say = (text, ...more) => $('status').replaceChildren(text, ...more);

const open = (b) => {
  editing = b?.url ?? '';
  $('edit-title').textContent = b ? 'Edit bookmark' : 'Add bookmark';
  $('error').textContent = '';
  [title.value, url.value, folder.value] = b ? [b.title, b.url, b.folder] : ['', '', ''];
  const folders = new Set(data.bookmarks.map((b) => b.folder).filter(Boolean));
  $('folders').replaceChildren(...[...folders].map((value) => el('option', { value })));
  $('edit').showModal();
};
$('add').onclick = () => open();
$('cancel').onclick = () => $('edit').close();
$('edit').querySelector('form').onsubmit = async (event) => {
  event.preventDefault();
  const form = { url: url.value, title: title.value, folder: folder.value, old: editing };
  if (await change(form)) $('edit').close();
  else url.focus();
};

// The address of the bookmark after `b` in the whole list, or '' for the last.
const next = (b) => data.bookmarks[data.bookmarks.indexOf(b) + 1]?.url ?? '';
const remove = async (b) => {
  const undo = { ...b, before: next(b) };
  if (!(await change({ remove: b.url }))) return;
  const back = el('button', {}, 'Undo');
  back.onclick = async () => (await change(undo)) && say(`“${name(b)}” is back.`);
  say(`Removed “${name(b)}”.`, back);
  back.focus();
};
// `group` are the bookmarks of a folder in order, and `to` a place between them.
const move = (b, group, to) => {
  if (group[to] !== b)
    change({ ...b, old: b.url, folder: group[0].folder, before: group[to]?.url ?? '' });
};

const item = (b, i, group, sorted) => {
  const li = el('li', { draggable: sorted }, row(b),
    button('\ue70e', 'Move up', name(b), `up${b.url}`, () => move(b, group, i - 1), !sorted || i === 0),
    button('\ue70d', 'Move down', name(b), `down${b.url}`, () => move(b, group, i + 2), !sorted || i === group.length - 1),
    button('\ue70f', 'Edit', name(b), `edit${b.url}`, () => open(b)),
    button('\ue74d', 'Remove', name(b), `remove${b.url}`, () => remove(b)));
  const after = (event) => {
    const { top, height } = li.getBoundingClientRect();
    return event.clientY > top + height / 2;
  };
  li.ondragstart = () => (dragged = b);
  li.ondragend = () => (dragged = undefined);
  li.ondragleave = () => li.classList.remove('before', 'after');
  li.ondragover = (event) => {
    if (!dragged || dragged === b) return;
    event.preventDefault();
    li.classList.toggle('after', after(event));
    li.classList.toggle('before', !after(event));
  };
  li.ondrop = (event) => {
    event.preventDefault();
    li.ondragleave();
    if (dragged && dragged !== b) move(dragged, group, i + after(event));
  };
  return li;
};

render = () => {
  const text = $('search').value;
  const matches = matcher(text);
  const found = data.bookmarks.filter((b) => matches(b.title, b.url, b.folder));
  const folders = Map.groupBy(found, (b) => b.folder);
  // Those without a folder come first.
  const groups = [...folders].sort(([a], [b]) => !!a - !!b);
  $('list').replaceChildren(...groups.flatMap(([folder, group]) => [
    ...(folder ? [el('h2', {}, folder)] : []),
    el('ul', {}, ...group.map((b, i) => item(b, i, group, !text.trim()))),
  ]));
  if (!found.length) {
    $('list').append(el('p', {}, text.trim()
      ? 'No bookmarks match.'
      : 'No bookmarks yet. Press Ctrl+D on a page to save it.'));
  }
  $('export').disabled = !data.bookmarks.length;
};
$('search').oninput = render;

// The file format that other browsers use too.
$('import').onclick = () => $('file').click();
$('file').onchange = async () => {
  const [file] = $('file').files;
  if (!file) return;
  const page = new DOMParser().parseFromString(await file.text(), 'text/html');
  $('file').value = '';
  const form = [['import', '1']];
  for (const a of page.querySelectorAll('a[href]')) {
    const heading = a.closest('dl')?.previousElementSibling;
    const folder = heading?.tagName === 'H3' ? heading.textContent : '';
    form.push(['url', a.getAttribute('href')], ['title', a.textContent], ['folder', folder]);
  }
  const before = data.bookmarks.length;
  if (await change(form)) {
    const count = data.bookmarks.length - before;
    say(count === 1 ? 'Added 1 bookmark.' : `Added ${count} bookmarks.`);
  }
};
$('export').onclick = () => {
  const safe = (text) => text.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt()};`);
  const link = (b) => `<DT><A HREF="${safe(b.url)}">${safe(b.title)}</A>\n`;
  const lists = [...Map.groupBy(data.bookmarks, (b) => b.folder)].map(([folder, group]) => {
    const links = group.map(link).join('');
    return folder ? `<DT><H3>${safe(folder)}</H3>\n<DL><p>\n${links}</DL><p>\n` : links;
  });
  const html = `<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n${lists.join('')}</DL><p>\n`;
  const href = URL.createObjectURL(new Blob([html], { type: 'text/html' }));
  el('a', { href, download: 'bookmarks.html' }).click();
  setTimeout(() => URL.revokeObjectURL(href), 60000);
};
render();
