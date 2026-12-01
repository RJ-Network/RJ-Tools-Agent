// Panel controller, ported from the old app.js. React draws from `ui`; this module owns everything that has
// to stay in step with the native web panels: freezing to still pictures, placement, glides and drags.
import * as G from '../../ui/grid.js';
import { shake } from './demo/motion';

export { G };

export const ui = {
  state: null,
  grid: null,        // what the grid currently shows; replaced only by renderGrid()
  gutters: [],       // left offset of every column border
  frozen: false,     // true while native panels are hidden behind still pictures
  stills: {},        // account id -> data URL
  tooSmall: new Set(),
  tab: 'accounts',
  openRow: null,
  category: 'all',   // the sidebar filter: 'all', 'uncategorized', or a category id
  menu: null,        // the open menu: { id, kind: 'card' | 'context', x?, y?, key }
  selected: new Set(),
  lastSelectedId: null,
  search: '',
  mini: false,
  theme: 'terang',
  error: '',
  status: { text: '', seq: 0 },
  log: null,
  dialog: null,
  dialogError: '',
  cookiePreview: null,
  submitting: false,
};

/** Set by <App>: re-render synchronously, so the DOM can be measured on the next line. */
let paint = () => {};
export function connect(fn) { paint = fn; }
export const update = patch => { Object.assign(ui, patch); paint(); };

const invoke = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args);
const $ = id => document.getElementById(id);
const account = id => ui.state.accounts.find(a => a.id === id);
const reducedMotion = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

let asking = false;
let toast = 0;
/** Short message in the bottom bar. Lasting warnings (pending deletion) are not messages. */
function say(text) {
  clearTimeout(toast);
  update({ status: { text, seq: ui.status.seq + 1 } });
  if (text) toast = setTimeout(() => update({ status: { text: '', seq: ui.status.seq } }), 2800);
}
function problem(error) { update({ error: String(error?.message ?? error) }); }

export function status(a, shown) {
  if (!a.live) return 'tersimpan';
  if (a.asleep) return 'tidur';
  return shown.has(a.id) ? 'terlihat' : 'hidup, tersembunyi';
}

// ---------- grid model ----------
const entering = new Map();
/** Entrance once per newly shown card; a redraw during it resumes with a negative delay. */
function entranceDelays(ids) {
  const now = performance.now();
  for (const id of [...entering.keys()]) if (!ids.includes(id)) entering.delete(id);
  const delays = {};
  ids.forEach((id, i) => {
    if (!entering.has(id)) entering.set(id, { start: now, offset: Math.min(i, 8) * 70 });
    const { start, offset } = entering.get(id);
    if (now - start < offset + 550) delays[id] = offset - (now - start);
  });
  return delays;
}

let drawn = ''; // the view the grid currently shows
function renderGrid() {
  const view = ui.state.view;
  const ids = G.shownIds(view);
  drawn = JSON.stringify(view);
  const active = document.activeElement?.closest?.('#grid .card');
  const focus = active && { id: active.dataset.account, act: document.activeElement.dataset.do };
  update({ grid: { view, ids, enter: entranceDelays(ids), shape: G.shape(view) }, gutters: [] });
  if (focus) {
    // Moving a focused node in the DOM drops the focus: put it back.
    const card = document.querySelector(`#grid .card[data-account="${focus.id}"]`);
    (card?.querySelector(focus.act ? `[data-do="${focus.act}"]` : '.title') ?? card?.querySelector('.title'))?.focus();
  }
  placeGutters();
}
function placeGutters() {
  const columns = ui.grid?.ids.length ? ui.grid.shape.columns : 0;
  const cards = [...document.querySelectorAll('#grid .card')].slice(0, columns);
  const gutters = [];
  for (let border = 0; border < columns - 1 && border < cards.length; border++) gutters.push(cards[border].offsetLeft + cards[border].offsetWidth);
  update({ gutters });
}

/** Page notices and agent activity alone must not redraw the grid or re-place the panels. */
const LIVE_ONLY = new Set(['notices', 'busy', 'needsUser', 'stopped', 'agentsStopped']);
const signature = s => JSON.stringify(s, (key, value) => (LIVE_ONLY.has(key) ? undefined : value));
let rendered = '';

function render() {
  rendered = signature(ui.state);
  paint();
  if (!ui.frozen && !motion) {
    ui.stills = {};
    renderGrid();
    place();
  }
}

// ---------- native panel placement ----------
let queue = Promise.resolve();
/** Tell the app where each native panel goes. Calls are serialised so an older layout never wins. */
function place() {
  queue = queue.then(async () => {
    const places = {};
    const tooSmall = new Set();
    if (!ui.frozen) {
      for (const section of document.querySelectorAll('#grid .card')) {
        const a = account(section.dataset.account);
        if (!a || a.asleep) continue;
        const r = section.querySelector('.body').getBoundingClientRect();
        if (r.width < 24 || r.height < 24) { tooSmall.add(a.id); continue; }
        places[a.id] = { x: r.x, y: r.y, w: r.width, h: r.height };
      }
      update({ tooSmall });
    }
    await invoke('place_panels', { places });
  }).catch(problem);
  return queue;
}

export function schedulePlace() {
  if (ui.state && !ui.frozen && !drag && !marquee?.active && !motion) {
    placeGutters();
    return place();
  }
}

