// In a follower: what to do for one action, or a reason to skip. Never a pixel of the leader is used:
// a click first looks for the same element by what the user can read; when that fails, it uses the same
// relative position in this page, and only if what is there is safe. Returns the point(s) to press, or {}.
(action, last) => {
  const H = globalThis.rjShared;
  if (H.captcha()) return { skip: 'captcha' };
  const t = action.target;
  // Never across sites: another site's page must not steer this one.
  try { if (new URL(action.page || (t && t.page)).origin !== location.origin) return { skip: 'situs berbeda' }; } catch { return { skip: 'situs berbeda' }; }
  // Words of buttons that cost something when pressed by mistake: never reached by position alone.
  const RISKY = /hapus|delete|remove|bayar|\bpay|beli|\bbuy|purchase|kirim|\bsend|submit|log ?out|keluar|sign ?out|konfirmasi|confirm|unsubscribe|berhenti|reset|checkout|order|pesan/i;
  const here = (fx, fy) => ({ x: fx * innerWidth, y: fy * innerHeight });
  // What a user would call pressable: a control, a link, or anything that shows the hand cursor.
  const pressable = el => !!el.closest(H.CLICKABLE + ', [tabindex], [onclick]') || getComputedStyle(el).cursor === 'pointer';
  // `t`: the leader's pressed control (null: it pressed plain content). `covered`: the control was found but hidden.
  // `loose`: right click and drag, which only need to land somewhere safe.
  const point = (fx, fy, t, covered, loose) => {
    if (typeof fx !== 'number' || typeof fy !== 'number' || !(fx >= 0 && fx < 1 && fy >= 0 && fy < 1)) return { skip: 'elemen tidak terlihat' };
    const p = here(fx, fy);
    const el = document.elementFromPoint(p.x, p.y);
    if (!el) return { skip: 'elemen tidak ditemukan' };
    if (el.tagName === 'IFRAME') return { skip: 'elemen tidak bisa dipakai' };
    const c = el.closest(H.CLICKABLE);
    if (H.secret(el) || (c && H.secret(c))) return { skip: 'kolom rahasia atau berkas' };
    const label = c ? H.describe(c).name : '';
    if (RISKY.test(label) && label !== (t && t.name)) return { skip: 'tombol berisiko' };
    if (loose) return p;
    // By position only the same kind of thing is pressed: plain content for plain content, a link for a link.
    // Another page may have something else at that spot; a mismatch is not pressed (and is not a failure for plain content).
    if (pressable(el)) {
      const d = c && H.describe(c);
      if (!t || !d || d.tag !== t.tag || d.role !== t.role || d.type !== t.type) return { skip: 'elemen berbeda jenis' };
      // A repeated button ("Like" on every post) must have the same name. Only a link or a list row may have another one
      // (a different list of chats): the leader's name is of no use there, and RISKY above still holds.
      // A row is a real link (an address on this or another site) or a list item; "#", javascript: and role=button are not.
      const row = /^(link|listitem)$/.test(d.role) || (d.tag === 'A' && !d.role && /^(https?:|\/)/.test(c.getAttribute('href') || ''));
      if (t.name && d.name !== t.name && !row) return { skip: 'elemen berbeda jenis' };
    } else if (t && !covered) return { skip: 'elemen berbeda jenis' };
    return p;
  };
  if (action.kind === 'mouse') return point(action.fx, action.fy, null, false, true);
  if (action.kind === 'drag') {
    const path = Array.isArray(action.path) ? action.path.slice(0, 40) : [];
    if (!path.length) return { skip: 'elemen tidak ditemukan' };
    const start = point(path[0].fx, path[0].fy, null, false, true);
    if (start.skip) return start;
    // Where it is dropped must be as safe as where it started.
    const drop = point(path[path.length - 1].fx, path[path.length - 1].fy, null, false, true);
    return drop.skip ? drop : { points: path.map(p => here(p.fx, p.fy)) };
  }
  if (action.kind === 'key') {
    const a = document.activeElement || document.body;
    if (H.secret(a) || a.tagName === 'IFRAME') return { skip: 'kolom rahasia atau berkas' };
    // A deletion or a typed character must not land in a text box the leader is not in.
    if (action.edit && H.textual(a)) return { skip: 'fokus berbeda' };
    // Formatting keys would change the text of a box the leader is not in.
    if ((action.mods & 6) && /^[biuek]$/i.test(action.key) && !action.leaderText && H.textual(a)) return { skip: 'fokus berbeda' };
    return {};
  }
  // Same origin and path: ids, names and form ids count too. On another path only what a user can read.
  const same = !!t && t.page === location.origin + location.pathname;
  const keys = same ? ['tag', 'type', 'role', 'id', 'attrName', 'name', 'edit', 'form', 'formId'] : ['tag', 'type', 'role', 'name', 'edit', 'form'];
  const byElement = () => {
    if (!t) return { skip: 'tanpa elemen' };
    if (!same && !t.name) return { skip: 'tanpa nama' };
    const found = [...document.getElementsByTagName(t.tag)].filter(n => { const d = H.describe(n); return keys.every(k => d[k] === t[k]); });
    const visible = n => n.checkVisibility({ opacityProperty: true, visibilityProperty: true });
    let shown = found.filter(visible);
    // A chat box is labelled by the state of its page ("Ask anything" on a new chat, "Reply to ..." in an open one), and
    // accounts sit on different chats. For typing only, a box of the same kind with another label is used: the one that
    // has the focus here (the press before it was repeated), or the only one. Enter still needs the leader's exact text.
    if (!shown.length && (action.kind === 'fill' || action.kind === 'enter')) {
      const kind = [...document.getElementsByTagName(t.tag)].filter(n => { const d = H.describe(n); return ['tag', 'type', 'role', 'edit', 'form'].every(k => d[k] === t[k]) && H.textual(n) && visible(n); });
      shown = kind.includes(document.activeElement) ? [document.activeElement] : kind.length === 1 ? kind : [];
    }
    if (shown.length !== 1) return { skip: shown.length ? 'lebih dari satu elemen cocok' : 'elemen tidak ditemukan' };
    const n = shown[0];
    if (H.secret(n)) return { skip: 'kolom rahasia atau berkas' };
    if (n.disabled || n.readOnly) return { skip: 'elemen nonaktif' };
    if (action.kind === 'enter') {
      // Enter goes only into a text box that already holds exactly the leader's text.
      if (!H.textual(n)) return { skip: 'elemen tidak bisa diketik' };
      if (typeof action.value !== 'string' || action.value === '' || H.valueOf(n) !== action.value) return { skip: 'teks berbeda' };
      n.focus();
      return document.activeElement === n ? {} : { skip: 'fokus ditolak' };
    }
    if (action.kind === 'fill' || action.kind === 'select') {
      if (H.valueOf(n) === action.value) return { done: true };
      // Never overwrite something the app did not put there.
      if (action.kind === 'fill' && H.valueOf(n) !== '' && H.valueOf(n) !== last) return { skip: 'kolom sudah berisi nilai lain' };
      if (action.kind === 'select') {
        if (n.tagName !== 'SELECT' || ![...n.options].some(o => o.value === action.value && !o.disabled)) return { skip: 'pilihan tidak ada' };
        n.value = action.value;
        n.dispatchEvent(new Event('input', { bubbles: true }));
        n.dispatchEvent(new Event('change', { bubbles: true }));
        return { done: true };
      }
      if (!H.textual(n)) return { skip: 'elemen tidak bisa diketik' };
      n.focus();
      if (n.select) n.select(); else getSelection().selectAllChildren(n);
      return document.activeElement === n ? {} : { skip: 'fokus ditolak' };
    }
    if (typeof action.checked === 'boolean' && n.checked === action.checked) return { done: true };
    n.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
    const r = n.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return { skip: 'elemen tidak terlihat' };
    const x = r.x + r.width / 2, y = r.y + r.height / 2;
    const hit = document.elementFromPoint(x, y);
    if (!hit || !(n === hit || n.contains(hit) || (n.labels && [...n.labels].some(l => l.contains(hit))))) return { skip: 'elemen tertutup' };
    return { x, y };
  };
  const out = byElement();
  // A page that differs (another chat list, a dialog on top, a name that repeats): the same relative position.
  const FALLBACK = ['lebih dari satu elemen cocok', 'elemen tidak ditemukan', 'elemen tertutup', 'tanpa nama', 'tanpa elemen', 'elemen tidak terlihat'];
  if (action.kind === 'click' && out.skip && FALLBACK.includes(out.skip) && typeof action.fx === 'number') {
    const p = point(action.fx, action.fy, t, out.skip === 'elemen tertutup', false);
    // The leader's button is not here yet and its spot holds another one (a Stop button while a reply is written):
    // nothing is pressed, and the app looks again a moment later.
    if (p.skip === 'elemen berbeda jenis' && out.skip === 'elemen tidak ditemukan') return out;
    return p.skip ? p : { ...p, by: 'position' };
  }
  return out;
}
