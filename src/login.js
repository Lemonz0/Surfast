// Runs before every page, but not in frames: tells the browser when a login form is used. With
// `fill`, which is a site, a name and a password, it fills them in instead.
//
// shortcut: misses login forms in frames and shadow roots, look there too when a site needs it.
(fill) => {
  // The page may have changed since.
  if (fill && location.origin !== fill[0]) return;
  const post = window.chrome?.webview?.postMessage.bind(window.chrome.webview);
  if (!post || !isSecureContext) return;
  const usable = (e) => e.checkVisibility() && !e.disabled && !e.readOnly;
  // Fields stay secret when a button of the page shows their text.
  const secrets = new WeakSet();
  const secret = (e) => {
    if (e.type === 'password') secrets.add(e);
    return secrets.has(e);
  };
  const isNew = (e) => e.autocomplete === 'new-password';
  // The field for the name that belongs to `password`, or that is asked for on its own.
  const nameField = (all, password) => {
    const names = all.filter((e) => !secret(e) && /^(text|email|tel|hidden)$/.test(e.type));
    return names.find((e) => /\busername\b/.test(e.autocomplete))
      ?? (password
        ? names.findLast((e) => usable(e) && e.compareDocumentPosition(password) & Node.DOCUMENT_POSITION_FOLLOWING)
        : names.find((e) => usable(e) && (e.type === 'email' || /\bemail\b/.test(e.autocomplete))));
  };
  const inputs = (scope) => [...scope.querySelectorAll('input')];

  if (fill) {
    const [, name, password] = fill;
    const put = (e, text) => {
      // Some pages replace the setter to notice changes, and then take this one for no change.
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, text);
      for (const type of ['input', 'change']) e.dispatchEvent(new Event(type, { bubbles: true }));
    };
    const field = inputs(document).find((e) => secret(e) && usable(e) && !isNew(e));
    const user = nameField(inputs(field?.form ?? document), field);
    if (user && usable(user) && name) put(user, name);
    if (field) put(field, password);
    (field ?? user)?.focus();
    return;
  }

  const say = (kind, fields) => post(`${kind}?${new URLSearchParams(fields)}`);
  const sent = (scope) => {
    const all = inputs(scope);
    const filled = all.filter((e) => secret(e) && e.value);
    const name = nameField(all, filled[0])?.value.trim() ?? '';
    if (filled.length) {
      // A form for a new password may ask for the old one first, and for the new one twice.
      const other = filled.find((e) => e.value !== filled[0].value);
      say('login', { name, password: (filled.find(isNew) ?? other ?? filled[0]).value });
    } else if (name) say('name', { name });
  };
  addEventListener('submit', (event) => sent(event.target), true);
  // Some pages have no form, or send it on their own.
  addEventListener('keydown', (event) => {
    if (event.isTrusted && event.key === 'Enter' && event.target.localName === 'input') sent(event.target.form ?? document);
  }, true);
  addEventListener('click', (event) => {
    const button = event.isTrusted && event.target.closest?.('button, [type=submit], [role=button]');
    if (button) sent(button.form ?? document);
  }, true);
  addEventListener('focusin', ({ target: e }) => {
    if (e.localName !== 'input' || e.value || isNew(e)) return;
    const all = inputs(e.form ?? document);
    // To sign up, a saved login is of no use.
    if (all.some(isNew)) return;
    const field = all.find((e) => secret(e) && usable(e));
    if (e === field || e === nameField(all, field) && (field || /\busername\b/.test(e.autocomplete))) say('field');
  }, true);
  addEventListener('input', (event) => event.isTrusted && (secret(event.target) || inputs(document).some(secret)) && say('typed'), true);
}