let refreshing = null, again = false, forced = false;
/** `force` redraws even when nothing changed, e.g. to bring the native panels back after a dialog. */
export function refresh(force = false) {
  forced ||= force;
  if (refreshing) { again = true; return refreshing; }
  refreshing = (async () => {
    do {
      again = false;
      ui.state = await invoke('get_state');
      const validIds = new Set((ui.state?.accounts ?? []).map(a => a.id));
      for (const id of [...ui.selected]) if (!validIds.has(id)) ui.selected.delete(id);
      if (ui.lastSelectedId && !validIds.has(ui.lastSelectedId)) ui.lastSelectedId = null;
      // An agent deleted the account whose menu is open: the menu goes with it and must release the panels.
      if (ui.menu && !account(ui.menu.id)) closeMenu(); // not awaited: it refreshes too
      if (forced || signature(ui.state) !== rendered) { forced = false; render(); }
      else paint();
      if (ui.tab === 'agents') await loadLog();
    } while (again);
  })().catch(problem).finally(() => { refreshing = null; });
  return refreshing;
}

async function loadLog() { update({ log: await invoke('get_agent_log') }); }

// ---------- layout motion (FLIP) ----------
// Native panels cannot move with CSS, so cards glide while the panels are swapped for still pictures.
const GLIDE = { duration: 340, easing: 'cubic-bezier(.2, .8, .2, 1)' };
let motion = null; // set while cards are gliding; the grid is then drawn only by runGlide()
const cardRects = () => new Map([...document.querySelectorAll('#grid .card')].map(n => [n.dataset.account, n.getBoundingClientRect()]));

async function runGlide() {
  if (!ui.frozen) await freeze();
  do {
    if (asking) return; // a dialog owns the frozen grid now; closing it redraws everything
    const before = cardRects();
    renderGrid();
    const moves = [...document.querySelectorAll('#grid .card')].flatMap(node => {
      const from = before.get(node.dataset.account);
      if (!from) return [];
      const to = node.getBoundingClientRect(), dx = from.left - to.left, dy = from.top - to.top;
      return Math.abs(dx) < 1 && Math.abs(dy) < 1 ? [] : [node.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'translate(0, 0)' }], GLIDE)];
    });
    // The timer covers a window that is not being painted.
    await Promise.race([Promise.allSettled(moves.map(a => a.finished)), new Promise(done => setTimeout(done, GLIDE.duration + 300))]);
  } while (drawn !== JSON.stringify(ui.state.view)); // the layout changed again while moving
  if (asking) return;
  motion = null;
  update({ frozen: false });
  await place(); // the native panels come back on top of the stills first, so nothing blinks
  if (!ui.frozen && !motion) update({ stills: {} });
}

/** Call before the next render(): from here on the old grid stays on screen until runGlide() replaces it. */
function startGlide() {
  if (motion) return true; // the running glide picks the new layout up
  if (asking || reducedMotion() || !document.querySelector('#grid .card')) return false;
  let run;
  motion = run = Promise.resolve().then(runGlide).catch(problem).finally(() => {
    if (motion !== run && motion !== null) return;
    motion = null;
    if (!asking && !drag && !marquee?.active && ui.frozen) unfreeze(); // never stay frozen after a failure
  });
  return true;
}

/** Leave the frozen state, unless an open dialog still needs the native panels out of the way. */
function unfreeze() {
  if (asking) return Promise.resolve();
  ui.frozen = false;
  return refresh(true);
}

async function setView(view, { glide = false } = {}) {
  ui.state = { ...ui.state, view };
  const gliding = glide && startGlide();
  if (!gliding && ui.frozen && !asking && !motion) ui.frozen = false;
  render();
  await invoke('set_view', { view });
  await refresh();
}

/** Native panels draw above all HTML, so swap them for still pictures while something must cover them. */
async function freeze() {
  await queue;
  const pictures = await invoke('snapshot_panels').catch(() => ({}));
  update({ stills: pictures });
  await Promise.all([...document.querySelectorAll('#grid .card .body img')].map(image => image.decode().catch(() => {})));
  await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  update({ frozen: true });
  await place();
}

// ---------- card menu ----------
// A native panel would hide a menu drawn over it, so the menu freezes the panels exactly as a dialog does.
let menuClosing = null;
/** Set by <CardMenu>: its closing animation. */
let animateMenuOut = async () => {};
export function connectMenu(fn) { animateMenuOut = fn; }

const moreButton = id => document.querySelector(`#grid .card[data-account="${id}"] [data-do="more"]`);

async function openMenu(id) {
  await motion; // a press while the cards still glide must not be lost
  if (asking || drag || marquee?.active || motion || $('dialog').open) return;
  asking = true; // no glide, redraw or dialog may bring the panels back over the menu
  await freeze().catch(error => { asking = false; ui.frozen = false; throw error; });
  update({ menu: { id, kind: 'card', key: performance.now() } });
  if (!account(id) || !moreButton(id)) await closeMenu(); // an agent removed the card meanwhile
}

async function openContextMenu(id, x, y) {
  await motion;
  if (drag || marquee?.active || motion || $('dialog').open) return;
  if (ui.menu) {
    // Already frozen for an open menu: reposition smoothly without unfreezing.
    update({ menu: { id, kind: 'context', x, y, key: performance.now() } });
    return;
  }
  if (asking) return;
  asking = true;
  await freeze().catch(error => { asking = false; ui.frozen = false; throw error; });
  update({ menu: { id, kind: 'context', x, y, key: performance.now() } });
  if (!account(id)) await closeMenu();
}

