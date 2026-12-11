// What J.A.I. reads and presses in a sign-in page (src/sign_in.rs), in a world of its own that the
// page cannot see. `service` stands in front of it: email (Google), calendar (Apple), webuntis,
// itslearning, or a site's host. It reads a password on WebUntis alone, which takes nothing else.
(() => {
  if (location.protocol !== 'https:') return;
  const on = (...hosts) => hosts.some((h) => location.hostname === h || location.hostname.endsWith('.' + h));
  const tell = (said) => {
    const line = JSON.stringify({ host: location.hostname, origin: location.origin, path: location.pathname, top: window === window.top, ...said });
    const webkit = window.webkit?.messageHandlers?.jai;
    webkit ? webkit.postMessage(line) : window.jai?.(line);
  };
  const shown = (e) => !!e?.isConnected && e.getClientRects().length > 0;
  const all = (what) => [...document.querySelectorAll(what)].filter(shown);
  const words = (e) => (e.innerText || e.value || e.getAttribute('aria-label') || '').replace(/\s+/g, ' ').trim();
  const key = (label) => all('button, [role=button], a').find((e) => label.test(words(e)));
  const mail = (text) => (text || '').match(/[\w.+-]+@[\w-]+(\.[\w-]+)+/)?.[0];
  const once = {};
  const press = (label) => {
    const e = !once[label] && key(label);
    if (e) (once[label] = true), e.click();
  };
  // Names the password and has it made: one of them, however often the page comes back.
  const make = () => {
    const create = !sessionStorage.jai && key(/^(create|erstellen)$/i);
    let field, around = create;
    while (around && !shown(field)) {
      field = around.querySelector('input[type=text], input:not([type])');
      around = around.parentElement;
    }
    if (!shown(field)) return;
    if (!field.value) {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(field, 'JAI');
      for (const kind of ['input', 'change']) field.dispatchEvent(new Event(kind, { bubbles: true }));
    } else if (!create.disabled && create.getAttribute('aria-disabled') !== 'true') {
      sessionStorage.jai = 'made';
      create.click();
    }
  };

  const look = {
    email: () => {
      if (!on('accounts.google.com', 'myaccount.google.com')) return;
      const account = document.querySelector('a[aria-label*="@"], [data-email*="@"], [data-identifier*="@"]');
      const said = {
        user: mail(document.querySelector('#identifierId')?.value) || mail(account?.getAttribute('aria-label')) || mail(account?.dataset.email) || mail(account?.dataset.identifier),
        refused: location.pathname.includes('/rejected'),
      };
      if (location.pathname.includes('apppasswords')) {
        const text = document.body?.innerText || '';
        said.code = text.match(/(?:^|\n)\s*([a-z]{4}(?:[  ][a-z]{4}){3})\s*(?:\n|$)/)?.[1];
        said.off = /not available for your account/i.test(text);
        if (!said.code) make();
      }
      return said;
    },
    calendar: () => {
      if (!on('apple.com')) return;
      const said = { user: mail(document.querySelector('#account_name_text_field')?.value) };
      // (Its sign-in may lead to the account's first page instead.)
      if (on('account.apple.com') && location.pathname === '/account/manage' && !sessionStorage.jaiThere) {
        sessionStorage.jaiThere = 'yes';
        location.pathname = '/account/manage/section/security';
      }
      if (on('account.apple.com', 'appleid.apple.com') && location.pathname.startsWith('/account')) {
        said.code = (document.body?.innerText || '').match(/(?:^|\s)((?!xxxx)[a-z]{4}(?:-[a-z]{4}){3})(?:\s|$)/)?.[1];
        if (!said.code) {
          press(/^(app-specific passwords|(app|anwendungs)-?spezifische passwörter)/i);
          press(/^(generate (an )?app-specific password|(app|anwendungs)-?spezifisches passwort (generieren|erstellen))/i);
          make();
        }
      }
      return said;
    },
    webuntis: () => {
      if (!on('webuntis.com')) return;
      const pass = all('input[type=password]')[0];
      if (pass) form = [all('input').filter((e) => ['text', 'email'].includes(e.type) && e.compareDocumentPosition(pass) & 4).pop(), pass];
      // (The password may be shown as plain text meanwhile: the form is gone when both fields are.)
      const asks = !!form?.some(shown);
      if (asks) typed = form.map((e) => e?.value || '');
      gone = asks || document.readyState !== 'complete' ? 0 : gone + 1;
      return { user: typed[0], pass: typed[1], asks: gone < 4, school: new URLSearchParams(location.search).get('school') };
    },
  }[service] || (() => ({}));

  let form, typed = ['', ''], gone = 0, last;
  const check = () => {
    try {
      const said = look();
      const line = said && JSON.stringify({ ...said, at: location.pathname + location.hash });
      if (line && line !== last) (last = line), tell(said);
    } catch {}
  };
  setInterval(check, 500);
  // (As it is typed: Enter may take the form away before the next look.)
  addEventListener('input', check, true);
})();
