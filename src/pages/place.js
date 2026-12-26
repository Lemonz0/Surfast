// Chooses the place of the weather, on the settings and setup pages. They have `send`, which keeps a setting.
const showPlace = () => {
  const place = data.values.place.split(',').slice(2).join(',');
  $('place').replaceChildren(...(place
    ? [`For ${place}, about every 15 minutes from open-meteo.com. `, el('button', { className: 'link', onclick: () => send({ set: 'place', value: '' }) }, 'Remove')]
    : ['For a place that you choose. The name you enter and the position of the place go to open-meteo.com.']));
};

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