/** Resolves once the panels are on their way back; `focus` returns to the button that opened the menu. */
export function closeMenu({ focus = false } = {}) {
  if (!ui.menu) return menuClosing ?? Promise.resolve();
  if (focus && ui.menu.kind !== 'context') moreButton(ui.menu.id)?.focus();
  menuClosing ??= (async () => {
    // The timer covers a window that is not being painted.
    if (!reducedMotion()) await Promise.race([animateMenuOut(), new Promise(done => setTimeout(done, 200))]);
    update({ menu: null });
    asking = false;
    ui.frozen = false;
    await refresh(true);
  })().catch(problem).finally(() => { menuClosing = null; });
  return menuClosing;
}

// ---------- categories ----------
const categoryOptions = () => [{ value: '', label: 'Tanpa kategori' }, ...ui.state.categories.map(c => ({ value: c.id, label: c.name }))];

function categoriesDialog() {
  const shown = ui.state.categories;
  return ask({
    title: 'Kelola kategori', ok: 'Simpan', categories: shown,
    text: 'Kategori hanya mengelompokkan daftar akun. Menghapus kategori tidak menghapus akun: akunnya menjadi tanpa kategori.',
    fields: [{ name: 'fresh', label: 'Kategori baru', max: 40, placeholder: 'mis. Kerja' }],
    submit: async v => {
      // One command: if any part is refused, nothing changes, so "Batal" really cancels. Only edited names
      // are sent, so a rename an agent made meanwhile is not undone.
      await invoke('save_categories', {
        remove: shown.filter(c => v[`remove:${c.id}`]).map(c => c.id),
        rename: shown.filter(c => !v[`remove:${c.id}`] && v[`name:${c.id}`].trim() !== c.name).map(c => ({ id: c.id, name: v[`name:${c.id}`] })),
        add: v.fresh.trim() ? v.fresh : null,
      });
      say('Kategori disimpan.');
    },
  });
}

// ---------- dialogs ----------
let closing = null;
/** Set by <Dialog>: its closing animation. */
let animateOut = async () => {};
export function connectDialog(fn) { animateOut = fn; }

/** Show the dialog; `submit(values)` runs on OK and may throw to keep the dialog open with the message. */
async function ask(spec) {
  if (asking || $('dialog').open) return;
  asking = true;
  const opener = document.activeElement;
  await freeze().catch(error => { asking = false; ui.frozen = false; throw error; });
  update({ dialog: { title: '', text: '', fields: [], ok: 'OK', danger: false, ...spec, opener, key: performance.now() }, dialogError: '' });
  $('dialog').showModal();
  // For a destructive confirmation the safe button gets the focus.
  (spec.danger && !spec.fields?.length ? $('dialog-cancel') : $('dialog-fields').querySelector('input, select') ?? $('dialog-ok')).focus();
}

export async function submitDialog(event) {
  event.preventDefault();
  if (ui.submitting) return;
  const values = Object.fromEntries(new FormData(event.currentTarget));
  // Once OK is pressed the action runs; "Batal" must not suggest it can still be stopped.
  update({ submitting: true });
  try {
    await ui.dialog.submit(values);
    await closeDialog();
  } catch (error) {
    update({ dialogError: String(error?.message ?? error) });
    shake($('dialog-error'));
  } finally {
    update({ submitting: false });
  }
}

export function closeDialog() {
  const dialog = $('dialog');
  if (!dialog.open) return Promise.resolve();
  closing ??= (async () => {
    // The timer covers a window that is not being painted.
    if (!reducedMotion()) await Promise.race([animateOut(), new Promise(done => setTimeout(done, 300))]);
    if (!dialog.open) return;
    // Done only after the close event, whose handler (dialogClosed, added first) releases the panels.
    const closed = new Promise(done => dialog.addEventListener('close', done, { once: true }));
    dialog.close();
    await closed;
  })().finally(() => { closing = null; }); // after the assignment, also when nothing was awaited
  return closing;
}
export function cancelDialog(event) {
  event.preventDefault();
  if (!ui.submitting) closeDialog();
}
export async function dialogClosed() {
  const isCookieImport = ui.dialog?.cookieImport;
  asking = false;
  ui.frozen = false;
  if (isCookieImport) {
    ui.cookiePreview = null;
    await invoke('discard_cookie_preview').catch(() => {});
  }
  await refresh(true);
}

const selectedCategoryValue = () => (ui.category === 'all' || ui.category === 'uncategorized') ? '' : ui.category;
const hostOf = origin => { try { return new URL(origin).hostname; } catch { return ''; } };

function addDialog() {
  return ask({
    title: 'Tambah akun', ok: 'Tambah',
    text: 'Sesi tiap akun terpisah. Login Anda ketik sendiri di panel; RJ Tools tidak menyimpan password atau kode.',
    fields: [
      { name: 'site', label: 'Modul situs', options: ui.state.sites.map(s => ({ value: s.id, label: s.name })) },
      { name: 'label', label: 'Nama akun (bebas)', max: 60 },
      ...(ui.state.categories.length ? [{ name: 'category', label: 'Kategori', options: categoryOptions(), value: selectedCategoryValue() }] : []),
      { name: 'address', label: 'Alamat situs', placeholder: 'https://contoh.com', needsAddress: true },
      { name: 'domains', label: 'Daftar domain (opsional, pisahkan dengan koma)', needsAddress: true },
      { name: 'cookie-import', type: 'button', label: 'Tempel cookie', action: 'cookie-import' },
    ],
    submit: async v => {
      const id = await invoke('add_account', { site: v.site, label: v.label, address: v.address ?? '', domains: v.domains ?? '' });
      // The account exists now: failing here must not keep the dialog open, or a retry would add it twice.
      if (v.category) await invoke('set_account_category', { id, category: v.category }).catch(problem);
      ui.state = await invoke('get_state');
      if (ui.state.view.panels.length < ui.state.maxInGrid) await invoke('set_view', { view: G.show(ui.state.view, id, ui.state.maxInGrid) });
      say(`Akun "${v.label.trim()}" ditambahkan.`);
    },
  });
}

