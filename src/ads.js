// Runs in a page before it shows: applies the style rules that hide ads. With `watch` it also tells
// the browser which classes and ids the page uses, as most rules are about these and there are too
// many to try them all. The browser then runs this again with the rules that match.
//
// shortcut: leaves ads in frames and shadow roots that come from the site itself, look there too when
// that is common.
(css, watch) => {
  if (css) {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  }
  if (!watch) return;
  const post = window.chrome.webview.postMessage.bind(window.chrome.webview);
  const known = new Set();
  let found = [], timer;
  const tell = () => {
    post(`seen\n${found.join('\n')}`);
    found = [];
    timer = undefined;
  };
  const note = (name) => {
    if (known.has(name) || /\s/.test(name)) return;
    known.add(name);
    found.push(name);
    timer ??= setTimeout(tell, 50);
  };
  const look = (e) => {
    const id = e.getAttribute('id');
    if (id) note(`#${id}`);
    for (const name of e.classList) note(`.${name}`);
  };
  new MutationObserver((changes) => {
    for (const { type, target, addedNodes } of changes) {
      if (type === 'attributes') look(target);
      for (const e of addedNodes) {
        if (e.nodeType !== Node.ELEMENT_NODE) continue;
        look(e);
        e.querySelectorAll('[id], [class]').forEach(look);
      }
    }
  }).observe(document, { subtree: true, childList: true, attributeFilter: ['id', 'class'] });
  document.querySelectorAll('[id], [class]').forEach(look);
}
