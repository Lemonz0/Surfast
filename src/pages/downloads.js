const size = (bytes) => {
  const units = ['bytes', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  for (; bytes >= 1000 && i < units.length - 1; i++) bytes /= 1000;
  return `${bytes.toLocaleString([], { maximumFractionDigits: i > 1 && bytes < 100 ? 1 : 0 })} ${units[i]}`;
};
const progress = (d) =>
  d.total ? `${size(d.received)} of ${size(d.total)}, ${size(Math.max(0, d.total - d.received))} left` : `${size(d.received)} so far`;
// What each state says, and the actions for it.
const states = {
  active: [progress, 'pause', 'cancel'],
  paused: [(d) => `Paused, ${progress(d)}`, 'resume', 'cancel'],
  stopped: [(d) => `Interrupted, ${progress(d)}`, 'resume', 'cancel'],
  done: [(d) => size(d.received), 'show', 'remove'],
  canceled: [() => 'Canceled', 'retry', 'remove'],
  // Kept apart from the failed ones: trying again would not help.
  blocked: [() => 'Blocked because it may be unsafe', 'remove'],
  failed: [() => 'Failed', 'retry', 'remove'],
  // The browser ended before it did, or another window is at it.
  unfinished: [() => 'Not finished', 'retry', 'remove'],
};
const actions = {
  pause: ['\ue769', 'Pause'],
  resume: ['\ue768', 'Resume'],
  cancel: ['\ue711', 'Cancel'],
  show: ['\ue838', 'Show in folder'],
  retry: ['\ue72c', 'Try again'],
  remove: ['\ue74d', 'Remove'],
};
const act = async (id, what) => {
  const answer = await post('/downloads', new URLSearchParams({ id, do: what }));
  $('status').textContent = answer.ok ? '' : await answer.text();
  refresh();
};

// Rows stay while only their numbers change, so that a click on them is never lost.
let rows = new Map();
render = () => {
  const old = rows;
  rows = new Map();
  for (const d of data) {
    const [, ...can] = states[d.state];
    const key = `${d.id} ${d.state} ${d.path}`;
    const file = d.path.split('\\').pop();
    const li = old.get(key) ?? el('li', {},
      el('div', { className: 'file' }, el('span', { title: d.path }, file), el('span', { className: 'quiet' }),
        el('progress', { ariaLabel: file, hidden: !can.includes('cancel') })),
      ...can
        .filter((what) => what !== 'retry' || /^https?:/.test(d.url))
        // Pause and resume take turns in the same place.
        .map((what, i) => button(...actions[what], file, `${i}${d.id}`, () => act(d.id, what))));
    const from = host(d.url);
    li.querySelector('.quiet').textContent = [from, states[d.state][0](d)].filter(Boolean).join(' · ');
    const bar = li.querySelector('progress');
    if (d.total) [bar.max, bar.value] = [d.total, d.received];
    rows.set(key, li);
  }
  if ([...rows.keys()].join() === [...old.keys()].join() && old.size) return;
  $('list').replaceChildren(rows.size
    ? el('ul', {}, ...rows.values())
    : el('p', {}, 'Files you download show up here.'));
};
render();
setInterval(() => document.hidden || refresh(), 500);