function cookieImportDialog() {
  ui.cookiePreview = null;
  const spec = {
    title: 'Tempel cookie', ok: 'Impor', cookieImport: true,
    text: 'Tempel hanya cookie milik Anda atau yang Anda berwenang pakai. Clipboard dibaca sekali setelah tombol Tempel diklik. Cookie setara kunci akun; Windows mungkin menyimpan riwayat atau sinkronisasi clipboard.',
    fields: [
      { name: 'label', label: 'Nama akun', max: 60 },
      ...(ui.state?.categories?.length ? [{ name: 'category', label: 'Kategori', options: categoryOptions(), value: selectedCategoryValue() }] : []),
      { name: 'address', label: 'Alamat awal', placeholder: 'https://contoh.test/', cookieInput: true },
      { name: 'domains', label: 'Domain yang diizinkan', placeholder: 'contoh.test', cookieInput: true },
      { name: 'format', label: 'Format clipboard', options: [{ value: 'json', label: 'JSON array cookie' }, { value: 'header', label: 'Cookie header' }], value: 'json', cookieInput: true },
      { name: 'origin', label: 'Origin target HTTPS (wajib untuk header)', placeholder: 'https://contoh.test', cookieInput: true },
      { name: 'authorized', label: 'Akun ini milik saya atau saya berwenang memakainya', type: 'checkbox', required: true },
    ],
    submit: async values => {
      if (values.authorized !== 'on') throw new Error('Centang pernyataan kepemilikan atau izin.');
      if (!ui.cookiePreview?.token) throw new Error('Tempel dan periksa cookie sebelum impor.');
      const result = await invoke('import_cookies', { token: ui.cookiePreview.token, label: values.label, category: values.category || null });
      ui.cookiePreview = null;
      ui.state = await invoke('get_state');
      say(`${result.written} cookie ditulis. Status login belum dijamin; periksa panel.`);
    },
  };
  if (asking && $('dialog').open) {
    update({ dialog: { ...spec, opener: ui.dialog?.opener, key: performance.now() }, dialogError: '' });
    requestAnimationFrame(() => $('dialog-fields').querySelector('input, select')?.focus());
  } else return ask(spec);
}

function cookieImportAccountDialog(a) {
  if (!a) return;
  ui.cookiePreview = null;
  const host = hostOf(a.origin);
  return ask({
    title: `Tempel cookie: ${a.label}`, ok: 'Impor', cookieImport: true,
    text: 'Cookie akan ditulis ke sesi akun ini. Tempel hanya cookie milik Anda atau yang Anda berwenang pakai. Clipboard dibaca sekali setelah tombol Tempel diklik.',
    fields: [
      { name: 'address', label: 'Alamat awal', value: a.origin, placeholder: 'https://contoh.test/', cookieInput: true },
      { name: 'domains', label: 'Domain yang diizinkan', value: host, placeholder: 'contoh.test', cookieInput: true },
      { name: 'format', label: 'Format clipboard', options: [{ value: 'json', label: 'JSON array cookie' }, { value: 'header', label: 'Cookie header' }], value: 'json', cookieInput: true },
      { name: 'origin', label: 'Origin target HTTPS (wajib untuk header)', value: a.origin, placeholder: 'https://contoh.test', cookieInput: true },
      { name: 'authorized', label: 'Akun ini milik saya atau saya berwenang memakainya', type: 'checkbox', required: true },
    ],
    submit: async values => {
      if (values.authorized !== 'on') throw new Error('Centang pernyataan kepemilikan atau izin.');
      if (!ui.cookiePreview?.token) throw new Error('Tempel dan periksa cookie sebelum impor.');
      const result = await invoke('import_cookies_to_account', { id: a.id, token: ui.cookiePreview.token });
      ui.cookiePreview = null;
      ui.state = await invoke('get_state');
      say(`${result?.written ?? 0} cookie ditulis ke "${a.label}". Status login belum dijamin; periksa panel.`);
    },
  });
}

async function pasteCookies() {
  const values = Object.fromEntries(new FormData($('dialog-form')));
  update({ cookiePreview: null, dialogError: '' });
  try {
    const preview = await invoke('preview_cookies', {
      format: values.format,
      address: values.address ?? '',
      origin: values.origin ?? '',
      domains: values.domains ?? '',
    });
    update({ cookiePreview: preview });
  } catch (error) {
    // The dock's notice line is behind the modal: the message belongs inside the dialog.
    update({ dialogError: String(error?.message ?? error) });
  }
}

export async function invalidateCookiePreview() {
  if (!ui.dialog?.cookieImport || !ui.cookiePreview) return;
  ui.cookiePreview = null;
  update({ cookiePreview: null });
  await invoke('discard_cookie_preview');
}

