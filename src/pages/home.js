const still = () => data.settings.values.motion === 'reduce' || matchMedia('(prefers-reduced-motion: reduce)').matches;

const tick = () => {
  const now = new Date();
  const time = [now.getHours(), now.getMinutes()].map((n) => String(n).padStart(2, '0')).join(':');
  if ($('clock').textContent !== time) $('clock').textContent = time;
};
const MINUTE = 60_000;
const run = () => {
  tick();
  // Timers stand still while the PC sleeps, so look at the clock again soon after that.
  setTimeout(run, Math.min(MINUTE - (Date.now() % MINUTE), 5000));
};

// The conditions of Open-Meteo, and their icons in the folder `weather`.
const SKY = {
  0: ['Clear', 'clear'], 1: ['Mostly clear', 'clear'], 2: ['Partly cloudy', 'partly-cloudy'], 3: ['Overcast', 'overcast'],
  45: ['Fog', 'fog'], 48: ['Freezing fog', 'fog'],
  51: ['Light drizzle', 'rain'], 53: ['Drizzle', 'rain'], 55: ['Heavy drizzle', 'rain'],
  56: ['Light freezing drizzle', 'sleet'], 57: ['Freezing drizzle', 'sleet'],
  61: ['Light rain', 'rain'], 63: ['Rain', 'rain'], 65: ['Heavy rain', 'heavy-rain'],
  66: ['Light freezing rain', 'sleet'], 67: ['Freezing rain', 'sleet'],
  71: ['Light snow', 'snow'], 73: ['Snow', 'snow'], 75: ['Heavy snow', 'snow'], 77: ['Snow grains', 'snow'],
  80: ['Light showers', 'rain'], 81: ['Showers', 'rain'], 82: ['Heavy showers', 'heavy-rain'],
  85: ['Snow showers', 'snow'], 86: ['Heavy snow showers', 'snow'],
  95: ['Thunderstorm', 'thunderstorm'], 96: ['Thunderstorm with hail', 'thunderstorm'],
  97: ['Heavy thunderstorm', 'thunderstorm'], 99: ['Thunderstorm with hail', 'thunderstorm'],
};
// `null` unless all of it is there.
const read = (text) => {
  try {
    const { current } = JSON.parse(text);
    const [name, sky] = SKY[current.weather_code];
    if (!Number.isFinite(current.temperature_2m)) return null;
    const time = ['clear', 'partly-cloudy'].includes(sky) ? (current.is_day ? '-day' : '-night') : '';
    // Without the zero that is below zero.
    return { name, warm: Math.round(current.temperature_2m) || 0, sky: sky + time };
  } catch {
    return null;
  }
};
const weather = () => {
  const now = read(data.forecast);
  $('weather').hidden = !now;
  if (!now) return;
  const { name, warm, sky } = now;
  $('weather').ariaLabel = `${name}, ${warm} degrees Celsius`;
  $('weather').title = `${name}, ${warm} °C`;
  $('weather').style.setProperty('--sky', `url(/weather/${sky}.png)`);
  $('weather').lastElementChild.textContent = `${warm < 0 ? '\u2212' : ''}${Math.abs(warm)}°`;
};

let waiting = false;
const wait = async () => {
  if (waiting) return;
  waiting = true;
  while (data.loading) {
    await new Promise((done) => setTimeout(done, 500));
    await refresh().catch(() => {});
  }
  waiting = false;
};

const count = (n, one) => `${n.toLocaleString('en-US')} ${one}${n === 1 ? '' : 's'}`;
const megabytes = (bytes) => `${(bytes / 1e6).toLocaleString('en-US', { minimumFractionDigits: 1, maximumFractionDigits: 1 })} MB`;
// A date without a time is one in UTC.
const date = (day) => new Date(day).toLocaleDateString('en-US', { timeZone: 'UTC', month: 'long', day: 'numeric' });
const sum = (days, of) => days.reduce((all, day) => all + of(day), 0);

