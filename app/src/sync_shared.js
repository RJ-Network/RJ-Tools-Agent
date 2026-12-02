// Used on both sides, in isolated worlds only: how an element is named, and what is never mirrored.
globalThis.rjShared = (() => {
  const CLICKABLE = 'button, a[href], summary, input[type=checkbox], input[type=radio], input[type=button], input[type=submit], input[type=reset], [role=button], [role=tab], [role=menuitem], label';
  const SECRET_WORD = /pass(wd)?\b|pwd|password|sandi|otp|kode|code|pin|cvv|cvc|card|kartu|token|secret|rahasia/i;
  const SECRET_AUTO = /current-password|new-password|one-time-code|(^|\s)cc-/i;
  const short = s => String(s || '').replace(/\s+/g, ' ').trim().slice(0, 120);
  const attr = (n, a) => n.getAttribute(a) || '';
  const labelText = n => [...(n.labels || [])].map(l => l.textContent).join(' ');
  // The editing host of a rich text box (a chat box that is not a <textarea>).
  const editable = n => !!n.isContentEditable && n.hasAttribute('contenteditable') && n.getAttribute('contenteditable') !== 'false';
  const secretField = n => {
    if (!/^(INPUT|SELECT|TEXTAREA)$/.test(n.tagName) && !editable(n)) return false;
    if (n.type === 'password' || n.type === 'file' || SECRET_AUTO.test(attr(n, 'autocomplete'))) return true;
    return SECRET_WORD.test([attr(n, 'name'), n.id, attr(n, 'aria-label'), labelText(n), attr(n, 'placeholder')].join(' '));
  };
  const credential = f => f.type === 'password' || /one-time-code|current-password|new-password|(^|\s)cc-/i.test(attr(f, 'autocomplete')) || /otp/i.test(attr(f, 'name') + ' ' + f.id);
  const secret = n => {
    if (n.tagName === 'LABEL') return !!n.control && secret(n.control);
    const label = n.closest('label');
    if (label && label.control && label.control !== n && secretField(label.control)) return true;
    const form = n.form || n.closest('form');
    return secretField(n) || (!!form && [...form.elements].some(credential));
  };
  const textual = n => n.tagName === 'TEXTAREA' || (n.tagName === 'INPUT' && /^(text|search|email|url|tel|number)$/.test(n.type)) || editable(n);
  const valueOf = n => editable(n) ? n.innerText.replace(/\u00a0/g, ' ').replace(/\n+$/, '') : n.value;
  const nameOf = n => editable(n) ? short(attr(n, 'aria-label') || attr(n, 'placeholder') || attr(n, 'data-placeholder') || n.title) : short(attr(n, 'aria-label') || (n.labels && n.labels[0] && n.labels[0].innerText) || (/^(INPUT|SELECT|TEXTAREA)$/.test(n.tagName) ? n.placeholder || (/^(button|submit|reset)$/.test(n.type) ? n.value : '') || n.name : n.innerText || n.title));
  const describe = n => {
    const form = n.form || n.closest('form');
    return { tag: n.tagName, type: attr(n, 'type').toLowerCase(), role: attr(n, 'role'), id: n.id || '', attrName: attr(n, 'name'), name: nameOf(n),
      edit: editable(n), form: form ? short(attr(form, 'aria-label') || attr(form, 'name') || 'form') : '', formId: form ? attr(form, 'id') : '', page: location.origin + location.pathname };
  };
  const captcha = () => [...document.querySelectorAll('iframe')].some(f => /recaptcha|hcaptcha\.com|challenges\.cloudflare\.com|arkoselabs|funcaptcha/i.test(f.src) && f.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && f.getBoundingClientRect().width > 1);
  return { CLICKABLE, secret, textual, valueOf, describe, captcha };
})();
