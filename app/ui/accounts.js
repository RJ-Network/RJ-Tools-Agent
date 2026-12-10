// The sidebar's account list, one row per account: grouping, platform icons, one status and the filters.
// Plain data in, plain data out (no DOM), so tests/ui/accounts.test.mjs checks it without a browser.

/** The tabs (get_state's `accounts` entries) grouped per account, in list order. */
export function perAccount(tabs) {
  const all = new Map();
  for (const t of tabs) all.set(t.account, [...(all.get(t.account) ?? []), t]);
  return [...all.values()];
}

/** At most `max` platform icons; the rest is the "+N" chip. Tabs on screen come first, so a shown one is never hidden in "+N". */
export function iconsOf(tabs, shown, max = 3) {
  const order = [...tabs.filter(t => shown.has(t.id)), ...tabs.filter(t => !shown.has(t.id))];
  return { icons: order.slice(0, max), more: Math.max(0, order.length - max) };
}

/** One status per row, the most urgent of its tabs: stopped, needs the user, agent, active, saved, asleep. */
export const STATUS = [
  ['dihentikan', 'Dihentikan', 'bad'],
  ['perlu', 'Perlu Anda', 'warn'],
  ['agent', 'Agent', 'info'],
  ['aktif', 'Aktif', 'good'],
  ['tersimpan', 'Tersimpan', 'plain'],
  ['tidur', 'Ditidurkan', 'plain'],
];
export function tabStatus(t) {
  if (t.agent?.stopped) return 'dihentikan';
  if (t.agent?.needsUser) return 'perlu';
  if (t.agent?.busy) return 'agent';
  if (t.asleep) return 'tidur';
  return t.live ? 'aktif' : 'tersimpan';
}
export function accountStatus(tabs) {
  const keys = tabs.map(tabStatus);
  return STATUS.find(([key]) => keys.includes(key)) ?? STATUS[4];
}

/** How a tab stands in the "+N" menu. */
export const placeText = (t, shown) => (shown.has(t.id) ? 'tampil' : t.asleep ? 'ditidurkan' : t.live ? 'latar' : 'tersimpan');

/** An account is listed when it has a tab of `platform` ('' = any) and any tab matches the query (name, origin, platform). */
export function matches(tabs, query, platform) {
  const q = query.trim().toLowerCase();
  return (!platform || tabs.some(t => t.site === platform)) && (!q || tabs.some(t => `${t.label} ${t.origin ?? ''} ${t.siteName}`.toLowerCase().includes(q)));
}

/** A platform without a picture: its initials (one or two letters) and one of five colours, the same everywhere. */
export function initials(name) {
  const words = String(name).trim().split(/[\s.\-_]+/).filter(Boolean);
  const letters = words.length > 1 ? [words[0], words[1]].map(w => [...w][0]) : [...(words[0] ?? '?')].slice(0, 2);
  return letters.join('').toUpperCase() || '?';
}
export function hue(id) {
  let n = 0;
  for (const c of String(id)) n = (n * 31 + c.codePointAt(0)) >>> 0;
  return (n % 5) + 1;
}
