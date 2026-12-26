// Runs before the pages and frames of YouTube: takes the ads out of what the player is told to play,
// skips an ad that starts anyway, and shortens the wait where an ad was due.
(() => {
  if (!/(^|\.)youtube(-nocookie|kids)?\.com$/.test(location.hostname)) return;
  const isAd = (e) => e?.command?.reelWatchEndpoint?.adClientParams?.isAd;
  // Videos that came with an ad to show first.
  const due = new Set();
  const clean = (answer) => {
    for (const part of Array.isArray(answer) ? answer : [answer]) {
      for (const x of [part, part?.playerResponse]) {
        if (!x || typeof x !== 'object') continue;
        if (x.adSlots?.length) due.add(x.videoDetails?.videoId);
        for (const ads of ['adPlacements', 'adSlots', 'playerAds']) if (ads in x) delete x[ads];
      }
      // Shorts.
      for (const x of [part, part?.reelWatchSequenceResponse]) {
        if (Array.isArray(x?.entries)) x.entries = x.entries.filter((e) => !isAd(e));
      }
    }
    return answer;
  };
  // A proxy still looks like a function of the engine to the page.
  const wrap = (object, name, change) => {
    object[name] = new Proxy(object[name], {
      apply: (f, self, args) => change(Reflect.apply(f, self, args)),
    });
  };
  wrap(JSON, 'parse', clean);
  wrap(Response.prototype, 'json', (answer) => answer.then(clean));
  // The first video is part of the page itself.
  let first;
  Object.defineProperty(window, 'ytInitialPlayerResponse', {
    configurable: true,
    enumerable: true,
    get: () => first,
    set: (answer) => { first = clean(answer); },
  });
  const skip = ({ target }) => {
    const player = target.closest?.('.ad-showing');
    // The player tells the length of the video also during an ad. If they are the same, the ad is a
    // part of the video, which must not end.
    if (player && Math.abs(target.duration - player.getDuration?.()) > 1) {
      target.currentTime = target.duration;
    }
  };
  for (const event of ['loadeddata', 'timeupdate']) addEventListener(event, skip, true);
  // The server holds back a video whose ad was due, for up to 20 seconds. If the player asks for the
  // same video again, it mostly comes without an ad, and at once.
  let tries = 0;
  const askAgain = ({ target }) => {
    const player = target.closest?.('#movie_player');
    const id = player?.getVideoData?.().video_id;
    if (!due.delete(id) || tries === 3) return;
    // The player forgets its playlist then, and gets it back from the page. A frame has no such part.
    const manager = player.getPlaylistId?.() && document.querySelector('yt-playlist-manager');
    const list = manager?.getPlaylistData?.();
    if (player.getPlaylistId?.() && !list) return;
    tries += 1;
    const start = player.getPlayerResponse?.()?.playerConfig?.playbackStartConfig?.startSeconds;
    player.loadVideoById(id, start);
    if (list) manager.setPlayerPlaybackControlData({ playlistPanelRenderer: list });
  };
  addEventListener('waiting', askAgain, true);
  addEventListener('playing', ({ target }) => {
    tries = 0;
    due.delete(target.closest?.('#movie_player')?.getVideoData?.().video_id);
  }, true);
})();
