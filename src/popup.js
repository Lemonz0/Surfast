// Runs in the pop-up of an extension, and in its background part, which has no document. Every page is
// a window of its own for the engine, so extensions that ask for the current tab would get the pop-up.
// `page` is the window of the page in view, and `popup` that of the pop-up.
(page, popup) => {
  const tabs = globalThis.chrome?.tabs;
  if (tabs?.query) {
    // May have been here before.
    const query = tabs.query.original ?? tabs.query.bind(tabs);
    const find = async (what) => {
      // The windows of the engine are not of the type that extensions look for.
      const { currentWindow, lastFocusedWindow, windowId, windowType, ...rest } = what ?? {};
      // -2 stands for the current window.
      const here = currentWindow || lastFocusedWindow || windowId === -2 || rest.active && windowId === undefined;
      const open = !popup || (await query({ windowId: popup }).catch(() => [])).length;
      if (here && page && open) return query({ ...rest, windowId: page });
      const { windowType: _, ...same } = what ?? {};
      return query(same);
    };
    tabs.query = (what, done) => done ? void find(what).then(done) : find(what);
    tabs.query.original = query;
  }

  const post = globalThis.chrome?.webview?.postMessage.bind(chrome.webview);
  if (!post) return;
  if (location.pathname === '/manifest.json') {
    // Comes first, to wake the background part. Older extensions have one that is always awake.
    const wait = new Promise((done) => setTimeout(done, 1000));
    const wake = chrome.runtime.getManifest().background?.service_worker
      ? navigator.serviceWorker.ready.then((it) => {
        it.active.postMessage('');
        return new Promise((done) => setTimeout(done, 50));
      })
      : undefined;
    Promise.race([wake, wait]).catch(() => {}).then(async () => post(`awake\n${(await chrome.windows.getCurrent()).id}`));
    return;
  }
  // It is no tab for extensions, and some look different in one.
  const views = chrome.extension?.getViews?.bind(chrome.extension);
  if (views) {
    chrome.extension.getViews = (what) => what?.type === 'popup' ? [window]
      : what?.type === 'tab' ? views(what).filter((view) => view !== window) : views(what);
  }
  if (tabs) tabs.getCurrent = (done) => done ? void done() : Promise.resolve();

  let told;
  const tell = () => {
    const root = document.documentElement, body = document.body;
    if (!body) return;
    const style = getComputedStyle(body), side = (name) => parseFloat(style[name]) || 0;
    // What does not fit counts, and otherwise only what is there.
    const width = root.scrollWidth > innerWidth ? root.scrollWidth : body.offsetWidth + side('marginLeft') + side('marginRight');
    const height = root.scrollHeight > innerHeight ? root.scrollHeight : body.offsetHeight + side('marginTop') + side('marginBottom');
    // In pixels of the screen, as those of the page may be larger.
    const size = `size\n${Math.ceil(width * devicePixelRatio)}\n${Math.ceil(height * devicePixelRatio)}`;
    if (size === told || !height) return;
    told = size;
    post(size);
  };
  addEventListener('load', () => {
    const watch = new ResizeObserver(tell);
    watch.observe(document.documentElement);
    watch.observe(document.body);
    tell();
  });
}