// ---------- sidebar ----------
function applyRail(mini) {
  document.body.classList.toggle('rail-mini', mini);
  update({ mini });
}
/** The native panels cannot follow a CSS transition: swap them for still pictures while the sidebar moves. */
async function toggleRail() {
  if (asking || drag || marquee?.active || motion) return;
  const mini = !ui.mini;
  localStorage.setItem('rj-rail', mini ? 'mini' : 'penuh');
  await freeze();
  applyRail(mini);
  await new Promise(done => setTimeout(done, reducedMotion() ? 30 : 260));
  await unfreeze();
}

function showTab(name) {
  update({ tab: name });
  if (name === 'agents') loadLog().catch(problem);
}

// ---------- multi-select & sync ----------
function toggleSelect(id) {
  if (!id || !account(id)) return;
  const next = new Set(ui.selected);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  update({ selected: next, lastSelectedId: id });
}

function rangeSelect(id) {
  if (!id || !account(id)) return;
  const ids = [...document.querySelectorAll('#accounts li[data-account]')].map(n => n.dataset.account);
  const from = ids.indexOf(ui.lastSelectedId), to = ids.indexOf(id);
  if (from < 0 || to < 0) return toggleSelect(id);
  const next = new Set(ui.selected);
  const lo = Math.min(from, to), hi = Math.max(from, to);
  for (let i = lo; i <= hi; i++) next.add(ids[i]);
  update({ selected: next, lastSelectedId: id });
}

function setsEqual(a, b) {
  if (a.size !== b.size) return false;
  for (const v of a) if (!b.has(v)) return false;
  return true;
}

