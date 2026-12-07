// Runs only in the isolated world "rj-mirror". Reports trusted user events. Pointer positions are fractions
// of the viewport, never pixels; typed text goes only through the value of a non-secret text box; nothing
// from a secret or file control is ever sent.
(() => {
  if (window.top !== window || globalThis.rjCapture) return;
  globalThis.rjCapture = true;
  const H = globalThis.rjShared;
  const send = m => { if (!H.captcha()) globalThis.rjMirrorSend(JSON.stringify(m)); };
  const clean = e => e.isTrusted && !e.ctrlKey && !e.altKey && !e.metaKey;
  const plain = e => clean(e) && !e.shiftKey;
  const page = () => location.origin + location.pathname;
  const pos = e => (e.detail === 0 && e.type === 'click' ? {} : { fx: e.clientX / innerWidth, fy: e.clientY / innerHeight });
  // An element inside a shadow root is retargeted to its host: it cannot be checked, so it is not mirrored.
  const inner = e => e.composedPath()[0] === e.target ? e.target : null;
  const safe = n => !!n && !H.secret(n);
  const mods = e => (e.altKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.metaKey ? 4 : 0) | (e.shiftKey ? 8 : 0);
  const clickable = n => (n.closest && n.closest(H.CLICKABLE)) || null;

  // ---- pointer: hover, press, drag, wheel
  let moveWait = 0, pendingMove = null, down = null, swallow = 0;
  const flushMove = () => {
    moveWait = 0;
    if (!pendingMove) return;
    const m = pendingMove;
    pendingMove = null;
    send(m);
    moveWait = setTimeout(flushMove, 60);
  };
  addEventListener('mousemove', e => {
    if (!e.isTrusted) return;
    if (down && e.buttons & 1) {
      const far = Math.hypot(e.clientX - down.x, e.clientY - down.y) > 5;
      if (far) down.dragging = true;
      if (down.dragging && down.path.length < 60) down.path.push({ fx: e.clientX / innerWidth, fy: e.clientY / innerHeight });
      return;
    }
    if (e.buttons) return;
    // At most one every 60 ms, but the last position always follows: a pointer that stops must stop there too.
    const m = { kind: 'move', page: page(), ...pos(e) };
    if (moveWait) { pendingMove = m; return; }
    send(m);
    moveWait = setTimeout(flushMove, 60);
  }, true);
  // A press beside an open dialog that closes it (at once, or a moment later after its animation) is sent as Escape:
  // in a follower the same spot may lie inside its dialog, or on something else.
  let watched = null, watchRound = 0;
  const DIALOGS = 'dialog,[role="dialog"],[role="menu"],[role="listbox"],[popover]';
  const closedOne = () => {
    if (!watched || watched.every(d => d.checkVisibility())) return false;
    watched = null;
    send({ kind: 'escape', page: page() });
    return true;
  };
  const watch = (round, left) => setTimeout(() => {
    if (round !== watchRound || closedOne()) return;
    if (left > 1) watch(round, left - 1);
    else watched = null;
  }, 50);
  addEventListener('mousedown', e => {
    if (!clean(e)) return;
    if (e.button === 0) {
      const n = inner(e);
      down = n && safe(n) ? { x: e.clientX, y: e.clientY, path: [{ fx: e.clientX / innerWidth, fy: e.clientY / innerHeight }], dragging: false } : null;
      if (!e.shiftKey) {
        send({ kind: 'down' });
        const open = [...document.querySelectorAll(DIALOGS)].filter(d => d.getAttribute('aria-hidden') !== 'true' && d.checkVisibility() && !d.contains(e.target));
        watched = open.length ? open : null;
        watchRound++;
        if (watched) watch(watchRound, 8);
      }
    }
  }, true);
  addEventListener('mouseup', e => {
    if (e.isTrusted && e.button === 0) closedOne();
    const d = down;
    down = null;
    if (!d || !d.dragging || e.button !== 0 || !e.isTrusted) return;
    swallow = performance.now() + 80; // the click that follows a drag is not a click of its own
    const step = Math.max(1, Math.ceil(d.path.length / 30));
    const path = d.path.filter((_, i) => i % step === 0);
    path.push({ fx: e.clientX / innerWidth, fy: e.clientY / innerHeight });
    send({ kind: 'drag', page: page(), path });
  }, true);
  addEventListener('contextmenu', e => {
    const n = e.isTrusted && inner(e);
    if (n && safe(n) && !(clickable(n) && H.secret(clickable(n)))) send({ kind: 'mouse', button: 'right', page: page(), ...pos(e) });
  }, true);
  addEventListener('auxclick', e => {
    const n = e.isTrusted && inner(e);
    if (!n) return;
    if (e.button === 3 || e.button === 4) send({ kind: 'nav', to: e.button === 3 ? 'back' : 'forward', page: page() });
    else if (e.button === 1 && safe(n)) send({ kind: 'mouse', button: 'middle', page: page(), ...pos(e) });
  }, true);
  addEventListener('click', e => {
    // detail 0: made by the keyboard (or a label forwarding to its control, which a follower finds already done).
    if (!clean(e) || e.button !== 0 || !inner(e) || performance.now() < swallow) return;
    // From the keyboard it counts only when the button itself has the focus: the click that Enter makes on a
    // form's default button is part of Enter, which the follower repeats on its own.
    if (e.detail === 0 && document.activeElement !== e.target) return;
    const n = clickable(e.target);
    if (!safe(e.target) || (n && H.secret(n))) return;
    send({ kind: 'click', page: page(), ...pos(e), detail: Math.min(3, e.detail), mods: e.shiftKey ? 8 : 0, target: n ? H.describe(n) : null,
      checked: n && (n.type === 'checkbox' || n.type === 'radio') ? n.checked : null });
  }, true);
  // The wheel moves the page or a scrollable box under the pointer: the follower gets the same wheel at the same relative point.
  // The browser hands a page only some of the wheel events of a fast stream (touchpad, smooth wheel), but it reports every
  // scroll it makes. So the scroll the leader's page really made is counted as well, and per gesture the larger of the two
  // totals is what the follower is brought to (a wheel that scrolls nothing, such as a page's own zoom, still counts).
  // A page that scrolls by itself (a reply being written) must not pass for the gesture going on: scrolls count only for
  // WHEEL_TAIL after the last real wheel. Shorter than the app's own echo window (`DRIVEN_ECHO`), so a follower's
  // repeated wheel has ended before it could be taken for the user's.
  const WHEEL_TAIL = 800;
  let wheelAt = null, seen = [0, 0], moved = [0, 0], sentSoFar = [0, 0], lastWheel = 0, lastScroll = 0, wheelWait = 0;
  const offsets = new WeakMap();
  const where = n => { const s = n === document ? document.scrollingElement : n; return s ? [s.scrollLeft || 0, s.scrollTop || 0] : [0, 0]; };
  const flushWheel = () => {
    wheelWait = 0;
    const delta = [0, 1].map(i => {
      const total = Math.abs(moved[i]) > Math.abs(seen[i]) && moved[i] * seen[i] >= 0 ? moved[i] : seen[i];
      const d = total - sentSoFar[i];
      sentSoFar[i] = total;
      return d;
    });
    if (wheelAt && (delta[0] || delta[1])) send({ kind: 'wheel', page: page(), ...wheelAt, dx: delta[0], dy: delta[1] });
    // A smooth scroll goes on for a while after the last wheel: the gesture lasts while scrolls keep coming.
    if (performance.now() - Math.max(lastWheel, lastScroll) < 400) wheelWait = setTimeout(flushWheel, 40);
    else { seen = [0, 0]; moved = [0, 0]; sentSoFar = [0, 0]; }
  };
  addEventListener('wheel', e => {
    if (!e.isTrusted || e.ctrlKey || e.metaKey) return;
    const k = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? innerHeight : 1;
    for (const n of [...e.composedPath(), document]) if ((n === document || n instanceof Element) && !offsets.has(n)) offsets.set(n, where(n));
    seen[0] += e.deltaX * k; seen[1] += e.deltaY * k;
    wheelAt = pos(e); lastWheel = performance.now();
    if (!wheelWait) wheelWait = setTimeout(flushWheel, 40);
  }, { capture: true, passive: true });
  addEventListener('scroll', e => {
    const n = e.target;
    if (n !== document && !(n instanceof Element)) return;
    const before = offsets.get(n), now = where(n);
    offsets.set(n, now);
    const t = performance.now();
    if (!e.isTrusted || !before || t - Math.max(lastWheel, lastScroll) >= 400 || t - lastWheel >= WHEEL_TAIL) return;
    moved[0] += now[0] - before[0]; moved[1] += now[1] - before[1]; lastScroll = t;
    if (!wheelWait) wheelWait = setTimeout(flushWheel, 40);
  }, true);

  // ---- keyboard
  const KEEP = /^[afgkbiue]$/i;
  const MOVE_KEYS = new Set(['Tab', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageUp', 'PageDown']);
  // On these the browser turns Space into a click, which is sent with its element: the key as well would press twice.
  const SPACE_CLICKS = 'button, summary, input[type=checkbox], input[type=radio], input[type=button], input[type=submit], input[type=reset]';
  addEventListener('keydown', e => {
    if (!e.isTrusted || e.isComposing || e.keyCode === 229) return;
    const n = inner(e);
    if (!safe(n)) return;
    const text = H.textual(n);
    const m = mods(e);
    if (e.key === 'Enter') {
      // Enter sends: one real press, with Ctrl allowed but not Shift (a new line) or Alt.
      if (!e.repeat && text && !e.shiftKey && !e.altKey) {
        const value = H.valueOf(n);
        if (value !== '') send({ kind: 'enter', page: page(), target: H.describe(n), mods: m & 6, value: value.length <= 4000 ? value : null });
      }
      return;
    }
    if (e.key === 'Escape') { if (plain(e)) send({ kind: 'escape', page: page() }); return; }
    if (e.altKey && !e.ctrlKey && !e.metaKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      send({ kind: 'nav', to: e.key === 'ArrowLeft' ? 'back' : 'forward', page: page() });
      return;
    }
    const combo = e.ctrlKey || e.metaKey;
    if (e.altKey) return;
    // The selection of a follower is not the leader's, so a key that deletes, archives, saves, prints or reloads
    // could act on another item or on the browser: never sent. Text and deletions travel as the value of a text box.
    // Sent: moving keys, Space, and a short list of harmless Ctrl/Meta keys (select all, find, formatting).
    // F-keys are browser accelerators (F5, F11, F12, F3...): never sent. Nor is Ctrl/Meta together with Shift.
    if (combo ? e.shiftKey || !(text ? e.key.toLowerCase() === 'a' : KEEP.test(e.key) || MOVE_KEYS.has(e.key)) : !(MOVE_KEYS.has(e.key) || (e.key === ' ' && !text && !n.matches(SPACE_CLICKS)))) return;
    send({ kind: 'key', page: page(), key: e.key, code: e.code, vk: e.keyCode, mods: m, edit: !combo && e.key === ' ', leaderText: text });
  }, true);

  // ---- text
  addEventListener('input', e => {
    const n = e.isTrusted && inner(e);
    if (!n || !H.textual(n)) return;
    const value = H.valueOf(n);
    if (H.secret(n) || value.length > 4000) return;
    // Sent at once: a delayed send from a follower would look like the user. The app debounces.
    send({ kind: 'fill', page: page(), target: H.describe(n), value });
  }, true);
  addEventListener('change', e => {
    const n = e.isTrusted && inner(e);
    if (n && n.tagName === 'SELECT' && !n.multiple && !H.secret(n)) send({ kind: 'select', page: page(), target: H.describe(n), value: n.value });
  }, true);
})();
