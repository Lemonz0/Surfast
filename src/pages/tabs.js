const act = async (form) => {
  await post('/tabs', new URLSearchParams(form));
  // The browser does it in its next frame.
  setTimeout(refresh, 60);
};
render = () => {
  const matches = matcher($('search').value);
  const found = data.tabs.filter((t) => matches(t.title, host(t.url)));
  $('list').replaceChildren(el('ul', {}, ...found.map((t) => {
    const detail = [t.state, host(t.url)].filter(Boolean).join(' · ');
    const open = el('button', { className: 'row', title: t.title, onclick: () => act({ select: t.id }) },
      icon(t), el('span', {}, t.title), el('span', { className: 'quiet' }, detail));
    open.dataset.key = `open${t.id}`;
    if (t.active) open.ariaCurrent = 'true';
    return el('li', {}, open, button('\ue711', 'Close', t.title, `close${t.id}`, () => act({ close: t.id })));
  })));
  if (!found.length) $('list').append(el('p', {}, 'No tabs match.'));
  $('reopen').disabled = !data.reopen;
};
render();
$('search').oninput = render;
$('reopen').onclick = () => act({ reopen: 1 });
// Tabs in the background go on loading.
setInterval(() => document.hidden || refresh(), 1000);