const actions = {
  add: addDialog,
  'cookie-import': cookieImportDialog,
  'cookie-import-account': a => cookieImportAccountDialog(a),
  'paste-cookies': pasteCookies,
  'toggle-select': (_, id, event) => { if (event?.shiftKey) rangeSelect(id); else toggleSelect(id); },
  'select-all-panels': () => {
    const shown = ui.state ? G.shownIds(ui.state.view) : [];
    const ids = shown.length ? shown : [...document.querySelectorAll('#accounts li[data-account]')].map(n => n.dataset.account);
    update({ selected: new Set(ids), lastSelectedId: ids.at(-1) ?? null });
  },
  'clear-select': () => update({ selected: new Set(), lastSelectedId: null }),
  'show-selected': async () => {
    if (!ui.state || !ui.selected.size) return;
    let view = ui.state.view;
    let added = 0, skipped = 0;
    for (const id of ui.selected) {
      if (!account(id)) continue;
      if (view.panels.includes(id)) {
        view = G.show(view, id, ui.state.maxInGrid);
        continue;
      }
      if (view.panels.length >= ui.state.maxInGrid) { skipped++; continue; }
      view = G.show(view, id, ui.state.maxInGrid);
      added++;
    }
    await setView(view, { glide: true });
    if (skipped > 0) say(`${added} panel ditampilkan (batas grid ${ui.state.maxInGrid} panel).`);
  },
  'sync-start': async () => {
    if (ui.selected.size < 2) return;
    await invoke('set_sync_control', { accounts: [...ui.selected], enabled: true, paused: false });
    say('Kendali bersama diaktifkan.');
    await refresh();
  },
  'sync-pause': async () => {
    const paused = !ui.state?.sync?.paused;
    await invoke('set_sync_control', { accounts: ui.state?.sync?.accounts ?? [...ui.selected], enabled: true, paused });
    say(paused ? 'Kendali bersama dijeda.' : 'Kendali bersama dilanjutkan.');
    await refresh();
  },
  'sync-stop': async () => {
    await invoke('set_sync_control', { accounts: [], enabled: false, paused: false });
    say('Kendali bersama dimatikan.');
    await refresh();
  },
  'resync-account': async a => {
    if (!a) return;
    await invoke('resync_account', { id: a.id });
    say(`Menyelaraskan "${a.label}"…`);
    await refresh();
  },
  'agent-stop': async a => { await invoke('stop_agents', { account: a.id }); say(`Agent dihentikan di "${a.label}".`); await refresh(); },
  'agent-resume': async a => { await invoke('resume_agents', { account: a.id }); say(`Agent dilanjutkan di "${a.label}".`); await refresh(); },
  'stop-all': async () => { await invoke('stop_agents', { account: null }); say('Semua agent dihentikan.'); await refresh(); },
  'resume-all': async () => { await invoke('resume_agents', { account: null }); say('Semua agent dilanjutkan.'); await refresh(); },
  'load-log': loadLog,
  rail: toggleRail,
  search: async () => {
    if (ui.tab !== 'accounts') showTab('accounts');
    if (ui.mini) await toggleRail();
    $('search').focus();
  },
  row: async (_, id) => {
    update({ openRow: ui.openRow === id ? null : id });
    // In the narrow sidebar a row has no room for actions: open the sidebar first.
    if (ui.mini) { update({ openRow: id }); await toggleRail(); }
    document.querySelector(`#accounts li[data-account="${id}"] .sitem`)?.focus();
  },
  more: a => (ui.menu ? closeMenu({ focus: true }) : openMenu(a.id)),
  categories: () => categoriesDialog(),
  filter: (_, id) => update({ category: id }),
  move: a => ask({
    title: `Pindah kategori: ${a.label}`, ok: 'Pindah',
    fields: [
      { name: 'category', label: 'Kategori', options: categoryOptions(), value: a.category ?? '' },
      { name: 'fresh', label: 'Atau buat kategori baru (opsional)', max: 40 },
    ],
    submit: async v => {
      await invoke('set_account_category', { id: a.id, category: v.category || null, fresh: v.fresh.trim() ? v.fresh : null });
      say('Kategori akun diubah.');
    },
  }),
  rename: a => ask({
    title: `Ganti nama: ${a.label}`, ok: 'Simpan', fields: [{ name: 'label', label: 'Nama baru', value: a.label, max: 60 }],
    submit: async v => { await invoke('rename_account', { id: a.id, label: v.label }); say('Nama diganti.'); },
  }),
  logout: a => ask({
    title: `Logout: ${a.label}?`, ok: 'Hapus sesi', danger: true,
    text: 'Data sesi akun ini di PC dihapus dan Anda harus login lagi. Ini belum tentu mencabut sesi di server situs: untuk itu logout juga di situsnya.',
    submit: async () => {
      const gone = await invoke('logout_account', { id: a.id });
      say(gone ? 'Sesi lokal dihapus.' : 'Akun sudah logout di RJ Tools, tetapi data sesi lama belum terhapus seluruhnya.');
    },
  }),
  delete: a => ask({
    title: `Hapus akun: ${a.label}?`, ok: 'Hapus akun', danger: true,
    text: 'Entri akun dan seluruh data sesinya di PC dihapus permanen. File yang sudah diunduh tetap ada, begitu juga riwayatnya di daftar Unduhan (nama akun dan alamat situs). Ini belum tentu mencabut sesi di server situs.',
    submit: async () => {
      const gone = await invoke('delete_account', { id: a.id });
      say(gone ? 'Akun dihapus.' : 'Akun dihapus dari daftar, tetapi data sesinya belum terhapus seluruhnya.');
    },
  }),
  close: a => ask({
    title: `Tutup panel: ${a.label}?`, ok: 'Tutup panel', danger: true,
    text: 'Memori panel dibebaskan. Cookie sesi dan data sementara situs hilang, sehingga akun bisa keluar sendiri; isian dan posisi halaman juga hilang. Untuk menghemat memori tanpa risiko itu, pakai "Tidurkan".',
    submit: async () => {
      if (ui.state.view.panels.includes(a.id)) await invoke('set_view', { view: G.hide(ui.state.view, a.id) });
      ui.state = await invoke('get_state');
      await invoke('close_panel', { id: a.id });
      say('Panel ditutup. Akun tetap tersimpan.');
    },
  }),
  show: async a => setView(G.show(ui.state.view, a.id, ui.state.maxInGrid), { glide: true }),
  hide: async a => setView(G.hide(ui.state.view, a.id), { glide: true }),
  left: async a => setView(G.move(ui.state.view, a.id, -1), { glide: true }),
  right: async a => setView(G.move(ui.state.view, a.id, 1), { glide: true }),
  max: async a => setView({ ...ui.state.view, maximized: ui.state.view.maximized === a.id ? null : a.id }, { glide: true }),
  sleep: async a => {
    say(`Menidurkan "${a.label}"…`);
    await queue;
    try { await invoke('sleep_panel', { id: a.id }); say(`"${a.label}" tidur.`); }
    catch (error) { say(''); throw error; }
    finally { await refresh(); }
  },
  wake: async a => { try { await invoke('wake_panel', { id: a.id }); say(`"${a.label}" bangun.`); } finally { await refresh(); } },
  reload: a => invoke('panel_action', { id: a.id, action: 'reload' }),
  home: a => invoke('panel_action', { id: a.id, action: 'home' }),
  popup: async a => { await invoke('panel_action', { id: a.id, action: 'popup' }); await refresh(); },
  'dismiss-popup': async a => { await invoke('panel_action', { id: a.id, action: 'dismiss-popup' }); await refresh(); },
  reveal: (_, id) => invoke('reveal_download', { id: Number(id) }),
  'save-slot': async () => { const slot = Number($('slot').value); await invoke('save_slot', { slot }); say(`Tata letak ${slot + 1} disimpan.`); await refresh(); },
  'load-slot': async () => {
    const slot = Number($('slot').value);
    startGlide();
    await invoke('load_slot', { slot });
    say(`Tata letak ${slot + 1} dimuat.`);
    await refresh();
  },
  dismiss: async () => { update({ error: '' }); await invoke('dismiss_notice'); await refresh(); },
};

async function onClick(event) {
  if (suppressNextClick) {
    suppressNextClick = false;
    event.preventDefault();
    return;
  }
  const preset = event.target.closest('[data-preset]');
  const target = event.target.closest('[data-do]');
  const tab = event.target.closest('[data-tab]');
  // A menu item first closes its menu. So does a click outside it: wait until the panels are back, or a
  // dialog or glide started here would find them still held.
  if (ui.menu && target?.closest('.pop')) await closeMenu({ focus: ui.menu.kind !== 'context' });
  else if (menuClosing) await menuClosing;
  if (closing) await closing; // likewise for a click right after a dialog
  if (tab) {
    showTab(tab.dataset.tab);
    // The tabs sit in the top bar, so they stay clickable while the list is collapsed: open it.
    if (ui.mini) await toggleRail().catch(problem);
    return;
  }
  try {
    if (preset) return await setView(G.withPreset(ui.state.view, preset.dataset.preset), { glide: true });
    if (target) {
      if (target.dataset.do === 'row') {
        if (event.ctrlKey || event.metaKey) return toggleSelect(target.dataset.id);
        if (event.shiftKey) return rangeSelect(target.dataset.id);
      }
      if (target.dataset.do !== 'dismiss') update({ error: '' });
      await actions[target.dataset.do](account(target.dataset.id), target.dataset.id, event);
    }
  } catch (error) { problem(error); }
}

