// In a follower: exactly one visible, active, matching and non-secret element, or a reason to skip.
// The click point comes from this element; nothing of the leader's layout is used.
(action, last) => {
  const H = globalThis.rjShared;
  if (H.captcha()) return { skip: 'captcha' };
  const t = action.target;
  // Never across sites: nothing holds a risky action for confirmation, so another site's page must not steer it.
  try { if (new URL(t.page).origin !== location.origin) return { skip: 'situs berbeda' }; } catch { return { skip: 'situs berbeda' }; }
  // Same origin and path: ids, names and form ids count too. On another path only what a user can read.
  const same = t.page === location.origin + location.pathname;
  const keys = same ? ['tag', 'type', 'role', 'id', 'attrName', 'name', 'form', 'formId'] : ['tag', 'type', 'role', 'name', 'form'];
  if (!same && !t.name) return { skip: 'tanpa nama' };
  const found = [...document.getElementsByTagName(t.tag)].filter(n => { const d = H.describe(n); return keys.every(k => d[k] === t[k]); });
  const shown = found.filter(n => n.checkVisibility({ opacityProperty: true, visibilityProperty: true }));
  if (shown.length !== 1) return { skip: shown.length ? 'lebih dari satu elemen cocok' : 'elemen tidak ditemukan' };
  const n = shown[0];
  if (H.secret(n)) return { skip: 'kolom rahasia atau berkas' };
  if (n.disabled || n.readOnly) return { skip: 'elemen nonaktif' };
  if (action.kind === 'fill' || action.kind === 'select') {
    if (n.value === action.value) return { done: true };
    // Never overwrite something the app did not put there.
    if (action.kind === 'fill' && n.value !== '' && n.value !== last) return { skip: 'kolom sudah berisi nilai lain' };
    if (action.kind === 'select') {
      if (n.tagName !== 'SELECT' || ![...n.options].some(o => o.value === action.value && !o.disabled)) return { skip: 'pilihan tidak ada' };
      n.value = action.value;
      n.dispatchEvent(new Event('input', { bubbles: true }));
      n.dispatchEvent(new Event('change', { bubbles: true }));
      return { done: true };
    }
    if (!H.textual(n)) return { skip: 'elemen tidak bisa diketik' };
    n.focus();
    n.select();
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
}