const report = () => {
  const { values } = data.settings;
  $('report').hidden = !data.report || values.report === 'off';
  if ($('report').hidden) return;
  const period = Number(values['report-days']);
  const days = data.report.days.slice(-period)
    .map(([day, ads, trackers, bytes, unsized]) => ({ day, ads, trackers, bytes, unsized, known: ads !== null }));
  const known = days.filter((d) => d.known);
  const [ads, trackers, bytes, unsized] = ['ads', 'trackers', 'bytes', 'unsized'].map((of) => sum(known, (d) => d[of]));
  const total = ads + trackers;
  const estimated = known.length && (!total || unsized < total);
  const off = values.ads === 'allow';

  $('period').firstElementChild.textContent = `Last ${period} days`;
  $('period').title = `Show the last ${period === 30 ? 7 : 30} days`;
  const sites = el('b', {}, count(data.report.sites[period], 'website'));
  $('summary').replaceChildren(...(known.length ? ['Ads and trackers were blocked on ', sites, '.'] : off ? [] : ['Nothing has been counted yet.']));
  if (off) $('summary').append(known.length ? ' ' : '', 'Blocking is off now. ', el('a', { href: '/settings#privacy' }, 'Privacy settings'));
  $('ads').textContent = known.length ? ads.toLocaleString('en-US') : 'No data';
  $('trackers').textContent = known.length ? trackers.toLocaleString('en-US') : 'No data';
  $('bytes').textContent = estimated ? megabytes(bytes) : known.length ? 'Unavailable' : 'No data';
  $('unknown').textContent = known.length && !estimated ? 'Too little was loaded yet to estimate this.' : '';

  const most = days.reduce((a, b) => ((b.bytes ?? 0) > (a.bytes ?? 0) ? b : a));
  $('bars').hidden = !estimated;
  $('bars').ariaLabel = `Estimated data saved on each of the last ${period} days, ${megabytes(bytes)} in total`
    + (most.bytes ? `, the most on ${date(most.day)} with ${megabytes(most.bytes)}` : '');
  $('bars').replaceChildren(...days.map((d, i) => {
    const requests = d.ads + d.trackers;
    const says = !d.known ? 'no data' : requests && d.unsized === requests ? 'no estimate'
      : megabytes(d.bytes) + (d.unsized ? ', incomplete' : '');
    const bar = el('span', { title: `${date(d.day)}: ${says}`, tabIndex: i === period - 1 ? 0 : -1 }, el('i', {}));
    bar.role = 'img';
    bar.ariaLabel = bar.title;
    bar.dataset.key = d.day;
    bar.firstElementChild.style.height = d.bytes ? `max(2px, ${(100 * d.bytes) / most.bytes}%)` : 0;
    return bar;
  }));

  const text = [`This covers ${date(days[0].day)} to ${date(days.at(-1).day)}, today included.`];
  if (known.length < period) text[0] += ` There is data for ${known.length} of these ${period} days. On the others the browser was not used, blocking was off, or nothing was counted yet.`;
  text.push('A blocked request is something a page asked for that the block lists stopped, counted once. One that is for an ad and a tracker counts as a tracker. Boxes that are only hidden and what the tracking protection of the page engine stops are not counted.',
    'The saved data is an estimate. Each blocked request counts as much as files of the same type that were loaded shortly before usually take, compressed. Nothing is loaded to find that out.');
  if (unsized) text[2] += ` There is an estimate for ${(total - unsized).toLocaleString('en-US')} of ${count(total, 'request')}, so the total is ${estimated ? 'incomplete' : 'unavailable'}.`;
  text.push('These numbers stay on this PC and leave out private windows. Clearing the history clears them too, by whole days.');
  $('details').replaceChildren(...text.map((t) => el('p', {}, t)), el('p', {}, el('a', { href: '/settings#privacy' }, 'Privacy settings')));
};
$('period').onclick = async () => {
  const { values } = data.settings;
  const value = values['report-days'] === '30' ? '7' : '30';
  values['report-days'] = value;
  report();
  await post('/settings', new URLSearchParams({ set: 'report-days', value }));
  refresh();
};
const expand = (open) => {
  $('details').hidden = !open;
  $('toggle').ariaExpanded = String(open);
  $('toggle').firstElementChild.textContent = open ? 'Show less' : 'Show more';
  $('toggle').lastElementChild.textContent = open ? '\ue70e' : '\ue76c';
};
$('toggle').onclick = () => expand($('details').hidden);
expand(false);
// One stop for the Tab key, and the arrow keys go through the days.
$('bars').onkeydown = (e) => {
  const bars = [...$('bars').children];
  const at = bars.indexOf(document.activeElement);
  const to = { ArrowLeft: at - 1, ArrowRight: at + 1, Home: 0, End: bars.length - 1 }[e.key];
  if (at < 0 || to === undefined || e.altKey || e.ctrlKey) return;
  e.preventDefault();
  if (!bars[to]) return;
  bars[at].tabIndex = -1;
  bars[to].tabIndex = 0;
  bars[to].focus();
};
// The engine shows a title only to the mouse.
document.addEventListener('focusin', ({ target }) => {
  $('tip').hidden = !target.title || !target.matches(':focus-visible');
  $('tip').textContent = target.title;
});
document.addEventListener('focusout', () => ($('tip').hidden = true));