const EDITABLE = 'input:not([type="checkbox"]):not([type="radio"]):not([type="button"]), textarea, [contenteditable="true"]';
function onContextMenu(event) {
  if (event.target.closest?.(EDITABLE)) return;
  event.preventDefault();
  const row = event.target.closest?.('#accounts li[data-account]');
  const card = event.target.closest?.('#grid .card[data-account]');
  const id = row?.dataset.account ?? card?.dataset.account;
  if (!id || !account(id)) {
    if (ui.menu) closeMenu();
    return;
  }
  openContextMenu(id, event.clientX, event.clientY).catch(problem);
}

// ---------- keyboard and pointer: reorder, resize and marquee block-select ----------
async function onKeyDown(event) {
  if (ui.menu && event.key === 'Escape') { event.preventDefault(); return closeMenu({ focus: ui.menu.kind !== 'context' }); }
  if (!ui.menu && !$('dialog').open && ui.selected.size > 0 && event.key === 'Escape') {
    event.preventDefault();
    return update({ selected: new Set(), lastSelectedId: null });
  }
  const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
  if (!step || $('dialog').open) return;
  const gutter = event.target.closest?.('.gutter');
  const section = event.target.closest?.('#grid .card');
  try {
    if (gutter) {
      event.preventDefault();
      const border = Number(gutter.dataset.border);
      await setView(G.resize(ui.state.view, border, step * 0.1));
      document.querySelector(`.gutter[data-border="${border}"]`)?.focus();
    } else if (section && event.altKey) {
      event.preventDefault();
      await setView(G.move(ui.state.view, section.dataset.account, step), { glide: true });
    } else if (section && event.ctrlKey) {
      event.preventDefault();
      // Widen (right) or narrow (left) this panel's column; the last column moves its left border.
      const columns = G.shape(ui.state.view).columns;
      const column = G.shownIds(ui.state.view).indexOf(section.dataset.account) % columns;
      const last = column === columns - 1;
      await setView(G.resize(ui.state.view, last ? column - 1 : column, (last ? -step : step) * 0.1));
    }
  } catch (error) { problem(error); }
}

// A native panel swallows the pointer when it passes over it, so once a drag really starts the panels
// are replaced by still pictures. The shell then receives every move and the release.
let drag = null;
let marquee = null;
let suppressNextClick = false;
export const columnsOf = widths => widths.map(w => `minmax(0, ${w}fr)`).join(' ');
function follow(d, x) {
  ui.state = { ...ui.state, view: G.resize(d.view, d.border, (x - d.x) * d.unitsPerPixel) };
  // Written straight to the DOM: a render per pointer move is not needed, the drop renders.
  $('grid').style.gridTemplateColumns = columnsOf(G.shape(ui.state.view).widths);
  const node = document.querySelectorAll('#grid .card')[d.border];
  const gutter = document.querySelector(`.gutter[data-border="${d.border}"]`);
  if (node && gutter) gutter.style.left = `${node.offsetLeft + node.offsetWidth}px`;
}

function rectsIntersect(a, b) {
  return a.left <= b.right && a.right >= b.left && a.top <= b.bottom && a.bottom >= b.top;
}

function startMarquee(scope, event) {
  marquee = {
    scope,
    startX: event.clientX,
    startY: event.clientY,
    additive: event.ctrlKey || event.metaKey,
    base: new Set(ui.selected),
    active: false,
    frozen: null,
  };
}

function onMarqueeMove(event) {
  if (!marquee) return;
  const dx = event.clientX - marquee.startX, dy = event.clientY - marquee.startY;
  if (!marquee.active) {
    if (Math.hypot(dx, dy) <= 5) return;
    marquee.active = true;
    suppressNextClick = true;
    window.getSelection()?.removeAllRanges();
    marquee.frozen = freeze().catch(problem);
  }
  const left = Math.min(marquee.startX, event.clientX);
  const top = Math.min(marquee.startY, event.clientY);
  const width = Math.abs(dx);
  const height = Math.abs(dy);
  const box = $('marquee');
  if (box) {
    box.hidden = false;
    box.style.left = `${left}px`;
    box.style.top = `${top}px`;
    box.style.width = `${width}px`;
    box.style.height = `${height}px`;
  }
  const rect = { left, top, right: left + width, bottom: top + height };
  const selector = marquee.scope === 'accounts' ? '#accounts li[data-account]' : '#grid .card[data-account]';
  const next = marquee.additive ? new Set(marquee.base) : new Set();
  for (const node of document.querySelectorAll(selector)) {
    const r = node.getBoundingClientRect();
    if (r.width > 0 && r.height > 0 && rectsIntersect(rect, r)) next.add(node.dataset.account);
  }
  if (!setsEqual(next, ui.selected)) {
    ui.selected = next;
    paint();
  }
}

async function endMarquee() {
  const done = marquee;
  marquee = null;
  const box = $('marquee');
  if (box) box.hidden = true;
  if (!done || !done.active) return;
  setTimeout(() => { suppressNextClick = false; }, 0);
  try { await done.frozen; } catch (error) { problem(error); }
  await unfreeze();
}

function onAccountsPointerDown(event) {
  if (event.button !== 0 || drag || marquee || asking || $('dialog').open) return;
  if (event.target.closest?.('.detail, .sel-check')) return;
  startMarquee('accounts', event);
}

