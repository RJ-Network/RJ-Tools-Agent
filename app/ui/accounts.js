// The sidebar's account list, one row per account: grouping, the platform stack, one status and the filters.
// Plain data in, plain data out (no DOM), so tests/ui/accounts.test.mjs checks it without a browser.

/** The tabs (get_state's `accounts` entries) grouped per account, in list order. */
export function perAccount(tabs) {
  const all = new Map();
  for (const t of tabs) all.set(t.account, [...(all.get(t.account) ?? []), t]);
  return [...all.values()];
}

/** The stack has three slots: three icons, or two icons and "+N" for the rest. Tabs on screen come first. */
export function stackOf(tabs, shown, slots = 3) {
  const order = [...tabs.filter(t => shown.has(t.id)), ...tabs.filter(t => !shown.has(t.id))];
  if (order.length <= slots) return { icons: order, more: 0 };
  return { icons: order.slice(0, slots - 1), more: order.length - (slots - 1) };
}

/** One status per row, the most urgent of its tabs. Shown as a coloured dot with this text as its tooltip. */
export const STATUS = [
  ['dihentikan', 'Dihentikan'],
  ['perlu', 'Perlu Anda'],
  ['agent', 'Agent'],
  ['aktif', 'Aktif'],
  ['tersimpan', 'Tersimpan'],
  ['tidur', 'Ditidurkan'],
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

/** How a tab stands in the account's platform list. */
export const placeText = (t, shown) => (shown.has(t.id) ? 'Tampil' : t.asleep ? 'Tidur' : t.live ? 'Terbuka' : 'Tersimpan');

/** Only one account's platform list is open: opening another closes the first, the same one again closes it. */
export const toggleOpen = (open, id) => (open === id ? null : id);

/** An account is listed when it has a tab of `platform` ('' = any) and any tab matches the query (name, origin, platform). */
export function matches(tabs, query, platform) {
  const q = query.trim().toLowerCase();
  return (!platform || tabs.some(t => t.site === platform)) && (!q || tabs.some(t => `${t.label} ${t.origin ?? ''} ${t.siteName}`.toLowerCase().includes(q)));
}

/** "2 dari 42 akun" under the filters while one is set, else nothing. */
export const filterSummary = (listed, total, filtered) => (filtered ? `${listed} dari ${total} akun` : '');

/** A platform without a picture: one white letter on a solid colour, contrast with white at least 4.5:1. */
export const PALETTE = ['#7c3aed', '#2563eb', '#dc2626', '#0f766e', '#c2410c', '#be185d', '#4d7c0f', '#475569'];
export const initial = name => [...String(name).trim()][0]?.toUpperCase() ?? '?';
export function colorOf(id) {
  let n = 0;
  for (const c of String(id)) n = (n * 31 + c.codePointAt(0)) >>> 0;
  return PALETTE[n % PALETTE.length];
}
