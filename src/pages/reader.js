// Shows the article of a page without all else, on top of the page, which stays as it is below.
// Runs in the page, so nothing it says can be trusted. `toggle` opens or closes the reader view,
// in the `theme` of the settings.
// Returns whether it is "open" or "closed", or "none" if the page has no article.
//
// shortcut: guesses what belongs to the article from where the text is and from names, and misses
// text in shadow roots. Use Mozilla's Readability if too many sites come out wrong.
(toggle, theme) => {
  const shown = document.querySelector('rust-browser-reader');
  if (shown) {
    if (toggle) shown.shadowRoot.querySelector('dialog').close();
    return toggle ? 'closed' : 'open';
  }
  // The front page of a site is a list of articles.
  if (!document.body || location.pathname === '/' && !location.search) return 'none';

  const JUNK = /^(?!has-|with-|no-)(.*[-_])?(ads?|advert|advertisement|breadcrumbs?|comments?|cookies?|editsection|navbox|newsletter|noprint|promos?|recommended|related|respond|share|sharing|sidebar|social)$/i;
  const known = new Map();
  const junk = e => {
    if (!known.has(e)) {
      known.set(e, (e.matches('nav, footer, aside, form, dialog, [role=navigation], [role=complementary], [role=dialog]')
        || [...e.classList, e.id].some(name => JUNK.test(name)))
        && !e.matches('html, body, main, article:not(article article)') && !e.querySelector('h1, main'));
    }
    return known.get(e);
  };

  // How much text each element has, without short pieces like buttons.
  const inside = new Map();
  let total = 0, count = 0, linked = 0;
  const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    const length = texts.currentNode.data.trim().length, parent = texts.currentNode.parentElement;
    if (length < 25 || !parent.checkVisibility()) continue;
    const parents = [];
    for (let e = parent; e; e = e.parentElement) parents.push(e);
    if (parents.some(junk)) continue;
    for (const e of parents) inside.set(e, (inside.get(e) ?? 0) + length);
    if (parent.closest('a')) linked += length;
    total += length;
    count++;
  }
  if (count < 3 || total < 1000 || linked > total / 2) return 'none';
  // The smallest part that has nearly all of the text.
  const article = [...inside].filter(([, length]) => length >= total * .9).map(([e]) => e)
    .reduce((a, b) => a.contains(b) ? b : a);
  const parts = [...article.querySelectorAll('article')].map(e => inside.get(e) ?? 0);
  if (parts.length > 2 && Math.max(...parts) < total / 2) return 'none';
  if (!toggle) return 'closed';

  const text = e => e.textContent.trim().replace(/\s+/g, ' ');
  const meta = name => document.querySelector(`meta[property="${name}"], meta[name="${name}"]`)?.content.trim();
  const name = meta('og:title') || document.title;
  // The name of the site may be a heading too, but it is shorter.
  const heading = [...document.querySelectorAll('h1, h2')].filter(h => text(h) && name.includes(text(h)) && h.checkVisibility())
    .sort((a, b) => text(b).length - text(a).length)[0];

  // The introduction may be between the heading and the rest.
  let top = article;
  if (heading && heading.compareDocumentPosition(article) === Node.DOCUMENT_POSITION_FOLLOWING) {
    while (!top.contains(heading)) top = top.parentElement;
  }
  const outside = node => top !== article
    && ((heading.compareDocumentPosition(node) & 10) === Node.DOCUMENT_POSITION_PRECEDING
      || (article.compareDocumentPosition(node) & 20) === Node.DOCUMENT_POSITION_FOLLOWING);

  const make = (tag, properties, ...children) => {
    const e = Object.assign(document.createElement(tag), properties);
    e.append(...children);
    return e;
  };
  const KEEP = new Set(('p h2 h3 h4 h5 h6 ul ol li dl dt dd blockquote pre code em strong b i u s sub sup mark q cite abbr time small '
    + 'kbd samp var table caption thead tbody tfoot tr td th figure figcaption br hr del ins ruby rt rp bdi bdo details summary').split(' '));
  const DROP = new Set('script style noscript template button label input select textarea iframe object embed video audio canvas svg link meta'.split(' '));
  const address = (url, base = document.baseURI) => { try { return new URL(url, base); } catch { return null; } };
  const picture = img => {
    const lazy = img.dataset.src ?? img.dataset.lazySrc ?? img.dataset.original;
    const url = address(lazy || img.currentSrc || img.src);
    // Sites count visitors with pictures of one pixel.
    if (!url || img.naturalWidth === 1 || img.clientWidth === 1) return null;
    const copy = make('img', {src: url.href, alt: img.alt});
    if (img.clientWidth && img.clientWidth < 200) copy.width = img.clientWidth;
    else copy.className = 'large';
    return copy;
  };
  const copy = (from, to) => {
    for (const node of from.childNodes) {
      if (outside(node)) continue;
      if (node.nodeType === Node.TEXT_NODE) to.append(node.data);
      if (node.nodeType !== Node.ELEMENT_NODE || node === heading || DROP.has(node.localName) || junk(node)) continue;
      const style = getComputedStyle(node);
      if (style.display === 'none' || style.visibility === 'hidden') continue;
      const tag = node.localName;
      if (tag === 'img') { const img = picture(node); if (img) to.append(img); continue; }
      if (tag === 'math') { to.append(node.cloneNode(true)); continue; }
      const link = tag === 'a' && address(node.getAttribute('href') ?? '#');
      // A place on this page is below the reader view.
      const leaves = link && /^https?:$/.test(link.protocol) && link.href.split('#')[0] !== location.href.split('#')[0];
      const part = leaves ? make('a', {href: link.href})
        : tag === 'h1' ? make('h2')
        : KEEP.has(tag) ? make(tag)
        : /^(inline|contents)/.test(style.display) ? to : make('div');
      if (part !== to) {
        for (const a of ['colspan', 'rowspan', 'start', 'reversed', 'value', 'dir', 'lang', 'title']) {
          if (node.hasAttribute(a)) part.setAttribute(a, node.getAttribute(a));
        }
        if (tag === 'details') part.open = true;
        to.append(part);
      }
      copy(node, part);
    }
  };

  const sheet = css => { const s = new CSSStyleSheet(); s.replaceSync(css); return s; };
  const exit = make('button', {type: 'button', textContent: 'Exit reader'});
  const body = make('div', {className: 'body'});
  copy(top, body);
  for (const br of body.querySelectorAll('br + br + br')) {
    const texts = [br.previousSibling, br.previousElementSibling.previousSibling];
    if (texts.every(node => node.nodeName === 'BR' || !node.data?.trim())) br.remove();
  }
  const author = meta('author');
  const dialog = make('dialog', {ariaLabel: 'Reader view', tabIndex: -1}, make('main', {},
    make('header', {}, make('span', {}, location.hostname.replace(/^www\./, '')), exit),
    make('h1', {}, heading ? text(heading) : name),
    ...author && !/^https?:/.test(author) ? [make('p', {className: 'author'}, author)] : [],
    body));
  dialog.lang = article.closest('[lang]')?.lang ?? '';
  dialog.dir = getComputedStyle(article).direction;

  const host = document.createElement('rust-browser-reader');
  host.dataset.theme = theme;
  host.style.setProperty('display', 'contents', 'important');
  const root = host.attachShadow({mode: 'open'});
  root.adoptedStyleSheets = [sheet(`
    :host { all: initial; }
    dialog {
      --paper: light-dark(#f5f7f9, #171a1d); --ink: light-dark(#16191d, #f3f5f7); --quiet: light-dark(#565f68, #adb5bf);
      --rule: light-dark(rgb(22 25 29 / 12%), rgb(255 255 255 / 9%)); --fill: light-dark(#fff, #2c3136);
      color-scheme: light dark; position: fixed; inset: 0; box-sizing: border-box; width: 100%; height: 100%; max-width: none; max-height: none;
      margin: 0; padding: 0 24px 80px; border: 0; overflow: hidden auto; overscroll-behavior: contain; outline: 0;
      background: var(--paper); color: var(--ink); font: 18px/1.7 Georgia, Cambria, serif; overflow-wrap: break-word;
    }
    :host([data-theme=dusk]) dialog { --paper: #1d1916; --ink: #faf5ee; --quiet: #bfb3a7; --fill: #373029; scrollbar-color: #a99d92 #2a2521; }
    :host([data-theme=evergreen]) dialog { --paper: #11231d; --ink: #edf8ef; --quiet: #b1cbbb; --fill: #294438; scrollbar-color: #8faf9e #1c332b; }
    :host([data-theme=atlantic]) dialog { --paper: #102338; --ink: #edf6ff; --quiet: #afc7df; --fill: #2c4761; scrollbar-color: #91afc9 #1b334a; }
    :host([data-theme=merlot]) dialog { --paper: #2b171f; --ink: #fff0ef; --quiet: #dcbabc; --fill: #51313b; scrollbar-color: #be929c #40242d; }
    :host([data-theme=sandstone]) dialog { --paper: #f1e5d6; --ink: #32251c; --quiet: #6d5545; --fill: #fff8ef; scrollbar-color: #846854 #eadaca; }
    :host([data-theme=sage]) dialog { --paper: #deeae3; --ink: #142d25; --quiet: #435f54; --fill: #f6fcf7; scrollbar-color: #5e7b70 #d3e1da; }
    main { max-width: 660px; margin: 0 auto; }
    header { position: sticky; top: 0; display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 14px 0; background: var(--paper); z-index: 1; }
    header, .author { color: var(--quiet); font: 13px/18px "Segoe UI Variable Text", "Segoe UI", sans-serif; }
    button { flex: none; height: 33px; padding: 0 12px; border: 1px solid var(--rule); border-radius: 8px; background: var(--fill); color: var(--ink); font: inherit; }
    button:hover { background: color-mix(in srgb, var(--fill), var(--ink) 6%); }
    a:focus-visible, button:focus-visible, summary:focus-visible { outline: 2px solid AccentColor; outline-offset: 1px; }
    h1, h2, h3, h4, h5, h6 { margin: 1.6em 0 .5em; font-weight: 600; line-height: 1.3; }
    h1 { margin: 22px 0 14px; font-size: 32px; line-height: 1.25; }
    h2 { font-size: 24px; } h3 { font-size: 20px; } h4, h5, h6 { font-size: 18px; }
    .author { margin: 0 0 26px; }
    p, ul, ol, dl, pre, figure, blockquote, table { margin: 0 0 1.1em; }
    a { color: inherit; text-decoration: underline; text-decoration-color: var(--quiet); text-underline-offset: 3px; }
    img { max-width: 100%; height: auto; vertical-align: middle; }
    img.large { display: block; margin: 0 auto; border-radius: 8px; }
    figure:has(img) { margin: 1.6em 0; }
    figcaption, caption, small { color: var(--quiet); font-size: 14px; line-height: 1.5; }
    figcaption { margin-top: 8px; }
    blockquote { padding-left: 18px; border-left: 3px solid var(--rule); color: var(--quiet); }
    pre { padding: 14px 16px; border: 1px solid var(--rule); border-radius: 8px; overflow-x: auto; line-height: 1.5; overflow-wrap: normal; }
    pre, code, kbd, samp { font-family: "Cascadia Mono", Consolas, monospace; font-size: 15px; }
    table { display: block; overflow-x: auto; border-collapse: collapse; font-size: 16px; line-height: 1.5; }
    td, th { padding: 6px 10px; border: 1px solid var(--rule); text-align: start; vertical-align: top; }
    hr { margin: 2em 0; border: 0; border-top: 1px solid var(--rule); }
    mark { border-radius: 2px; }
    p:empty, div:empty, li:empty, figure:empty { display: none; }
    @media print {
      dialog { position: absolute; height: auto; padding: 0; overflow: visible; color-scheme: light; background: none; }
      header { position: static; } button { display: none; } pre, table { overflow: visible; white-space: pre-wrap; } table { white-space: normal; }
    }`)];
  root.append(dialog);

  // Two scroll bars would be next to each other, and printing would print both.
  const below = sheet('html { overflow: hidden !important; scrollbar-gutter: auto !important; } @media print { body { display: none !important; } }');
  const place = [scrollX, scrollY];
  document.adoptedStyleSheets.push(below);
  document.documentElement.append(host);
  dialog.addEventListener('close', () => {
    host.remove();
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter(s => s !== below);
    scrollTo({left: place[0], top: place[1], behavior: 'instant'});
  });
  exit.addEventListener('click', () => dialog.close());
  // The page would take these for its own.
  for (const type of ['click', 'keydown', 'keypress', 'keyup']) host.addEventListener(type, event => event.stopPropagation());
  dialog.showModal();
  // Not the button, as Space should scroll.
  dialog.focus();
  return 'open';
}
