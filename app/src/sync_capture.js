// Runs only in the isolated world "rj-mirror". Reports trusted user events: never a coordinate, never
// anything from a secret or file control.
(() => {
  if (window.top !== window || globalThis.rjCapture) return;
  globalThis.rjCapture = true;
  const H = globalThis.rjShared;
  const send = m => { if (!H.captcha()) globalThis.rjMirrorSend(JSON.stringify(m)); };
  const plain = e => e.isTrusted && !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey;
  // An element inside a shadow root is retargeted to its host: followers match the main document only.
  const inner = e => e.composedPath()[0] === e.target ? e.target : null;
  // A field that got pasted or dropped text is not mirrored again until it is empty.
  const pasted = new WeakSet();
  addEventListener('mousedown', e => { if (plain(e) && e.button === 0) send({ kind: 'down' }); }, true);
  addEventListener('keydown', e => {
    if (plain(e) && e.key === 'Escape') send({ kind: 'escape' });
  }, true);
  addEventListener('click', e => {
    // detail 0: made by the keyboard, or a label forwarding to its control.
    if (!plain(e) || e.button !== 0 || e.detail === 0 || !inner(e)) return;
    const n = e.target.closest && e.target.closest(H.CLICKABLE);
    if (!n || H.secret(n)) return;
    send({ kind: 'click', target: H.describe(n), checked: n.type === 'checkbox' || n.type === 'radio' ? n.checked : null });
  }, true);
  addEventListener('input', e => {
    const n = e.isTrusted && inner(e);
    if (!n || !H.textual(n)) return;
    if (/Paste|Drop/.test(e.inputType || '')) pasted.add(n);
    if (n.value === '') pasted.delete(n);
    if (pasted.has(n) || H.secret(n) || n.value.length > 4000) return;
    // Sent at once: a delayed send from a follower would look like the user. The app debounces.
    send({ kind: 'fill', target: H.describe(n), value: n.value });
  }, true);
  addEventListener('change', e => {
    const n = e.isTrusted && inner(e);
    if (n && n.tagName === 'SELECT' && !n.multiple && !H.secret(n)) send({ kind: 'select', target: H.describe(n), value: n.value });
  }, true);
  // Only a real wheel makes a scroll count: the app's own scrollIntoView also fires "scroll".
  let wait = 0;
  addEventListener('wheel', e => {
    if (!plain(e)) return;
    clearTimeout(wait);
    wait = setTimeout(() => {
      const d = document.scrollingElement, room = d.scrollHeight - d.clientHeight;
      if (room > 0) send({ kind: 'scroll', percent: d.scrollTop / room });
    }, 200);
  }, { capture: true, passive: true });
})();