let listed, reported;
render = () => {
  weather();
  wait();
  const { lists, settings: { values }, offer } = data;
  document.body.classList.toggle('still', still());
  $('offer').hidden = !offer;
  $('offer-text').textContent = offer === 1 ? '1 tab was open.' : `${offer} tabs were open.`;
  $('private').hidden = !data.private;
  // The keyboard may be on one of these, so they stay as long as they are the same.
  const numbers = JSON.stringify([data.report, values.report, values['report-days'], values.ads]);
  if (numbers !== reported) report();
  reported = numbers;
  const now = JSON.stringify([lists, values.favorites, values.recent]);
  if (now === listed) return;
  listed = now;
  const about = (page) => `${name(page)}\n${host(page.url)}`;
  const link = (page, ...children) => {
    const a = el('a', { href: page.url, title: about(page), draggable: false }, icon(page, name(page)), ...children);
    a.dataset.key = page.url;
    return a;
  };
  $('favorites').hidden = $('favorites-title').hidden = values.favorites === 'off' || data.private;
  // Without the folder, so that no site is asked for its icon.
  $('favorites').replaceChildren(...lists.bookmarks.slice(0, 6).map(({ url, title }) =>
    link({ url, title }, el('span', {}, name({ url, title })))));
  if (!lists.bookmarks.length) $('favorites').append(el('p', { className: 'quiet' }, 'Save a bookmark to add a favorite. ', el('a', { href: '/bookmarks' }, 'Open bookmarks')));
  $('recent').hidden = values.recent === 'off' || data.private;
  $('recent').querySelector('ul').replaceChildren(...lists.recent.slice(0, 3).map((p) => el('li', {},
    link(p, el('span', {}, el('b', {}, name(p)), el('span', { className: 'host' }, el('bdi', {}, host(p.url))))))));
  if (!lists.recent.length) $('recent').querySelector('ul').append(el('li', { className: 'quiet' }, 'No recent pages.'));
};
for (const [id, restore] of [['fresh', 0], ['restore', 1]]) {
  $(id).onclick = async () => {
    await post('/tabs', new URLSearchParams({ restore }));
    refresh();
  };
}
run();
document.addEventListener('visibilitychange', tick);
render();
// The browser decides when the forecast is too old. Also shows what was blocked since.
setInterval(() => document.hidden || refresh(), MINUTE);