function onPointerDown(event) {
  const gutter = event.target.closest('.gutter');
  const title = event.target.closest('.title');
  if (event.button !== 0 || drag || marquee || asking || $('dialog').open) return;
  // Grid marquee: drag from empty #grid area, or Shift+drag from a card header (non-button).
  const inEmptyGrid = event.target === $('grid') || Boolean(event.target.closest('.empty'));
  const shiftHeader = event.shiftKey && Boolean(event.target.closest('#grid .card header')) && !event.target.closest('button');
  if (inEmptyGrid || shiftHeader) {
    startMarquee('grid', event);
    event.preventDefault();
    return;
  }
  if (!gutter && !title) return;
  const start = { x: event.clientX, y: event.clientY, lastX: event.clientX, frozen: null };
  if (gutter) {
    const columns = [...document.querySelectorAll('#grid .card')].slice(0, G.shape(ui.state.view).columns);
    const border = Number(gutter.dataset.border);
    const pixels = columns[border].offsetWidth + (columns[border + 1]?.offsetWidth ?? columns[border].offsetWidth);
    const { widths } = G.shape(ui.state.view);
    drag = { ...start, border, view: ui.state.view, unitsPerPixel: (widths[border] + widths[border + 1]) / pixels };
  } else {
    drag = { ...start, from: title.closest('.card').dataset.account };
  }
  try { $('grid').setPointerCapture(event.pointerId); } catch { /* the pointer is already gone */ }
  event.preventDefault();
}
function onPointerMove(event) {
  if (!drag) return;
  drag.lastX = event.clientX;
  if (!drag.frozen && Math.hypot(event.clientX - drag.x, event.clientY - drag.y) > 4) drag.frozen = freeze().catch(problem);
  if (drag.border !== undefined) follow(drag, event.clientX);
  else markDrop(event, drag.from);
}
function markDrop(event, from) {
  const over = event && document.elementFromPoint(event.clientX, event.clientY)?.closest('#grid .card');
  for (const node of document.querySelectorAll('#grid .card')) node.classList.toggle('drop', node === over && node.dataset.account !== from);
}
async function endDrag(event, cancelled) {
  const done = drag;
  drag = null;
  if (!done) return;
  markDrop(null);
  const { clientX, clientY } = event;
  try {
    const to = cancelled ? null : document.elementFromPoint(clientX, clientY)?.closest('#grid .card')?.dataset.account;
    await done.frozen;
    if (!cancelled && done.border !== undefined) {
      follow(done, clientX);
      if (!asking) ui.frozen = false;
      return await setView(ui.state.view);
    }
    if (done.border === undefined && to && to !== done.from) return await setView(G.swap(ui.state.view, done.from, to), { glide: true });
  } catch (error) { problem(error); }
  await unfreeze();
}

// ---------- theme ----------
const dark = matchMedia('(prefers-color-scheme: dark)');
const savedTheme = () => localStorage.getItem('rj-theme') ?? (dark.matches ? 'gelap' : 'terang');
function applyTheme(theme) {
  document.documentElement.dataset.theme = theme;
  update({ theme });
}
/** The demo's theme switch: the new colours spread in a circle from the button. */
export function toggleTheme(origin) {
  const next = ui.theme === 'gelap' ? 'terang' : 'gelap';
  localStorage.setItem('rj-theme', next);
  if (!document.startViewTransition || reducedMotion()) return applyTheme(next);
  const box = origin.getBoundingClientRect();
  const x = box.left + box.width / 2, y = box.top + box.height / 2;
  const radius = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  document.startViewTransition(() => applyTheme(next)).ready.then(() => document.documentElement.animate(
    { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${radius}px at ${x}px ${y}px)`] },
    { duration: 450, easing: 'cubic-bezier(.65,0,.35,1)', pseudoElement: '::view-transition-new(root)' },
  )).catch(() => {});
}

/** Wire the document once the first render is on screen. */
export function init() {
  const grid = $('grid');
  let resizeFrame = 0;
  const observer = new ResizeObserver(() => {
    cancelAnimationFrame(resizeFrame);
    resizeFrame = requestAnimationFrame(() => { if (ui.state && !ui.frozen && !drag && !marquee?.active && !motion) { renderGrid(); place(); } });
  });
  const onTheme = () => applyTheme(savedTheme());
  const accountsList = $('accounts');
  const listeners = [
    [document, 'click', onClick], [document, 'keydown', onKeyDown], [document, 'contextmenu', onContextMenu], [dark, 'change', onTheme],
    [$('search'), 'input', e => update({ search: e.target.value })],
    [accountsList, 'pointerdown', onAccountsPointerDown],
    [window, 'pointermove', onMarqueeMove], [window, 'pointerup', endMarquee], [window, 'pointercancel', endMarquee],
    [grid, 'pointerdown', onPointerDown], [grid, 'pointermove', onPointerMove],
    [grid, 'pointerup', e => endDrag(e, false)], [grid, 'pointercancel', e => endDrag(e, true)],
  ];
  for (const [target, type, fn] of listeners) target.addEventListener(type, fn);
  window.rjChanged = () => refresh();
  const start = setTimeout(() => {
    applyTheme(savedTheme());
    applyRail(localStorage.getItem('rj-rail') === 'mini');
    observer.observe(grid);
    refresh();
  });
  return () => {
    clearTimeout(start);
    observer.disconnect();
    for (const [target, type, fn] of listeners) target.removeEventListener(type, fn);
  };
}
