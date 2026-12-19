// Panel controller, ported from the old app.js. React draws from `ui`; this module owns everything that has
// to stay in step with the native web panels: freezing to still pictures, placement, glides and drags.
import * as G from '../../ui/grid.js';
import * as A from '../../ui/accounts.js';
import { gsap } from 'gsap';
import { Flip } from 'gsap/Flip';
import { dealCards, fullDur, motionMode, setMotion, shake } from './demo/motion';
import { helpSection } from './help.js';

// Theme values, copied as they are: the exit from components/kit.tsx (PageSwap), the toast exit from
// components/Overlays.tsx, and the card board's FLIP and drag from pages/Prescriptions.tsx.
const SWAP_OUT = { opacity: 0, y: 8, scale: 0.985, duration: 0.18, ease: 'power2.in' };
export const TOAST_OUT = { y: 16, opacity: 0, duration: 0.25, ease: 'power2.in' };
const FLIP = { duration: 0.55, ease: 'power3.inOut', absolute: false, nested: true, scale: false };
const LIFT = { scale: 1.04, duration: 0.25, ease: 'power3.out' };
const DROP = { x: 0, y: 0, scale: 1, rotation: 0, duration: 0.5, ease: 'back.out(1.8)', clearProps: 'transform' };

export { G };

export const ui = {
  state: null,
  grid: null,        // what the grid currently shows; replaced only by renderGrid()
  frozen: false,     // true while native panels are hidden behind still pictures
  moving: false,     // true while panels are in motion: no "Memuat panel…" note may show then
  stills: {},        // live panel session key -> data URL
  tooSmall: new Set(),
  placed: new Set(), // panels the app has already put on screen: they are never "loading" again until closed
  tab: 'accounts',
  taskView: 'antrean', // Tugas: antrean, jadwal or riwayat
  matView: 'semua',    // Bahan: semua, teks, file or kumpulan
  pick: {},            // the item open in a list-and-detail room, by room: { sites, scripts, data }
  openRow: null,
  stackOpen: null, // the one account whose platform list is open under its row (PC)
  platform: '',      // the sidebar's platform filter: '' or a platform id
  category: 'all',   // the sidebar filter: 'all', 'uncategorized', or a category id
  chat: false,       // the Obrolan agent panel is open
  menu: null,        // the open menu: { kind: 'card' | 'context' | 'category' | 'layouts', id?, anchor?, x?, y?, key }
  selected: new Set(), // ids of the selected grid panels
  search: '',
  mini: false,
  theme: 'terang',
  error: '',
  status: { text: '', seq: 0 },
  log: null,
  dialog: null,
  dialogError: '',
  // The full-screen account manager. `sel` and `shown` hold ids only: a revealed password is kept just while shown.
  mgr: { open: false, view: 'list', search: '', platform: '', category: '', sort: 'name', sel: new Set(), shown: {} },
  submitting: false,
  // Phone (HP 02): the account whose panel fills the screen, its ⋯ sheet, and a hold that keeps the native
  // panel hidden while the screen moves (it cannot move with the HTML).
  hpPanel: null,
  hpSheet: false,
  hpHold: false,
};

export const PHONE = /Android/i.test(navigator.userAgent);

/** Set by <App>: re-render synchronously, so the DOM can be measured on the next line. */
let paint = () => {};
export function connect(fn) { paint = fn; }
export const update = patch => { Object.assign(ui, patch); paint(); };

export const invoke = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args);
const $ = id => document.getElementById(id);
const account = id => ui.state.accounts.find(a => a.id === id);
// Glides, FLIPs, ghosts and the theme wipe run only with Animasi: Penuh; menus and dialogs also close with a short fade in Hemat.
const reducedMotion = () => motionMode !== 'penuh';
const noMotion = () => motionMode === 'mati';

let asking = false;
let toast = 0;
/** Short message in the bottom bar. Lasting warnings (pending deletion) are not messages. */
export function say(text) {
  clearTimeout(toast);
  update({ status: { text, seq: ui.status.seq + 1 } });
  if (!text) return;
  const clear = () => update({ status: { text: '', seq: ui.status.seq } });
  toast = setTimeout(() => {
    const node = $('status');
    if (!node || reducedMotion()) return clear();
    gsap.to(node, TOAST_OUT);
    toast = setTimeout(() => { clear(); gsap.set(node, { clearProps: 'transform,opacity' }); }, 260);
  }, 2800);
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
let shownBefore = [];
/** What decides which cards are where; column widths are left out (a resize writes them itself). */
const layoutKey = view => JSON.stringify([view.preset, view.maximized, G.shownIds(view)]);
let drawnLayout = '';
const cardNodes = () => [...document.querySelectorAll('#grid .card')];

// Anything that measures a card must wait: a transform in flight would put the native panel in the wrong place.
let settling = Promise.resolve();
/** Resolves when the tweens end. The timer covers a window that is not being painted: they are then finished at once. */
function settle(tweens, ms) {
  const done = Promise.race([Promise.all(tweens.map(t => new Promise(end => { t.then(() => end()); }))), new Promise(end => setTimeout(end, ms))])
    .then(() => { for (const t of tweens) t.progress(1); });
  settling = Promise.all([settling, done]);
  return done;
}

/** A leaving element lives on as an inert copy, so the real one goes at once: the action never waits for
 *  the effect, and the effect cannot bring a closed panel back. */
export function ghostOut(node, vars = SWAP_OUT) {
  if (!node || reducedMotion()) return;
  const box = node.getBoundingClientRect();
  if (!box.width) return;
  const copy = node.cloneNode(true);
  for (const n of [copy, ...copy.querySelectorAll('*')]) for (const name of ['id', 'data-account', 'data-do', 'data-id', 'data-flip-id']) n.removeAttribute(name);
  copy.classList.add('exit-copy');
  copy.inert = true;
  copy.setAttribute('aria-hidden', 'true');
  Object.assign(copy.style, { position: 'fixed', left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px`, margin: '0' });
  document.body.append(copy);
  const tween = gsap.to(copy, { ...vars, onComplete: () => copy.remove() });
  setTimeout(() => { tween.kill(); copy.remove(); }, vars.duration * 1000 + 300);
}

/** Draw the grid from the state. With `animate`: cards that leave fade out, cards that stay glide to their new
 *  place, new ones are dealt in. The native panels must be frozen for that. */
function renderGrid(animate = false) {
  const view = ui.state.view;
  const ids = G.shownIds(view);
  drawn = JSON.stringify(view);
  drawnLayout = layoutKey(view);
  const move = animate && !reducedMotion();
  const old = move ? cardNodes() : [];
  const before = old.length ? Flip.getState(old) : null;
  for (const node of old) if (!ids.includes(node.dataset.account)) ghostOut(node);
  const was = new Set(old.map(n => n.dataset.account));
  const active = document.activeElement?.closest?.('#grid .card');
  const focus = active && { id: active.dataset.account, act: document.activeElement.dataset.do };
  const enter = entranceDelays(ids); // kept up to date even when the theme's motion replaces it
  update({ grid: { view, ids, enter: move ? {} : enter, shape: G.shape(view) } });
  // A panel added below the visible rows would go unseen: scroll to it (not on the first draw).
  const added = ids.filter(id => !shownBefore.includes(id));
  if (shownBefore.length && added.length) $('grid').querySelector(`.card[data-account="${added.at(-1)}"]`)?.scrollIntoView({ block: 'nearest' });
  shownBefore = ids;
  if (focus) {
    // Moving a focused node in the DOM drops the focus: put it back.
    const card = document.querySelector(`#grid .card[data-account="${focus.id}"]`);
    (card?.querySelector(focus.act ? `[data-do="${focus.act}"]` : '.title') ?? card?.querySelector('.title'))?.focus();
  }
  if (!move) return Promise.resolve();
  const nodes = cardNodes();
  const kept = nodes.filter(n => was.has(n.dataset.account)), fresh = nodes.filter(n => !was.has(n.dataset.account));
  const tweens = [];
  if (before && kept.length) tweens.push(Flip.from(before, { ...FLIP, targets: kept }));
  if (fresh.length) tweens.push(dealCards(fresh));
  if (!tweens.length) return Promise.resolve();
  return settle(tweens, 1500).then(() => { gsap.set(cardNodes(), { clearProps: 'transform,opacity,width,height' }); });
}

/** Page notices and agent activity alone must not redraw the grid or re-place the panels. */
const LIVE_ONLY = new Set(['notices', 'busy', 'needsUser', 'stopped', 'agentsStopped']);
const signature = s => JSON.stringify(s, (key, value) => (LIVE_ONLY.has(key) ? undefined : value));
let rendered = '';

function render() {
  rendered = signature(ui.state);
  if (ui.hpPanel && !hpList().includes(ui.hpPanel)) closePanelScreen();
  // Any change of the layout glides, also one that comes from a closed dialog or from an agent.
  if (!ui.frozen && !motion && ui.grid && drawnLayout !== layoutKey(ui.state.view) && startGlide()) return paint();
  paint();
  if (!ui.frozen && !motion) {
    renderGrid();
    // As in runGlide: the native panels come back on top of the stills first. Dropping the stills
    // before would show "Memuat panel…" on every card until its panel is placed, e.g. after a dialog.
    place().then(() => { if (!ui.frozen && !motion) update({ stills: {} }); });
  }
}

// ---------- native panel placement ----------
let queue = Promise.resolve();
/** Tell the app where each native panel goes. Calls are serialised so an older layout never wins. */
function place() {
  queue = queue.then(async () => {
    await settling;
    const places = {};
    const tooSmall = new Set();
    // Every tool but Akun is a room that covers the grid: an empty list hides the native panels.
    if (PHONE) {
      // One panel at a time, in the screen's body; none under the ⋯ sheet or while the screen moves.
      const a = account(ui.hpPanel), body = document.querySelector('#hp-panel .body');
      if (!ui.frozen && !ui.hpHold && !ui.hpSheet && ui.tab === 'accounts' && a && !a.asleep && body && hpList().includes(a.id)) {
        const r = body.getBoundingClientRect();
        places[a.id] = { x: r.x, y: r.y, w: r.width, h: r.height, clip: null };
      }
    } else if (!ui.frozen && ui.tab === 'accounts') {
      const wanted = new Set(G.shownIds(ui.state.view));
      // The grid scrolls but a native panel does not clip itself: each one is cut to the grid's visible box.
      const grid = $('grid'), box = grid.getBoundingClientRect();
      const left = box.left + grid.clientLeft, top = box.top + grid.clientTop, right = left + grid.clientWidth, bottom = top + grid.clientHeight;
      for (const section of document.querySelectorAll('#grid .card')) {
        const a = account(section.dataset.account);
        if (!a || a.asleep || !wanted.has(a.id)) continue;
        const r = section.querySelector('.body').getBoundingClientRect();
        if (r.width < 24 || r.height < 24) { tooSmall.add(a.id); continue; }
        const l = Math.max(r.left, left), t = Math.max(r.top, top), rr = Math.min(r.right, right), bb = Math.min(r.bottom, bottom);
        if (rr - l < 1 || bb - t < 1) continue; // scrolled out of sight: not listed, so the app hides it
        places[a.id] = { x: r.x, y: r.y, w: r.width, h: r.height, clip: [l - r.x, t - r.y, rr - r.x, bb - r.y] };
      }
      update({ tooSmall });
    }
    await invoke('place_panels', { places });
    const fresh = Object.keys(places).filter(id => !ui.placed.has(id));
    if (fresh.length) update({ placed: new Set([...ui.placed, ...fresh]) });
  }).catch(problem);
  return queue;
}

// ---------- phone panel screen (HP 02) ----------
/** The panels the phone screen steps through: the ones in the view, in its order. */
export const hpList = () => G.shownIds(ui.state?.view ?? { panels: [] });

/** The screen gets a history entry, so Android's Back (which goes back in the app's page) closes it. */
function openPanelScreen(id) {
  if (!ui.hpPanel) history.pushState({ hp: true }, '');
  update({ hpPanel: id, hpHold: true, hpSheet: false, openRow: null }); // <PanelScreen> releases the hold when it is in
}
export function closePanelScreen() {
  if (history.state?.hp) history.back(); else onPanelBack();
}
function onPanelBack() {
  if (!ui.hpPanel) return;
  update({ hpPanel: null, hpSheet: false, hpHold: false });
  place();
}
/** Called by <PanelScreen> once its entrance or a sheet's exit is over: the native panel may show again. */
export function releasePanel(patch = {}) {
  update({ hpHold: false, ...patch });
  return place();
}
/** Swipe: the head and body slide out, the next live panel slides in from the other side. */
export async function stepPanel(dir) {
  const list = hpList(), i = list.indexOf(ui.hpPanel);
  if (list.length < 2 || i < 0 || ui.hpHold) return;
  update({ hpHold: true });
  await place();
  await gsap.to('#hp-panel .hp__swap', { x: -40 * dir, opacity: 0, duration: fullDur(0.16), ease: 'power2.in' });
  update({ hpPanel: list[(i + dir + list.length) % list.length] });
  await gsap.fromTo('#hp-panel .hp__swap', { x: 40 * dir, opacity: 0 }, { x: 0, opacity: 1, duration: fullDur(0.32), ease: 'expo.out', clearProps: 'transform,opacity' });
  await releasePanel();
}

/** Scrolling moves every card: place again at most once per frame and keep at most one call waiting. */
let placeBusy = false, placeDirty = false, scrollFrame = 0;
function placeSoon() {
  if (placeBusy) { placeDirty = true; return; }
  placeBusy = true;
  place().finally(() => { placeBusy = false; if (placeDirty) { placeDirty = false; placeSoon(); } });
}
function onGridScroll() {
  if (scrollFrame) return;
  scrollFrame = requestAnimationFrame(() => { scrollFrame = 0; if (ui.state && !ui.frozen && !motion) placeSoon(); });
}

let refreshing = null, again = false, forced = false;
/** Only panels that are in the grid can stay selected. */
function pruneSelection() {
  const inGrid = new Set(ui.state?.view.panels ?? []);
  for (const id of [...ui.selected]) if (!inGrid.has(id)) ui.selected.delete(id);
}

/** `force` redraws even when nothing changed, e.g. to bring the native panels back after a dialog. */
export function refresh(force = false) {
  forced ||= force;
  if (refreshing) { again = true; return refreshing; }
  refreshing = (async () => {
    do {
      again = false;
      const next = await invoke('get_state');
      if (again) continue; // asked again meanwhile: this answer may be older than the change, never draw it
      ui.state = next;
      syncStillSessions(next.accounts);
      pruneSelection();
      // An agent deleted the account whose menu is open: the menu goes with it and must release the panels.
      if (ui.menu?.id && !account(ui.menu.id)) closeMenu(); // not awaited: it refreshes too
      if (forced || signature(ui.state) !== rendered) { forced = false; render(); }
      else paint();
      if (ui.tab === 'agents') await loadLog();
    } while (again);
  })().catch(problem).finally(() => { refreshing = null; });
  return refreshing;
}

async function loadLog() { update({ log: await invoke('get_agent_log') }); }

// ---------- layout motion (FLIP) ----------
// Native panels cannot move with HTML, so cards move while the panels are swapped for still pictures.
let motion = null; // set while cards are gliding; the grid is then drawn only by runGlide()

async function runGlide() {
  if (!ui.frozen) await freeze();
  do {
    if (asking) return; // a dialog owns the frozen grid now; closing it redraws everything
    await renderGrid(true);
  } while (drawn !== JSON.stringify(ui.state.view)); // the layout changed again while moving
  if (asking) return;
  motion = null;
  update({ frozen: false });
  await place(); // the native panels come back on top of the stills first, so nothing blinks
  if (!ui.frozen && !motion) update({ stills: {}, moving: false });
}

/** Call before the next render(): from here on the old grid stays on screen until runGlide() replaces it. */
function startGlide() {
  if (motion) return true; // the running glide picks the new layout up
  if (asking || reducedMotion() || !ui.grid) return false;
  ui.moving = true;
  let run;
  motion = run = Promise.resolve().then(runGlide).catch(problem).finally(() => {
    if (motion !== run && motion !== null) return;
    motion = null;
    if (!asking && !drag && !marquee?.active && ui.frozen) { ui.moving = false; unfreeze(); } // never stay frozen after a failure
    else if (ui.moving && !ui.frozen) update({ moving: false });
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
  pruneSelection();
  const gliding = glide && startGlide();
  if (!gliding && ui.frozen && !asking && !motion) ui.frozen = false;
  render();
  await invoke('set_view', { view });
  await refresh();
}

/** Still pictures belong to one live panel session, not to the reusable account id. */
const lastStills = new Map();
const stillSessions = new Map();
let localSession = 0;
const stillKey = a => a ? `${a.id}:${a.sessionId ?? stillSessions.get(a.id) ?? ''}` : '';
export const stillFor = a => ui.stills[stillKey(a)];
function forgetStill(id) {
  const prefix = `${id}:`;
  for (const key of lastStills.keys()) if (key.startsWith(prefix)) lastStills.delete(key);
  for (const key of Object.keys(ui.stills)) if (key.startsWith(prefix)) delete ui.stills[key];
  stillSessions.delete(id);
  ui.placed.delete(id);
}
function syncStillSessions(accounts) {
  const live = new Set(accounts.filter(a => a.live).map(a => a.id));
  for (const id of new Set([...stillSessions.keys(), ...ui.placed])) if (!live.has(id)) forgetStill(id);
  for (const a of accounts) {
    if (!a.live) continue;
    const next = a.sessionId ?? stillSessions.get(a.id) ?? `shell-${++localSession}`;
    if (stillSessions.get(a.id) !== next) {
      forgetStill(a.id);
      stillSessions.set(a.id, next);
    }
  }
}

/** Native panels draw above all HTML, so swap them for still pictures while something must cover them. */
async function freeze() {
  await queue;
  const pictures = await invoke('snapshot_panels').catch(() => ({}));
  for (const [id, picture] of Object.entries(pictures)) {
    const a = account(id), key = stillKey(a);
    if (a?.live && key) lastStills.set(key, picture);
  }
  const stills = {};
  for (const id of G.shownIds(ui.state.view)) {
    const a = account(id), key = stillKey(a);
    if (!a?.live || !key) continue;
    if (lastStills.has(key)) stills[key] = lastStills.get(key);
  }
  update({ stills });
  await Promise.all([...document.querySelectorAll('#grid .card .body img')].map(image => image.decode().catch(() => {})));
  await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  update({ frozen: true });
  await place();
}

// ---------- card menu ----------
// A native panel would hide a menu drawn over it, so the menu freezes the panels exactly as a dialog does.
let menuClosing = null;
/** Set by <PopMenu>: its closing animation. */
let animateMenuOut = async () => {};
export function connectMenu(fn) { animateMenuOut = fn; }

async function openMenu(menu) {
  await motion; // a press while the cards still glide must not be lost
  if (asking || drag || marquee?.active || motion || $('dialog').open) return;
  asking = true; // no glide, redraw or dialog may bring the panels back over the menu
  await freeze().catch(error => { asking = false; ui.frozen = false; throw error; });
  update({ menu: { ...menu, key: performance.now() } });
  // an agent removed the card meanwhile
  if ((menu.id && !account(menu.id)) || (menu.anchor && !document.querySelector(menu.anchor))) await closeMenu();
}

const toggleMenu = menu => (ui.menu ? closeMenu({ focus: true }) : openMenu(menu));

async function openContextMenu(id, x, y, kind = 'context') {
  await motion;
  if (drag || marquee?.active || motion || $('dialog').open) return;
  if (ui.menu) {
    // Already frozen for an open menu: reposition smoothly without unfreezing.
    update({ menu: { id, kind, x, y, key: performance.now() } });
    return;
  }
  await openMenu({ id, kind, x, y });
}

/** Resolves once the panels are on their way back; `focus` returns to the button that opened the menu. */
export function closeMenu({ focus = false } = {}) {
  if (!ui.menu) return menuClosing ?? Promise.resolve();
  if (focus && ui.menu.anchor) document.querySelector(ui.menu.anchor)?.focus();
  menuClosing ??= (async () => {
    // The timer covers a window that is not being painted.
    if (!noMotion()) await Promise.race([animateMenuOut(), new Promise(done => setTimeout(done, 200))]);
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
let managing = false; // the account manager is open: its dialogs ride on top of it and must not unfreeze the panels
async function ask(spec) {
  if ((asking && !managing) || $('dialog').open) return;
  asking = true;
  const opener = document.activeElement;
  await freeze().catch(error => { asking = managing; ui.frozen = managing; throw error; });
  update({ dialog: { title: '', text: '', fields: [], ok: 'OK', danger: false, ...spec, opener, key: performance.now() }, dialogError: '' });
  $('dialog').showModal();
  // For a destructive confirmation the safe button gets the focus.
  (spec.danger && !spec.fields?.length ? $('dialog-cancel') : $('dialog-fields').querySelector('input, select, textarea') ?? $('dialog-ok')).focus();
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
    if (!noMotion()) await Promise.race([animateOut(), new Promise(done => setTimeout(done, 300))]);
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
  // Pasted cookies do not stay behind in the closed dialog.
  for (const box of $('dialog').querySelectorAll('textarea')) box.value = '';
  asking = managing;
  ui.frozen = managing;
  await refresh(true);
}

/** Bantuan: Tentang RJ Tools and Cara penggunaan in the shared dialog, so the panels hide behind it as for any dialog. */
function openHelp(tab, section) {
  return ask({ title: 'Bantuan', ok: 'Tutup', info: true, wide: true, fields: [{ name: 'help', type: 'help', tab, section }], submit: async () => {} });
}

// ---------- account manager ----------
/** "Tidurkan tab tersembunyi": hidden platform tabs stop using CPU and memory, and wake when picked or used by an agent. */
const SLEEP_AFTER = [['0', 'Mati'], ['1', 'Setelah 1 menit'], ['5', 'Setelah 5 menit'], ['15', 'Setelah 15 menit'], ['30', 'Setelah 30 menit']].map(([value, label]) => ({ value, label }));
const PILL = { aktif: ['Siap', 'good'], tidur: ['Tidur', 'plain'], memuat: ['Memuat', 'warn'], agent: ['Dipakai agent', 'info'], perlu: ['Perlu Anda', 'warn'], dihentikan: ['Dihentikan', 'bad'] };
/** An account's state as [text, tone, key], the same words on its card and in Kelola akun. */
export function pill(a) {
  const key = a.agent.stopped ? 'dihentikan' : a.asleep ? 'tidur' : !a.live ? 'memuat' : a.agent.busy ? 'agent' : a.agent.needsUser ? 'perlu' : 'aktif';
  return [...PILL[key], key];
}
const MGR_ROW = 40;
export { MGR_ROW };
export function categoryName(id) { return ui.state?.categories.find(c => c.id === id)?.name ?? ''; }

/** The accounts the manager shows now: filtered, then sorted (numbers inside names sort as numbers). */
export function mgrRows() {
  const m = ui.mgr, q = m.search.trim().toLowerCase();
  const key = { name: a => a.label, platform: a => a.siteName, category: a => categoryName(a.category) }[m.sort] ?? (a => a.label);
  const same = (x, y) => x.localeCompare(y, 'id', { numeric: true, sensitivity: 'base' });
  // One row per account (its first tab carries the account's id); the platform filter keeps accounts with a tab there.
  const tabs = a => ui.state.accounts.filter(t => t.account === a.account);
  return ui.state.accounts
    .filter(a => a.id === a.account)
    .map(a => ({ ...a, tabList: tabs(a), siteName: tabs(a).map(t => t.siteName).join(', '), sites: tabs(a).map(t => t.site), live: tabs(a).some(t => t.live) }))
    .filter(a => (!m.platform || a.sites.includes(m.platform)) && (!m.category || (m.category === '-' ? !a.category : a.category === m.category)) && (!q || `${a.label} ${a.username ?? ''} ${a.siteName}`.toLowerCase().includes(q)))
    .sort((x, y) => same(key(x), key(y)) || same(x.label, y.label));
}

const mgr = patch => update({ mgr: { ...ui.mgr, ...patch } });
const selection = () => ui.state.accounts.filter(a => ui.mgr.sel.has(a.id));

async function openManager() {
  if (asking || $('dialog').open || managing) return;
  asking = true; managing = true;
  await freeze().catch(error => { asking = managing = false; ui.frozen = false; throw error; });
  mgr({ open: true, view: 'list', shown: {} });
  $('manager').showModal();
}
export function closeManager() { if (managing && $('manager').open) $('manager').close(); }
export function cancelManager(event) { event.preventDefault(); if (!$('dialog').open) closeManager(); }
export async function managerClosed() {
  if (!managing) return;
  managing = false; asking = false; ui.frozen = false;
  mgr({ open: false, shown: {} });
  await refresh(true);
}

/** Changes made in the manager: draw them, forget ids that are gone, and say in one line what happened. */
async function mgrDone(text, report) {
  await refresh(true);
  const ids = new Set(ui.state.accounts.map(a => a.id));
  mgr({ sel: new Set([...ui.mgr.sel].filter(id => ids.has(id))) });
  const failed = report?.failed ?? [];
  say(text);
  if (failed.length) problem(`${failed.length} akun gagal: ${failed.slice(0, 3).map(f => `${f.label} (${f.error})`).join('; ')}${failed.length > 3 ? '; ...' : ''}`);
}

function hideLater(id) {
  setTimeout(() => { if (ui.mgr.shown[id] !== undefined) { const shown = { ...ui.mgr.shown }; delete shown[id]; mgr({ shown }); } }, 30000);
}

async function copyPassword(id) {
  const text = await invoke('reveal_password', { id });
  await navigator.clipboard.writeText(text);
  say('Password disalin. Clipboard dibersihkan otomatis dalam 30 detik, tetapi Riwayat Clipboard Windows (Win+V) atau sinkron clipboard bisa menyimpannya.');
  setTimeout(async () => {
    // Only wipe what is still our password; if the clipboard cannot be read, wipe anyway (a secret must not linger).
    try { if ((await navigator.clipboard.readText()) !== text) return; } catch { /* cannot read: wipe */ }
    try { await navigator.clipboard.writeText(''); } catch { /* window closed */ }
  }, 30000);
}

function credentialsDialog(a) {
  return ask({
    title: `Data akun: ${a.label}`, ok: 'Simpan',
    text: 'Password disimpan terenkripsi di PC ini (Windows DPAPI) dan tidak dikirim lewat MCP/agent RJ Tools, log, atau panel lain. Program atau agent lain yang berjalan sebagai pengguna Windows yang sama tetap bisa membuka data terenkripsi itu. Kosongkan kolom password untuk tidak mengubahnya.',
    fields: [
      { name: 'name', label: 'Nama akun', value: a.label, max: 60 },
      { name: 'username', label: 'Username atau email (opsional)', value: a.username ?? '', max: 120 },
      { name: 'password', type: 'password', label: a.hasPassword ? 'Password baru (kosong = tetap)' : 'Password (opsional)', max: 256 },
      ...(a.hasPassword ? [{ name: 'clear', type: 'check', label: 'Hapus password yang tersimpan' }] : []),
    ],
    submit: async v => {
      if (v.name.trim() !== a.label) await invoke('rename_account', { id: a.id, label: v.name });
      await invoke('save_credentials', { id: a.id, username: v.username, password: v.clear ? '' : (v.password || null) });
      await mgrDone(`Data "${v.name.trim()}" disimpan.`);
    },
  });
}

function pickDialog({ title, text, label, options, ok, submit }) {
  return ask({ title, ok, text, fields: [{ name: 'pick', label, options }], submit: async v => submit(v.pick) });
}

const mgrActions = {
  'mgr-open': openManager,
  'mgr-close': closeManager,
  'mgr-view': (_, id) => mgr({ view: id }),
  'mgr-toggle': (_, id) => { const sel = new Set(ui.mgr.sel); sel.has(id) ? sel.delete(id) : sel.add(id); mgr({ sel }); },
  'mgr-all': () => { const rows = mgrRows(); const all = rows.length && rows.every(a => ui.mgr.sel.has(a.id)); mgr({ sel: all ? new Set() : new Set(rows.map(a => a.id)) }); },
  'mgr-clear': () => mgr({ sel: new Set() }),
  'mgr-pw-show': async (_, id) => {
    if (ui.mgr.shown[id] !== undefined) { const shown = { ...ui.mgr.shown }; delete shown[id]; return mgr({ shown }); }
    const text = await invoke('reveal_password', { id });
    mgr({ shown: { ...ui.mgr.shown, [id]: text } });
    hideLater(id);
  },
  'mgr-pw-copy': (_, id) => copyPassword(id),
  'mgr-edit': (a) => credentialsDialog(a),
  'mgr-open-panels': async () => {
    const ids = [...ui.mgr.sel];
    if (!ids.length) return;
    // What is already in the grid counts: without it, one account too many fails the whole lot.
    const room = Math.max(0, ui.state.maxInGrid - ui.state.view.panels.length);
    closeManager();
    await new Promise(done => setTimeout(done, 400));
    await setView(ids.slice(0, room).reduce(restored, ui.state.view), { glide: true });
    say(ids.length > room ? `${room} panel dibuka (batas grid ${ui.state.maxInGrid} panel);${ids.length - room} akun lain tidak dibuka.` : `${ids.length} panel dibuka.`);
  },
  'mgr-rename': () => {
    const picked = selection();
    if (!picked.length) return;
    return ask({
      title: `Ubah nama ${picked.length} akun`, ok: 'Ubah nama',
      text: 'Pakai {n} untuk nomor urut (1, 2, 3 ...) menurut urutan di tabel, misalnya akun-{n}. Nama lama diganti.',
      fields: [{ name: 'pattern', label: 'Pola nama', value: 'akun-{n}', max: 60 }],
      submit: async v => {
        const ids = mgrRows().filter(a => ui.mgr.sel.has(a.id)).map(a => a.id);
        const report = await invoke('rename_accounts', { ids, pattern: v.pattern });
        await mgrDone(`${report.done} akun diganti namanya.`, report);
      },
    });
  },
  'mgr-category': () => {
    const picked = selection();
    if (!picked.length) return;
    return pickDialog({
      title: `Ubah kategori ${picked.length} akun`, ok: 'Ubah kategori', label: 'Kategori',
      options: [{ value: '', label: 'Tanpa kategori' }, ...ui.state.categories.map(c => ({ value: c.id, label: c.name }))],
      submit: async category => { const report = await invoke('set_accounts_category', { ids: [...ui.mgr.sel], category: category || null }); await mgrDone(`${report.done} akun diubah kategorinya.`, report); },
    });
  },
  'mgr-delete': () => {
    const picked = selection();
    if (!picked.length) return;
    const open = picked.filter(a => a.live).length;
    return ask({
      title: `Hapus ${picked.length} akun?`, ok: 'Hapus akun', danger: true,
      text: `${picked.length} akun dihapus dari daftar${open ? `; ${open} panel yang terbuka ikut ditutup` : ''}. Secara bawaan sesi login dan data panelnya tetap tersimpan di PC ini (tidak bisa dipakai lagi dari RJ Tools). Centang kotak di bawah hanya bila sesi juga harus dihapus; itu tidak bisa dibatalkan.`,
      fields: [{ name: 'drop', type: 'check', label: 'Hapus juga sesi login dan data panelnya dari PC ini' }],
      submit: async v => {
        const report = await invoke('delete_accounts', { ids: picked.map(a => a.id), dropSessions: Boolean(v.drop) });
        await mgrDone(`${report.removed} akun dihapus${v.drop ? (report.sessionsRemain ? '; sebagian data sesi belum terhapus dari disk' : ' beserta sesinya') : ', sesi tetap tersimpan di PC'}.`);
      },
    });
  },
};

// ---------- platforms ----------
/** The Platform room's form. `id` null adds one; the new one is then the open item. */
export async function saveSite(id, v) {
  const records = { loginDomains: v.loginDomains, termsUrl: v.termsUrl, checkedOn: v.checkedOn, uploadFolders: v.uploadFolders, agentMax: v.agentMax };
  const saved = await invoke('save_site', { id, name: v.name, address: v.address, domains: v.domains, records });
  say(`Platform "${v.name.trim()}" disimpan.`);
  await refresh();
  update({ pick: { ...ui.pick, sites: saved } });
}

/** Skrip room: let a typing step type a Bahan, or what was recorded again. */
export async function bindStep(id, index, material) {
  await invoke('bind_step', { id, index, material: material || null });
  say(material ? 'Langkah ini sekarang mengetik Bahan.' : 'Langkah ini kembali mengetik teks rekaman.');
  await refresh();
}

/** The accounts a dialog of checkboxes (`acc:<id>`) names. */
const checkedAccounts = values => Object.keys(values).filter(k => k.startsWith('acc:')).map(k => k.slice(4));
const accountChecks = () => ui.state.accounts.map(a => ({ name: `acc:${a.id}`, label: a.label, type: 'check' }));
/** When a schedule runs: shared by every kind. */
const REPEAT_FIELDS = () => [
  { name: 'time', label: 'Jam (JJ:MM)', max: 5, placeholder: '08:00' },
  { name: 'repeat', label: 'Ulang', options: [{ value: 'harian', label: 'Tiap hari' }, { value: 'mingguan', label: 'Tiap minggu, pada hari di bawah' }, { value: 'jam', label: 'Tiap beberapa jam, mulai jam di atas' }], value: 'harian' },
  { name: 'day', label: 'Hari (untuk tiap minggu)', options: DAYS.map((label, i) => ({ value: String(i), label })), value: '1' },
  { name: 'every', label: 'Tiap berapa jam (untuk tiap beberapa jam)', max: 2, value: '6' },
];
export const DAYS = ['Minggu', 'Senin', 'Selasa', 'Rabu', 'Kamis', 'Jumat', 'Sabtu'];
async function addSchedule(kind, target, accounts, v) {
  await invoke('add_schedule', { kind, target, accounts, time: v.time, repeat: v.repeat, day: Number(v.day), every: Number(v.every) || 0 });
  say('Jadwal disimpan.');
  await refresh();
}
function runDialog(kind, target) {
  const rec = kind === 'rekaman';
  const list = rec ? ui.state.recordings : ui.state.tables;
  if (!list.length) throw new Error(rec ? 'Belum ada skrip rekaman. Rekam dulu di Skrip.' : 'Belum ada tabel. Tambah tabel dulu di Data.');
  return ask({
    title: rec ? 'Jalankan skrip rekaman' : 'Ambil tabel Data', ok: 'Jalankan',
    text: rec ? 'Langsung diputar di akun yang dicentang. Panelnya harus terbuka dan aktif. Hasilnya tercatat di Tugas.' : 'Tabel diambil ulang dari halaman akunnya sekarang. Hasilnya tercatat di Tugas.',
    fields: [{ name: 'target', label: rec ? 'Skrip rekaman' : 'Tabel', options: list.map(x => ({ value: x.id, label: x.name })), value: target ?? list[0].id }, ...(rec ? accountChecks() : [])],
    submit: async v => {
      await invoke('add_task', { title: '', account: null, run: { kind, target: v.target, accounts: rec ? checkedAccounts(v) : [] } });
      say('Tugas berjalan. Lihat statusnya di Antrean.');
      await refresh();
    },
  });
}
/** Run a workflow now (`schedule` false) or on a schedule, in the checked accounts. */
function workflowDialog(schedule, target) {
  const list = ui.state.workflows ?? [];
  if (!list.length) throw new Error('Belum ada workflow. Buat dulu di Workflow.');
  return ask({
    title: schedule ? 'Jadwalkan workflow' : 'Jalankan workflow', ok: schedule ? 'Simpan' : 'Jalankan',
    text: schedule ? 'Pada jam ini, workflow berjalan di akun yang dicentang. Panelnya harus terbuka dan aktif saat itu.' : 'Langsung berjalan di akun yang dicentang. Panelnya harus terbuka dan aktif. Hasilnya tercatat di Tugas.',
    fields: [{ name: 'target', label: 'Workflow', options: list.map(w => ({ value: w.id, label: w.name })), value: target ?? list[0].id }, ...(schedule ? REPEAT_FIELDS() : []), ...accountChecks()],
    submit: async v => {
      const accounts = checkedAccounts(v);
      if (!accounts.length) throw new Error('Centang minimal satu akun.');
      if (schedule) return addSchedule('workflow', v.target, accounts, v);
      await invoke('run_workflow', { id: v.target, accounts });
      say('Workflow berjalan. Lihat kemajuannya di canvas atau di Tugas.');
      await refresh();
    },
  });
}
export const runWorkflowDialog = id => workflowDialog(false, id);
/** A new workflow opens in the editor at once. */
async function openNewWorkflow(id, text) {
  await refresh();
  update({ pick: { ...ui.pick, workflow: id } });
  await showTab('workflow');
  say(text);
}
/** Leave the editor; with unsaved changes only after a yes. */
export function closeWorkflow(dirty) {
  const close = async () => update({ pick: { ...ui.pick, workflow: '' } });
  if (!dirty) return close();
  return ask({ title: 'Tinggalkan tanpa menyimpan?', ok: 'Tinggalkan', danger: true, text: 'Perubahan sejak Simpan terakhir hilang.', submit: close });
}

// ---------- scripts ----------
/** Characters as the backend counts them: a surrogate pair is one. */
export const charCount = text => text.length - (text.match(/[\uD800-\uDBFF][\uDC00-\uDFFF]/g)?.length ?? 0);

async function scriptDialog(script) {
  const code = script ? await invoke('get_script', { id: script.id }) : '';
  return ask({
    title: script ? `Ubah skrip: ${script.name}` : 'Tambah skrip', ok: 'Simpan',
    text: 'Tempel skrip Anda (boleh berawalan javascript:). Skrip berjalan sebagai halaman yang sedang login di akun yang dipilih, hanya saat Anda menekan tombolnya. Skrip tempelan dari orang lain bisa mencuri sesi atau akun Anda: jangan tempel skrip yang tidak Anda baca dan percaya.',
    fields: [
      { name: 'name', label: 'Nama (muncul di tombol)', value: script?.name ?? '', max: 40 },
      { name: 'code', type: 'code', label: 'Isi skrip', value: code, placeholder: 'javascript:(function(){ ... })()' },
    ],
    submit: async v => {
      await invoke('save_script', { id: script?.id ?? null, name: v.name, code: v.code });
      say(`Skrip "${v.name.trim()}" disimpan.`);
    },
  });
}

/** One panel only: the one selected (exactly one), else the only one shown. The backend checks it again. */
/** Open panels in the grid: the ones the user picked, else all of them. `picked` says which it was. */
function targetPanels() {
  const open = G.shownIds(ui.state.view).filter(x => account(x)?.live && !account(x).asleep);
  const picked = open.filter(x => ui.selected.has(x));
  return { picked: picked.length > 0, targets: picked.length ? picked : open };
}

// ---------- Skrip rekaman ----------
async function recordStart() {
  await showTab('accounts');
  const { targets } = targetPanels();
  if (targets.length !== 1) throw new Error('Pilih satu panel dulu (menu panel, Pilih panel), lalu tekan Rekam. Rekaman diambil dari satu panel.');
  const target = account(targets[0]);
  await invoke('record_start', { account: target.id });
  say(`Merekam di "${target.label}". Lakukan langkahnya di panel itu, lalu tekan Selesai di bawah.`);
  await refresh();
}
function recordSave() {
  return ask({
    title: 'Simpan rekaman', ok: 'Simpan',
    text: 'Rekaman bisa berisi teks yang Anda ketik di panel. Disimpan terenkripsi untuk akun Windows ini, tidak dikirim ke mana pun, dan tidak bisa dilihat atau dijalankan agent. Kolom password tidak ikut terekam.',
    fields: [{ name: 'name', label: 'Nama rekaman', max: 40, placeholder: 'mis. Isi form harian' }],
    submit: async v => { await invoke('record_stop', { name: v.name }); say(`Rekaman "${v.name.trim()}" disimpan.`); },
  });
}
async function recordPlay(id) {
  await showTab('accounts');
  const r = ui.state.recordings.find(x => x.id === id);
  const { picked, targets } = targetPanels();
  if (!targets.length) throw new Error('Tidak ada panel terbuka untuk memutar rekaman.');
  const names = targets.map(x => `"${account(x).label}"`).join(', ');
  const run = async () => { await invoke('play_recording', { id, accounts: targets }); say(`Rekaman "${r.name}" diputar di ${targets.length} panel. Hasilnya muncul sebagai pesan.`); };
  if (picked) return run();
  return ask({ title: `Putar "${r.name}" di ${targets.length} panel?`, ok: 'Putar', text: `Tidak ada panel yang dipilih, jadi rekaman diputar di semua panel yang tampil: ${names}. Setiap langkah dijalankan sebagai Anda di akun itu.`, submit: run });
}

async function runScript(id) {
  const { picked, targets } = targetPanels();
  if (targets.length !== 1) throw new Error('Pilih satu panel dulu (menu panel, Pilih panel), lalu tekan tombol skrip. Skrip hanya jalan di satu panel.');
  const script = ui.state.scripts.find(x => x.id === id), target = account(targets[0]);
  const run = async () => { await invoke('run_script', { id, account: target.id }); say(`Skrip "${script.name}" dijalankan di "${target.label}".`); };
  if (picked) return run(); // the user picked this panel themselves
  // Nothing picked: the only panel shown is the target. Name it first, so a click never runs on a panel by surprise.
  return ask({
    title: `Jalankan "${script.name}" di "${target.label}"?`, ok: 'Jalankan',
    text: `Tidak ada panel yang dipilih, jadi skrip akan jalan di satu-satunya panel yang tampil: "${target.label}" (${target.origin}). Skrip berjalan sebagai halaman yang sedang login di akun itu dan bisa membaca atau mengubah apa pun di sana.`,
    submit: run,
  });
}

const selectedCategoryValue = () => (ui.category === 'all' || ui.category === 'uncategorized') ? '' : ui.category;
async function addDialog() {
  if (!ui.state.sites.length) { await showTab('sites'); return problem('Belum ada platform. Tambah dulu di tab Platform, lalu tambah akun.'); }
  return ask({
    title: 'Tambah akun', ok: 'Tambah',
    text: 'Satu akun = satu sesi login. Untuk dua akun Facebook, buat dua akun. Sesi tiap akun terpisah. Username dan password bersifat opsional; password disimpan terenkripsi di PC ini (Windows DPAPI) dan tidak dikirim lewat MCP/agent RJ Tools, log, atau panel lain, tetapi program atau agent lain yang berjalan sebagai pengguna Windows yang sama bisa membuka data terenkripsi itu. Tidak ada isi otomatis ke halaman: login tetap Anda ketik sendiri di panel. Kode (OTP) tidak disimpan.',
    fields: [
      { name: 'label', label: 'Nama atau email akun', max: 60 },
      { name: 'site', label: 'Platform', options: ui.state.sites.map(s => ({ value: s.id, label: s.name })) },
      // More platforms in the same session, opened as tabs (the one picked above is skipped).
      ...(ui.state.sites.length > 1 ? ui.state.sites.map(s => ({ name: `also:${s.id}`, type: 'check', label: `Buka juga ${s.name}` })) : []),
      { name: 'username', label: 'Username atau email (opsional)', max: 120 },
      { name: 'password', type: 'password', label: 'Password (opsional)', max: 256 },
      ...(ui.state.categories.length ? [{ name: 'category', label: 'Kategori', options: categoryOptions(), value: selectedCategoryValue() }] : []),
    ],
    submit: async v => {
      if (!v.label?.trim()) throw new Error('Isi nama atau email akun.');
      const id = await invoke('add_account', { site: v.site, label: v.label, address: '', domains: '', username: v.username || null, password: v.password || null });
      // The account exists now: failing here must not keep the dialog open, or a retry would add it twice.
      if (v.category) await invoke('set_account_category', { id, category: v.category }).catch(problem);
      for (const key of Object.keys(v).filter(k => k.startsWith('also:') && k.slice(5) !== v.site)) {
        await invoke('open_tab', { id, site: key.slice(5) }).catch(problem);
      }
      ui.state = await invoke('get_state');
      if (ui.state.view.panels.length < ui.state.maxInGrid) await invoke('set_view', { view: G.show(ui.state.view, id, ui.state.maxInGrid) });
      say(`Akun "${v.label.trim()}" ditambahkan.`);
    },
  });
}

/** One box to paste into, one button: the cookies go into the page this account has open. The app takes the
 *  address and the allowed domains from that panel, and refuses if its origin is no longer the one shown here.
 *  The pasted text is handed straight on: never kept in `ui`, shown, or logged. */
function cookieDialog(a) {
  if (!a) return;
  return ask({
    title: 'Impor cookie', ok: 'Impor',
    text: 'Tempel hanya cookie milik Anda atau yang berwenang Anda pakai. Cookie setara kunci akun, dan cookie yang sudah tertulis tidak bisa dibatalkan.',
    target: { label: a.label, origin: a.origin },
    fields: [{ name: 'cookies', type: 'cookies', label: 'Cookie' }],
    submit: async values => {
      if (!values.cookies.trim()) throw new Error('Kolom cookie masih kosong. Tempel cookie, lalu tekan Impor.');
      const result = await invoke('import_cookie_text', { id: a.id, origin: a.origin, text: values.cookies });
      ui.state = await invoke('get_state');
      say(`${result.written} cookie ditulis ke "${a.label}"${result.skipped ? `, ${result.skipped} dilewati` : ''}. Periksa panel untuk memastikan sudah login.`);
    },
  });
}

// ---------- Obrolan agent ----------
function applyChat(open) {
  document.body.classList.toggle('chat-open', open);
  update({ chat: open });
}
/** The grid narrows when the panel opens: the native panels wait behind still pictures meanwhile. */
async function toggleChat() {
  if (asking || drag || marquee?.active || motion) return;
  const open = !ui.chat;
  if (PHONE) return applyChat(open); // a sheet over the screen, nothing moves under it
  localStorage.setItem('rj-chat', open ? 'buka' : 'tutup');
  await freeze();
  applyChat(open);
  await unfreeze();
}

// ---------- sidebar ----------
function applyRail(mini) {
  mini &&= document.documentElement.dataset.device !== 'hp'; // a phone has no sidebar to fold
  document.body.classList.toggle('rail-mini', mini);
  update({ mini });
}
/** The native panels cannot follow a CSS transition: swap them for still pictures while the sidebar moves. */
async function toggleRail() {
  if (asking || drag || marquee?.active || motion) return;
  const mini = !ui.mini;
  localStorage.setItem('rj-rail', mini ? 'mini' : 'penuh');
  await freeze();
  const columns = [document.querySelector('.side'), document.querySelector('main')];
  const before = reducedMotion() ? null : Flip.getState(columns);
  applyRail(mini);
  if (before) await settle([Flip.from(before, { ...FLIP, targets: columns })], 900).then(() => gsap.set(columns, { clearProps: 'transform,width,height' }));
  await unfreeze();
}

/** The dock's tools, in order (Ctrl+1 to Ctrl+9). */
export const TOOLS = ['accounts', 'tasks', 'workflow', 'agents', 'scripts', 'materials', 'data', 'downloads', 'sites'];
/** Pengaturan > Umum, "Saat membuka platform": 'tab' shows it in the account's card, 'sel' in a new cell beside it. */
export const openPlatformIn = () => (localStorage.getItem('rj-open-platform') === 'sel' ? 'sel' : 'tab');

/** Switch tools. Into a room the panels are hidden before the room is drawn, or they would float over it
 *  for a frame; back to Akun the grid is drawn first and the panels placed on it. */
export async function showTab(name) {
  if (name === ui.tab) return;
  const room = name !== 'accounts';
  if (name === 'agents') loadLog().catch(problem);
  if (room) { ui.tab = name; await place(); }
  document.body.toggleAttribute('data-room', room);
  update({ tab: name });
  if (room) return gsap.fromTo('.side', { opacity: 0, y: 10 }, { opacity: 1, y: 0, duration: fullDur(0.35), ease: 'power3.out', clearProps: 'transform,opacity' });
  gsap.fromTo('#grid', { opacity: 0 }, { opacity: 1, duration: fullDur(0.3), ease: 'power2.out', clearProps: 'opacity' });
  renderGrid();
  await place();
}

// ---------- multi-select & sync ----------
function toggleSelect(id) {
  if (!id || !ui.state?.view.panels.includes(id)) return;
  const next = new Set(ui.selected);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  anchor = id;
  update({ selected: next });
}
let anchor = null; // where Shift+click starts its range
function selectRange(id) {
  const ids = G.shownIds(ui.state.view);
  const from = ids.indexOf(anchor), to = ids.indexOf(id);
  if (from < 0) return toggleSelect(id);
  update({ selected: new Set([...ui.selected, ...ids.slice(Math.min(from, to), Math.max(from, to) + 1)]) });
}

// ---------- one or many panels ----------
/** Minimize: out of the grid but still alive; the panels wait in the tray at the bottom. */
async function minimize(ids) {
  const targets = ids.filter(id => ui.state.view.panels.includes(id));
  if (!targets.length) return;
  for (const id of targets) minimizedAt.set(id, ui.state.view.panels.indexOf(id));
  await setView(targets.reduce(G.hide, ui.state.view), { glide: true });
}

function restored(view, id) {
  let next = G.show(view, id, ui.state.maxInGrid);
  const was = minimizedAt.get(id);
  if (was !== undefined && !view.panels.includes(id)) next = G.move(next, id, was - next.panels.indexOf(id));
  minimizedAt.delete(id);
  return next;
}

async function restoreAll() {
  const hidden = ui.state.accounts.filter(a => a.live && !ui.state.view.panels.includes(a.id)).map(a => a.id)
    .sort((a, b) => (minimizedAt.get(a) ?? Infinity) - (minimizedAt.get(b) ?? Infinity));
  const room = Math.max(0, ui.state.maxInGrid - ui.state.view.panels.length);
  if (!hidden.length) return;
  await setView(hidden.slice(0, room).reduce(restored, ui.state.view), { glide: true });
  if (hidden.length > room) say(`${room} panel dipulihkan (batas grid ${ui.state.maxInGrid} panel).`);
}

/** Closing only unloads panels: accounts and their saved data stay. One question covers all of them. */
function closePanels(ids, linked = 0) {
  const targets = ids.map(account).filter(a => a && (a.live || ui.state.view.panels.includes(a.id)));
  if (!targets.length) return;
  const one = targets.length === 1;
  const names = targets.map(a => a.label).join(', ');
  return ask({
    title: one ? `Tutup panel: ${targets[0].label}?` : `Tutup ${targets.length} panel?`, ok: one ? 'Tutup panel' : `Tutup ${targets.length} panel`, danger: true,
    text: `${linked ? `Kendali bersama aktif: ${linked} panel lain ikut tertutup. ` : ''}${one ? '' : `${names}. Akun dan data tersimpannya tidak dihapus. `}Memori panel dibebaskan. Cookie sesi dan data sementara situs hilang, sehingga akun bisa keluar sendiri; isian dan posisi halaman juga hilang. Untuk menghemat memori tanpa risiko itu, pakai "Tidurkan".`,
    submit: async () => {
      // Out of the layout first, and the cards off the screen at once: a card left behind shows
      // "Memuat panel…", and placing it would open the panel again.
      const open = targets.map(a => a.id).filter(id => account(id));
      if (open.some(id => ui.state.view.panels.includes(id))) await invoke('set_view', { view: open.reduce(G.hide, ui.state.view) });
      ui.state = await invoke('get_state');
      pruneSelection();
      for (const id of open) { minimizedAt.delete(id); forgetStill(id); }
      renderGrid(true); // the panels are frozen under the dialog, so only the HTML cards move
      const failed = [];
      for (const id of open) await invoke('close_panel', { id }).catch(error => failed.push(`${account(id)?.label ?? id}: ${error?.message ?? error}`));
      ui.state = await invoke('get_state');
      if (failed.length) throw new Error(failed.join(' · '));
      say(one ? 'Panel ditutup. Akun tetap tersimpan.' : `${open.length} panel ditutup. Akun tetap tersimpan.`);
    },
  });
}
const others = id => ui.state.view.panels.filter(p => p !== id);

/** The synced followers of a panel that leads (or of any synced panel while nobody leads yet): a control on the
 *  leader runs in them too. A control on a follower acts on that follower only. */
function followersOf(a) {
  const s = ui.state?.sync;
  if (!a || !s?.enabled || s.paused || !s.accounts.includes(a.id) || (s.leader && s.leader !== a.id)) return [];
  return s.accounts.filter(id => id !== a.id && s.statuses?.[id] === 'synced' && account(id));
}


const selectAll = () => update({ selected: new Set(G.shownIds(ui.state.view)) });

/** Where a minimized panel was, so restoring puts it back there. */
const minimizedAt = new Map();

function setsEqual(a, b) {
  if (a.size !== b.size) return false;
  for (const v of a) if (!b.has(v)) return false;
  return true;
}

const actions = {
  ...mgrActions,
  add: addDialog,
  'cookie-import-account': a => cookieDialog(a),
  'toggle-select': (_, id) => toggleSelect(id),
  'select-all-panels': selectAll,
  'clear-select': () => update({ selected: new Set() }),
  'minimize-selected': () => minimize([...ui.selected]),
  'close-selected': () => closePanels([...ui.selected]),
  'minimize-others': a => minimize(others(a.id)),
  'close-others': a => closePanels(others(a.id)),
  'restore-all': restoreAll,
  first: async a => setView(G.move(ui.state.view, a.id, -ui.state.view.panels.length), { glide: true }),
  last: async a => setView(G.move(ui.state.view, a.id, ui.state.view.panels.length), { glide: true }),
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
  'agent-stop': async a => { await invoke('stop_agents', { account: a.id }); say(`Agent dihentikan di "${a.label}".`); await refresh(); },
  'agent-resume': async a => { await invoke('resume_agents', { account: a.id }); say(`Agent dilanjutkan di "${a.label}".`); await refresh(); },
  'stop-all': async () => { await invoke('stop_agents', { account: null }); say('Semua agent dihentikan.'); await refresh(); },
  'resume-all': async () => { await invoke('resume_agents', { account: null }); say('Semua agent dilanjutkan.'); await refresh(); },
  'load-log': loadLog,
  // From a room (Perlu Anda, palette): back to Akun with this account's panel in the grid.
  goto: async a => {
    await showTab('accounts');
    if (!G.shownIds(ui.state.view).includes(a.id)) await actions.show(a);
    document.querySelector(`#grid .card[data-account="${a.id}"] .title`)?.focus();
  },
  rail: toggleRail,
  search: async () => {
    await showTab('accounts');
    if (ui.mini) await toggleRail();
    $('search').focus();
  },
  row: async (_, id) => {
    // On the PC the actions open as a menu beside the row, as in the FigCraft Akun screen; the phone keeps the open row of HP 01.
    if (!PHONE) return toggleMenu({ kind: 'row', id, anchor: `#accounts li[data-account="${id}"] .sitem` });
    update({ openRow: ui.openRow === id ? null : id });
    // In the narrow sidebar a row has no room for actions: open the sidebar first.
    if (ui.mini) { update({ openRow: id }); await toggleRail(); }
    document.querySelector(`#accounts li[data-account="${id}"] .sitem`)?.focus();
  },
  more: a => toggleMenu({ kind: 'card', id: a.id, anchor: `#grid .card[data-account="${a.id}"] [data-do="more"]` }),
  'category-menu': () => toggleMenu({ kind: 'category', anchor: '#category-filter', value: $('category-filter').value }),
  layouts: () => toggleMenu({ kind: 'layouts', anchor: '#layouts' }),
  'columns-menu': () => toggleMenu({ kind: 'columns', anchor: '#columns-btn', value: ui.state.view.preset }),
  'set-columns': async (_, id) => {
    const preset = `custom:${id}`;
    if (G.isPreset(preset)) await setView(G.withPreset(ui.state.view, preset), { glide: true });
  },
  'site-add': () => update({ pick: { ...ui.pick, sites: 'baru' } }),
  'set-ui': (_, id, d) => update({ [d.key]: id }),
  pick: (_, id, d) => update({ pick: { ...ui.pick, [d.room]: id } }),
  palette: () => toggleMenu({ kind: 'palette' }),
  chat: () => toggleChat(),
  'chat-menu': () => toggleMenu({ kind: 'chat-menu', anchor: '#chat-more' }),
  'chat-send': async () => {
    const box = $('chat-input');
    if (!box?.value.trim()) return;
    await invoke('chat_send', { text: box.value });
    box.value = '';
    box.style.height = '';
    await refresh();
  },
  'chat-stop': async () => { await invoke('chat_stop'); say('Agent bawaan berhenti sebelum langkah berikutnya.'); },
  'chat-clear': async () => { await invoke('chat_clear'); await refresh(); },
  'agent-settings': () => {
    const a = ui.state?.agentSettings ?? {};
    return ask({
      title: 'Pengaturan agent', ok: 'Simpan',
      text: 'Setiap perintah memakai kuota API berbayar dari akun penyedia Anda. API key disimpan terenkripsi di PC ini dan tidak pernah ditampilkan lagi.',
      fields: [
        { name: 'provider', label: 'Penyedia', value: a.provider ?? 'anthropic', options: [{ value: 'anthropic', label: 'Anthropic' }, { value: 'openai', label: 'Kompatibel OpenAI' }] },
        { name: 'baseUrl', label: 'Alamat dasar (kosong: alamat bawaan penyedia)', value: a.baseUrl ?? '', placeholder: 'https://api.contoh.com/v1', max: 500 },
        { name: 'model', label: 'Model', value: a.model ?? '', max: 200 },
        { name: 'maxSteps', label: 'Batas langkah', value: String(a.maxSteps ?? 40), max: 3 },
        { name: 'apiKey', label: a.keySet ? 'API key baru (kosong = tetap)' : 'API key', type: 'password', max: 500 },
        ...(a.keySet ? [{ name: 'clearKey', label: 'Hapus API key', type: 'check' }] : []),
      ],
      submit: async v => {
        await invoke('set_agent_settings', { provider: v.provider, baseUrl: v.baseUrl, model: v.model, maxSteps: Number(v.maxSteps), apiKey: v.apiKey || null, clearKey: v.clearKey === 'on' });
        await refresh();
        say('Pengaturan agent disimpan.');
      },
    });
  },
  needs: () => toggleMenu({ kind: 'needs', anchor: '#needs-btn' }),
  'task-menu': () => toggleMenu({ kind: 'add-task', anchor: '#task-add' }),
  'schedule-menu': () => toggleMenu({ kind: 'add-schedule', anchor: '#schedule-add' }),
  'task-recording': (_, id) => runDialog('rekaman', id),
  'task-data': (_, id) => runDialog('data', id),
  'schedule-data': () => {
    if (!ui.state.tables.length) throw new Error('Belum ada tabel. Tambah tabel dulu di Data.');
    return ask({
      title: 'Jadwalkan tabel Data', ok: 'Simpan', text: 'Tabel diambil ulang dari halaman akunnya pada jam ini. Panelnya harus terbuka saat itu.',
      fields: [{ name: 'target', label: 'Tabel', options: ui.state.tables.map(t => ({ value: t.id, label: t.name })), value: ui.state.tables[0].id }, ...REPEAT_FIELDS()],
      submit: v => addSchedule('data', v.target, [], v),
    });
  },
  'schedule-toggle': async (_, id) => { const paused = await invoke('toggle_schedule', { id }); say(paused ? 'Jadwal dijeda.' : 'Jadwal aktif lagi.'); await refresh(); },
  'material-add': () => ask({
    title: 'Tambah bahan', ok: 'Simpan',
    text: 'Teks: satu isian. Kumpulan: satu isian per baris, tiap akun mendapat baris berikutnya saat skrip mengetiknya. File: path lengkap file di PC ini (file tidak disalin). Jangan simpan kata sandi atau kode di sini.',
    fields: [
      { name: 'name', label: 'Nama', max: 60 },
      { name: 'kind', label: 'Jenis', options: [{ value: 'teks', label: 'Teks' }, { value: 'kumpulan', label: 'Kumpulan' }, { value: 'file', label: 'File' }], value: 'teks' },
      { name: 'value', label: 'Isi', type: 'code', value: '', placeholder: 'Teks, baris-baris kumpulan, atau C:\\Users\\Anda\\Pictures\\logo.png' },
    ],
    submit: async v => { await invoke('add_material', { name: v.name, kind: v.kind, value: v.value }); say('Bahan disimpan.'); await refresh(); },
  }),
  'material-import': async () => {
    const added = await invoke('import_materials');
    if (added) say(`${added} file dicatat di Bahan.`);
    await refresh();
  },
  'table-add': () => ask({
    title: 'Tambah tabel', ok: 'Ambil',
    text: 'Tabel diambil dari halaman yang sedang terbuka di panel akun itu, lalu disimpan dengan nama ini. Ambil ulang kapan saja, atau jadwalkan di Tugas.',
    fields: [
      { name: 'name', label: 'Nama tabel', max: 60, placeholder: 'mis. Daftar pesanan' },
      { name: 'account', label: 'Akun', options: ui.state.accounts.filter(a => a.live && !a.asleep).map(a => ({ value: a.id, label: a.label })), value: '' },
      { name: 'index', label: 'Tabel ke- (urutan di halaman)', max: 2, value: '1' },
    ],
    submit: async v => {
      if (!v.account) throw new Error('Buka dulu panel akun yang berisi tabelnya.');
      const rows = await invoke('add_table', { name: v.name, account: v.account, index: Number(v.index) || 0 });
      await refresh();
      update({ pick: { ...ui.pick, data: ui.state.tables.at(-1)?.id } });
      say(`${rows} baris diambil.`);
    },
  }),
  'table-fetch': async (_, id) => { const rows = await invoke('fetch_table', { id }); say(`${rows} baris diambil ulang.`); await refresh(); },
  'table-export': async (_, id) => {
    const table = id ?? ui.pick.data ?? ui.state.tables[0]?.id;
    if (!table) throw new Error('Belum ada tabel untuk diekspor.');
    say(`CSV disimpan: ${await invoke('export_table', { id: table })}`);
    await refresh();
  },
  'table-delete': (_, id) => ask({
    title: `Hapus tabel "${ui.state.tables.find(t => t.id === id)?.name}"?`, ok: 'Hapus', danger: true,
    text: 'Baris yang tersimpan dan jadwalnya ikut terhapus. File CSV yang sudah diekspor tetap ada.',
    submit: async () => { await invoke('delete_table', { id }); say('Tabel dihapus.'); await refresh(); },
  }),
  'site-delete': (_, id) => {
    const site = ui.state.sites.find(s => s.id === id);
    if (!site) return;
    const used = ui.state.accounts.filter(a => a.site === site.id).length;
    return ask({
      title: `Hapus platform: ${site.name}?`, ok: 'Hapus platform', danger: true,
      text: `${used ? `${used} akun terdampak: akun, sesi, dan datanya tetap ada, dengan alamat dan domain yang sudah tersimpan di akun itu. ` : 'Belum ada akun dari platform ini. '}Yang hilang hanya platformnya, jadi akun baru tidak bisa dibuat darinya lagi.`,
      submit: async () => { await invoke('delete_site', { id: site.id }); say(`Platform "${site.name}" dihapus.`); },
    });
  },
  'script-add': () => scriptDialog(null),
  'script-edit': (_, id) => scriptDialog(ui.state.scripts.find(x => x.id === id)),
  'script-delete': (_, id) => {
    const script = ui.state.scripts.find(x => x.id === id);
    if (!script) return;
    return ask({
      title: `Hapus skrip: ${script.name}?`, ok: 'Hapus skrip', danger: true,
      text: 'Teks skrip ini dihapus dari PC ini. Halaman yang sudah menjalankannya tidak berubah.',
      submit: async () => { await invoke('delete_script', { id: script.id }); say(`Skrip "${script.name}" dihapus.`); },
    });
  },
  'script-run': (_, id) => runScript(id),
  'record-start': recordStart,
  'record-save': recordSave,
  'record-cancel': async () => { await invoke('record_stop', { name: null }); say('Rekaman dibatalkan.'); await refresh(); },
  'record-play': (_, id) => recordPlay(id),
  'record-delete': (_, id) => ask({
    title: `Hapus rekaman "${ui.state.recordings.find(x => x.id === id)?.name}"?`, ok: 'Hapus', danger: true,
    text: 'Rekaman ini hilang dari PC ini dan tidak bisa dikembalikan.',
    submit: async () => { await invoke('delete_recording', { id }); say('Rekaman dihapus.'); },
  }),
  'task-agent': () => ask({
    title: 'Tugas untuk agent', ok: 'Tambah',
    text: 'Agent membaca tugas ini sebagai permintaan Anda. Jangan tulis kata sandi atau kode di sini.',
    fields: [
      { name: 'title', label: 'Tugas', max: 1000, placeholder: 'Misalnya: cek pesan baru dan rangkum' },
      { name: 'account', label: 'Akun (opsional)', options: [{ value: '', label: 'Tanpa akun' }, ...ui.state.accounts.map(a => ({ value: a.id, label: a.label }))], value: '' },
    ],
    submit: async v => { await invoke('add_task', { title: v.title, account: v.account || null }); say('Tugas masuk antrean.'); await refresh(); },
  }),
  'material-copy': async (_, id) => { await navigator.clipboard.writeText(await invoke('get_material', { id })); say('Bahan disalin.'); },
  'material-delete': (_, id) => ask({
    title: `Hapus bahan "${ui.state.materials.find(m => m.id === id)?.name}"?`, ok: 'Hapus', danger: true,
    text: 'Bahan hilang dari daftar. File di disk tidak ikut terhapus.',
    submit: async () => { await invoke('delete_material', { id }); say('Bahan dihapus.'); await refresh(); },
  }),
  'schedule-task': () => ask({
    title: 'Jadwalkan tugas untuk agent', ok: 'Simpan',
    text: 'Pada jam ini, tugas masuk antrean untuk diambil agent.',
    fields: [{ name: 'target', label: 'Tugas', max: 1000 }, ...REPEAT_FIELDS()],
    submit: v => addSchedule('tugas', v.target, [], v),
  }),
  'schedule-recording': () => {
    if (!ui.state.recordings.length) throw new Error('Belum ada skrip rekaman. Rekam dulu di Skrip.');
    return ask({
      title: 'Jadwalkan skrip rekaman', ok: 'Simpan',
      text: 'Pada jam ini, rekaman diputar di akun yang dicentang. Panelnya harus terbuka dan aktif saat itu.',
      fields: [{ name: 'target', label: 'Skrip rekaman', options: ui.state.recordings.map(r => ({ value: r.id, label: r.name })), value: ui.state.recordings[0].id }, ...REPEAT_FIELDS(), ...accountChecks()],
      submit: v => addSchedule('rekaman', v.target, checkedAccounts(v), v),
    });
  },
  'task-workflow': () => workflowDialog(false),
  'schedule-workflow': () => workflowDialog(true),
  'wf-new': () => ask({
    title: 'Workflow baru', ok: 'Buat',
    fields: [{ name: 'name', label: 'Nama', max: ui.state.workflowNameMax, placeholder: 'mis. Video produk' }],
    submit: async v => openNewWorkflow(await invoke('add_workflow', { name: v.name }), 'Workflow dibuat.'),
  }),
  'wf-template': () => {
    const list = ui.state.workflowTemplates ?? [];
    if (!list.length) throw new Error('Belum ada templat.');
    return ask({
      title: 'Workflow dari templat', ok: 'Buat',
      text: `${list.map(t => `${t.name}: ${t.about}`).join(' ')} Bahan, rekaman, dan akun dikosongkan: isi dulu di canvas, lalu Simpan.`,
      fields: [{ name: 'template', label: 'Templat', options: list.map(t => ({ value: t.id, label: t.name })), value: list[0].id }],
      submit: async v => openNewWorkflow(await invoke('add_workflow_template', { template: v.template }), 'Workflow dibuat dari templat.'),
    });
  },
  'wf-duplicate': async (_, id) => { await invoke('duplicate_workflow', { id }); say('Workflow diduplikat.'); await refresh(); },
  'wf-delete': (_, id) => ask({
    title: `Hapus workflow "${ui.state.workflows.find(w => w.id === id)?.name}"?`, ok: 'Hapus', danger: true,
    text: 'Workflow ini hilang dari PC ini dan tidak bisa dikembalikan.',
    submit: async () => { await invoke('delete_workflow', { id }); say('Workflow dihapus.'); await refresh(); },
  }),
  'wf-stop': async () => { await invoke('stop_workflow'); say('Workflow dihentikan.'); await refresh(); },
  'schedule-delete': (_, id) => ask({
    title: 'Hapus jadwal ini?', ok: 'Hapus', danger: true,
    submit: async () => { await invoke('delete_schedule', { id }); say('Jadwal dihapus.'); await refresh(); },
  }),
  'task-retry': async (_, id) => { await invoke('retry_task', { id }); say(ui.state.tasks.find(t => t.id === id)?.run ? 'Tugas dijalankan lagi.' : 'Tugas masuk antrean lagi.'); await refresh(); },
  'task-delete': (_, id) => ask({
    title: 'Hapus tugas ini?', ok: 'Hapus', danger: true,
    text: ui.state.tasks.find(t => t.id === id)?.title ?? '',
    submit: async () => { await invoke('delete_task', { id }); say('Tugas dihapus.'); await refresh(); },
  }),
  'playback-stop': async () => { await invoke('stop_playback'); say('Pemutaran rekaman dihentikan sebelum langkah berikutnya.'); },
  categories: () => categoriesDialog(),
  filter: (_, id) => update({ category: id }),
  'platform-menu': () => toggleMenu({ kind: 'platform', anchor: '#platform-filter', value: $('platform-filter').value }),
  'platform-filter': (_, id) => update({ platform: id }),
  'clear-filters': () => update({ category: 'all', platform: '' }),
  stack: (_, id) => update({ stackOpen: A.toggleOpen(ui.stackOpen, id) }),
  // A platform in an account's list: shown in the cell of its account when one is on screen (no reload), else a cell of its own.
  'platform-show': (t, id) => {
    const from = ui.state.view.panels.find(p => p !== id && t.tabs.includes(p));
    return ui.state.view.panels.includes(id) || !from ? actions.show(t) : actions.tab(t, id, { from });
  },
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
  // A tab of the account in this cell: shown here, the one it replaces stays alive and hidden (never loaded again).
  tab: async (t, id, { from }) => {
    if (!t || id === from) return;
    if (t.asleep) await invoke('wake_panel', { id }).catch(problem); // a tab put to sleep while hidden wakes when picked
    if (ui.state.view.panels.includes(id)) return document.querySelector(`#grid .card[data-account="${id}"] [role="tab"][aria-selected="true"]`)?.focus();
    entering.set(id, { start: -Infinity, offset: 0 }); // the cell stays where it is: no deal-in
    ui.tabSlide = { account: t.account, from };
    await setView(G.switchTab(ui.state.view, from, id));
  },
  'tab-out': async t => {
    const next = ui.state.view.panels.find(p => t.tabs.includes(p));
    await setView(G.popOut(ui.state.view, next, t.id, ui.state.maxInGrid), { glide: true });
  },
  'tab-in': t => setView(G.hide(ui.state.view, t.id), { glide: true }),
  // The platform picker, a popover beside the "+" of the account's card (or its list row); centred when neither is on screen.
  'open-tab': a => {
    const anchor = [`#grid .card[data-account="${a.id}"] .tabs__add`, `#accounts li[data-acct="${a.account}"] .plist__add`].find(s => document.querySelector(s));
    return toggleMenu({ kind: 'platforms', id: a.id, ...(anchor ? { anchor } : { x: innerWidth / 2 - 160, y: innerHeight / 5 }) });
  },
  // A platform picked there: an open one is only switched to; a new one opens as a tab of this card, or in a cell
  // beside it ("Buka di sel baru", or the setting). A full grid has no room for another cell: then it is a tab.
  'platform-open': async (a, _, data) => {
    const have = ui.state.accounts.find(t => t.account === a.account && t.site === data.site);
    if (have) return actions['platform-show'](have, have.id);
    const id = await invoke('open_tab', { id: a.id, site: data.site });
    await refresh();
    const view = ui.state.view, from = view.panels.find(p => (a.tabs ?? [a.id]).includes(p));
    if (!from) return say('Tab dibuka di akun ini.');
    const beside = data.cell === '1' && view.panels.length < ui.state.maxInGrid;
    if (!beside) {
      entering.set(id, { start: -Infinity, offset: 0 }); // the cell stays where it is: no deal-in
      ui.tabSlide = { account: a.account, from };
    }
    await setView(beside ? G.openBeside(view, from, id, ui.state.maxInGrid) : G.switchTab(view, from, id), { glide: beside });
    say(beside ? 'Platform dibuka di sel baru.' : 'Platform dibuka sebagai tab.');
  },
  // "Pisahkan jadi sel sendiri": this tab moves to a cell of its own beside, its old cell shows another tab.
  'tab-split': async a => {
    const view = ui.state.view, other = (a.tabs ?? []).find(t => !view.panels.includes(t));
    if (!other || !view.panels.includes(a.id)) return;
    await setView(G.popOut(G.switchTab(view, a.id, other), other, a.id, ui.state.maxInGrid), { glide: true });
  },
  'close-tab': a => ask({
    title: `Tutup tab ${a.siteName}: ${a.label}?`, ok: 'Tutup tab',
    text: 'Tab ini dikeluarkan dari akun. Sesi login akun tetap ada.',
    submit: async () => {
      // A closed tab leaves the grid; its cell shows another tab of the account instead of disappearing.
      const view = ui.state.view, other = (a.tabs ?? []).find(t => t !== a.id && !view.panels.includes(t));
      if (other && view.panels.includes(a.id)) await setView(G.switchTab(view, a.id, other));
      await invoke('close_tab', { id: a.id });
      forgetStill(a.id);
      say('Tab ditutup.');
    },
  }),
  logout: a => ask({
    title: `Logout: ${a.label}?`, ok: 'Hapus sesi', danger: true,
    text: `Data sesi akun ini di PC dihapus dan Anda harus login lagi.${a.tabs?.length > 1 ? ` Semua ${a.tabs.length} tab akun ini ikut logout.` : ''} Ini belum tentu mencabut sesi di server situs: untuk itu logout juga di situsnya.`,
    submit: async () => {
      const gone = await invoke('logout_account', { id: a.id });
      forgetStill(a.id);
      say(gone ? 'Sesi lokal dihapus.' : 'Akun sudah logout di RJ Tools, tetapi data sesi lama belum terhapus seluruhnya.');
    },
  }),
  delete: a => ask({
    title: `Hapus akun: ${a.label}?`, ok: 'Hapus akun', danger: true,
    text: 'Entri akun dan seluruh data sesinya di PC dihapus permanen. File yang sudah diunduh tetap ada, begitu juga riwayatnya di daftar Unduhan (nama akun dan alamat situs). Ini belum tentu mencabut sesi di server situs.',
    submit: async () => {
      const gone = await invoke('delete_account', { id: a.id });
      forgetStill(a.id);
      say(gone ? 'Akun dihapus.' : 'Akun dihapus dari daftar, tetapi data sesinya belum terhapus seluruhnya.');
    },
  }),
  close: a => { const group = followersOf(a); return closePanels([a.id, ...group], group.length); },
  show: async a => {
    if (!PHONE) return setView([a.id, ...followersOf(a)].reduce(restored, ui.state.view), { glide: true });
    if (!hpList().includes(a.id)) await setView([a.id].reduce(restored, ui.state.view));
    openPanelScreen(a.id);
  },
  'hp-back': () => closePanelScreen(),
  'hp-more': async () => { update({ hpSheet: true }); await place(); },
  hide: a => minimize([a.id, ...followersOf(a)]),
  left: async a => setView(G.move(ui.state.view, a.id, -1), { glide: true }),
  right: async a => setView(G.move(ui.state.view, a.id, 1), { glide: true }),
  max: async a => setView({ ...ui.state.view, maximized: ui.state.view.maximized === a.id ? null : a.id }, { glide: true }),
  sleep: async a => {
    say(`Menidurkan "${a.label}"…`);
    await queue;
    const group = followersOf(a);
    try {
      await invoke('sleep_panel', { id: a.id });
      for (const id of group) await invoke('sleep_panel', { id }).catch(problem);
      say(group.length ? `"${a.label}" dan ${group.length} panel lain tidur.` : `"${a.label}" tidur.`);
    }
    catch (error) { say(''); throw error; }
    finally { await refresh(); }
  },
  wake: async a => {
    const group = followersOf(a);
    try {
      await invoke('wake_panel', { id: a.id });
      for (const id of group) await invoke('wake_panel', { id }).catch(problem);
      say(`"${a.label}" bangun.`);
    } finally { await refresh(); }
  },
  reload: a => invoke('panel_action', { id: a.id, action: 'reload' }),
  home: a => invoke('panel_action', { id: a.id, action: 'home' }),
  popup: async a => { await invoke('panel_action', { id: a.id, action: 'popup' }); await refresh(); },
  'dismiss-popup': async a => { await invoke('panel_action', { id: a.id, action: 'dismiss-popup' }); await refresh(); },
  reveal: (_, id) => invoke('reveal_download', { id: Number(id) }),
  help: (_, id) => openHelp('usage', helpSection(id ?? ui.tab)),
  about: () => openHelp('about', helpSection(ui.tab)),
  settings: () => ask({
    title: 'Pengaturan', ok: 'Simpan',
    text: `Folder unduhan berlaku langsung; unduhan yang sedang berjalan tidak pindah. Folder data berlaku setelah RJ Tools ditutup dan dibuka lagi: isinya (akun, sesi login, log) disalin ke folder baru yang harus kosong, lalu data lama dihapus. Jangan hapus folder %LOCALAPPDATA%\\RJTools: penunjuk ke folder data ada di sana. Kalau penunjuk itu hilang, isi "Pakai folder data yang sudah ada" dengan folder data lama. Data sekarang di ${ui.state?.dataDir ?? ''}. Folder Startup Windows ditolak.`,
    fields: [
      { name: 'theme', label: 'Tema', value: themePick(), options: [{ value: 'sistem', label: 'Sistem (ikuti Windows)' }, { value: 'terang', label: 'Terang' }, { value: 'gelap', label: 'Gelap' }] },
      { name: 'motion', type: 'seg', label: 'Animasi', value: motionMode, options: [{ value: 'penuh', label: 'Penuh' }, { value: 'hemat', label: 'Hemat (disarankan)' }, { value: 'mati', label: 'Mati' }] },
      { name: 'sleep', label: 'Tidurkan tab tersembunyi', value: String(ui.state?.sleepAfter ?? 5), options: SLEEP_AFTER },
      { name: 'download', label: 'Folder unduhan', value: ui.state?.downloadDir ?? '', placeholder: 'D:\\Unduhan\\RJ Tools' },
      { name: 'data', label: 'Pindahkan folder data ke (kosong: tidak pindah)', value: ui.state?.pendingDataDir ?? '', placeholder: 'D:\\RJTools\\Data' },
      { name: 'existing', label: 'Pakai folder data yang sudah ada (tanpa menyalin)', value: '', placeholder: 'E:\\RJTools' },
      { name: 'openPlatform', type: 'seg', label: 'Saat membuka platform', value: openPlatformIn(), options: [{ value: 'tab', label: 'Sebagai tab di kartu (disarankan)' }, { value: 'sel', label: 'Di sel baru' }] },
    ],
    submit: async v => {
      const done = [];
      if (v.theme !== themePick()) {
        localStorage.setItem('rj-theme', v.theme);
        applyTheme(savedTheme());
        done.push('Tema diubah.');
      }
      // Saved only when changed, so without a choice the system's reduced-motion wish keeps deciding.
      if (v.motion !== motionMode) {
        setMotion(v.motion);
        done.push('Animasi diubah.');
      }
      if (Number(v.sleep) !== ui.state?.sleepAfter) {
        await invoke('set_sleep_after', { minutes: Number(v.sleep) });
        done.push('Waktu tidur tab diubah.');
      }
      if (v.openPlatform !== openPlatformIn()) {
        localStorage.setItem('rj-open-platform', v.openPlatform);
        done.push(v.openPlatform === 'sel' ? 'Platform baru dibuka di sel baru.' : 'Platform baru dibuka sebagai tab.');
      }
      if (v.download.trim() !== (ui.state?.downloadDir ?? '')) {
        await invoke('set_download_dir', { path: v.download });
        done.push('Folder unduhan diubah.');
      }
      if (v.data.trim() !== (ui.state?.pendingDataDir ?? '')) {
        const dir = await invoke('set_data_dir', { path: v.data });
        done.push(dir ? 'Data pindah saat RJ Tools dibuka lagi.' : 'Pemindahan data dibatalkan.');
      }
      if (v.existing.trim()) {
        const dir = await invoke('use_data_dir', { path: v.existing });
        done.push(`Folder data ${dir} dipakai saat RJ Tools dibuka lagi.`);
      }
      await refresh();
      say(done.join(' ') || 'Tidak ada yang berubah.');
    },
  }),
  'save-slot': async (_, __, data) => {
    const slot = Number(data.slot);
    await invoke('save_slot', { slot });
    say(`Tata letak ${slot + 1} disimpan.`);
    await refresh();
  },
  'load-slot': async (_, __, data) => {
    const slot = Number(data.slot);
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
  if (ui.menu && (target ?? tab)?.closest('.pop')) await closeMenu({ focus: !['context', 'palette'].includes(ui.menu.kind) });
  else if (menuClosing) await menuClosing;
  if (closing) await closing; // likewise for a click right after a dialog
  if (tab) return showTab(tab.dataset.tab).catch(problem);
  try {
    if (preset) return await setView(G.withPreset(ui.state.view, preset.dataset.preset), { glide: true });
    if (target) {
      if (target.dataset.do !== 'dismiss') update({ error: '' });
      await actions[target.dataset.do](account(target.dataset.id), target.dataset.id, target.dataset);
    }
  } catch (error) { problem(error); }
}

const EDITABLE = 'input:not([type="checkbox"]):not([type="radio"]):not([type="button"]), textarea, [contenteditable="true"]';
function onContextMenu(event) {
  if (event.target.closest?.(EDITABLE)) return;
  event.preventDefault();
  const row = event.target.closest?.('#accounts li[data-account]');
  const card = event.target.closest?.('#grid .card[data-account]');
  const tab = event.target.closest?.('.tabs [role="tab"]');
  const id = tab?.dataset.id ?? row?.dataset.account ?? card?.dataset.account;
  if (!id || !account(id)) {
    if (ui.menu) closeMenu();
    return;
  }
  // Shift+F10 or the menu key has no pointer: open the menu at the element.
  let { clientX: x, clientY: y } = event;
  if (!x && !y) ({ left: x, bottom: y } = event.target.getBoundingClientRect());
  openContextMenu(id, x, y).catch(problem);
}

/** The account list: ↑↓ move between rows, → opens the row's platform list, ← and Esc close it. */
function accountsKey(event) {
  if (PHONE || ui.menu || $('dialog').open || event.ctrlKey || event.altKey || event.metaKey) return false;
  const li = event.target.closest?.('#accounts li.srow');
  if (!li) return false;
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (step && event.target.classList.contains('sitem')) {
    const rows = [...document.querySelectorAll('#accounts li.srow .sitem')];
    rows[rows.indexOf(event.target) + step]?.focus();
  } else if (event.key === 'ArrowRight' && !ui.mini) update({ stackOpen: li.dataset.acct });
  else if ((event.key === 'ArrowLeft' || event.key === 'Escape') && ui.stackOpen) {
    update({ stackOpen: null });
    if (event.target.closest('.plist')) li.querySelector('.sitem').focus();
  } else return false;
  event.preventDefault();
  return true;
}

// ---------- keyboard and pointer: reorder, resize and marquee block-select ----------
/** Panel shortcuts. They act on the selection, else on the panel that has the focus. */
function panelShortcut(event) {
  if ($('dialog').open || ui.menu || !ui.state || event.target.closest?.(EDITABLE)) return null;
  const focused = event.target.closest?.('#grid .card')?.dataset.account;
  const targets = ui.selected.size ? [...ui.selected] : focused ? [focused] : [];
  const key = event.key.toLowerCase(), ctrl = (event.ctrlKey || event.metaKey) && !event.altKey;
  const onTitle = Boolean(focused) && event.target.classList?.contains('title');
  // The shortcuts shown in the card's ⋯ menu.
  if (focused && !ctrl && !event.altKey && !event.shiftKey && ['f2', 'f5', 'f11'].includes(key)) return () => actions[{ f2: 'rename', f5: 'reload', f11: 'max' }[key]](account(focused));
  if (focused && ctrl && !event.shiftKey && key === 't') return () => actions['open-tab'](account(focused));
  if (ctrl && key === 'm') return event.shiftKey ? restoreAll : targets.length ? () => minimize(targets) : null;
  if (ctrl && !event.shiftKey && key === 'w') return () => closePanels(targets);
  if (onTitle && !ctrl && !event.altKey && key === 'enter') return () => actions.max(account(focused));
  if (onTitle && !ctrl && !event.altKey && key === ' ') return () => toggleSelect(focused);
  if (focused && event.altKey && (key === 'home' || key === 'end')) return () => actions[key === 'home' ? 'first' : 'last'](account(focused));
  return null;
}

async function onKeyDown(event) {
  if (drag && event.key === 'Escape') { event.preventDefault(); return endDrag(true); }
  const shortcut = panelShortcut(event);
  if (shortcut) {
    event.preventDefault();
    if (event.repeat) return; // a held key must not act twice
    try { await shortcut(); } catch (error) { problem(error); }
    return;
  }
  if (accountsKey(event)) return;
  if (ui.menu && event.key === 'Escape') { event.preventDefault(); return closeMenu({ focus: ui.menu.kind !== 'context' }); }
  if (!ui.menu && !$('dialog').open && ui.selected.size > 0 && event.key === 'Escape') {
    event.preventDefault();
    return update({ selected: new Set() });
  }
  // Ctrl+1 to Ctrl+9: the tools in the dock's order.
  if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && /^[1-9]$/.test(event.key) && !$('dialog').open && !ui.menu) {
    event.preventDefault();
    return showTab(TOOLS[Number(event.key) - 1]).catch(problem);
  }
  // Ctrl+K opens the command palette (again: closes it).
  if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'k') {
    if ($('dialog').open) return;
    event.preventDefault();
    if (ui.menu?.kind === 'palette') return closeMenu();
    if (!ui.menu) return openMenu({ kind: 'palette' }).catch(problem);
    return;
  }
  // Ctrl+A selects every panel on screen. In a text field it stays "select all text".
  if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'a') {
    if (event.target.closest?.(EDITABLE) || $('dialog').open) return;
    event.preventDefault();
    if (!ui.menu && ui.state) selectAll();
    return;
  }
  const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
  if (!step || $('dialog').open) return;
  const section = event.target.closest?.('#grid .card');
  try {
    if (section && event.altKey) {
      event.preventDefault();
      await setView(G.move(ui.state.view, section.dataset.account, step), { glide: true });
    } else if (section && event.ctrlKey) {
      event.preventDefault();
      // Widen (right) or narrow (left) this panel's column; the last column moves its left border.
      const columns = G.shape(ui.state.view).columns;
      const column = G.shownIds(ui.state.view).indexOf(section.dataset.account) % columns;
      const last = column === columns - 1;
      await setView(G.resize(ui.state.view, last ? column - 1 : column, (last ? -step : step) * 0.1), { glide: true });
    }
  } catch (error) { problem(error); }
}

// A native panel swallows the pointer when it passes over it, so once a drag really starts the panels
// are replaced by still pictures. The shell then receives every move and the release.
let drag = null;
let marquee = null;
let suppressNextClick = false;
export const columnsOf = widths => widths.map(w => `minmax(0, ${w}fr)`).join(' ');
export const rowsOf = ({ rows, perScreen, height }) => `repeat(${rows}, calc((100% - var(--gap) * ${perScreen - 1}) / ${perScreen} * ${height}))`;
/** A corner drag: width and height of the rows follow the pointer. Written straight to the DOM (a render per pointer
 *  move is not needed); the drop renders and saves. */
function follow(d, { clientX, clientY }) {
  const { column, dir, unitsPerPixel, rowPixels } = d.corner;
  const height = G.shape(d.view).height * Math.max(0.1, (rowPixels + clientY - d.y) / rowPixels);
  const view = G.setHeight(G.resizeColumn(d.view, column, (clientX - d.x) * dir * unitsPerPixel), height);
  ui.state = { ...ui.state, view };
  $('grid').style.gridTemplateColumns = columnsOf(G.shape(view).widths);
  $('grid').style.gridTemplateRows = rowsOf(G.shape(view));
}

function rectsIntersect(a, b) {
  return a.left <= b.right && a.right >= b.left && a.top <= b.bottom && a.bottom >= b.top;
}

function startMarquee(event) {
  marquee = {
    startX: event.clientX,
    startY: event.clientY,
    additive: event.ctrlKey || event.metaKey,
    base: new Set(ui.selected),
    clicked: event.shiftKey ? event.target.closest?.('#grid .card')?.dataset.account : null,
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
  const next = marquee.additive ? new Set(marquee.base) : new Set();
  for (const node of document.querySelectorAll('#grid .card[data-account]')) {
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
  if (done && !done.active && done.clicked) return selectRange(done.clicked); // Shift+click without a drag
  if (!done || !done.active) return;
  setTimeout(() => { suppressNextClick = false; }, 0);
  try { await done.frozen; } catch (error) { problem(error); }
  await unfreeze();
}

function onPointerDown(event) {
  const header = event.target.closest('#grid .card header');
  // buttons and the popup and sync rows keep their own clicks
  const handle = header && !event.target.closest('button, .popup, .sync-row') ? header : null;
  if (event.button === 1 && handle) return event.preventDefault(); // middle click closes (see onAuxClick), no autoscroll
  if (event.button !== 0 || drag || marquee || asking || $('dialog').open) return;
  if (handle && (event.ctrlKey || event.metaKey)) {
    event.preventDefault();
    handle.querySelector('.title')?.focus({ preventScroll: true });
    toggleSelect(handle.closest('.card').dataset.account);
    return;
  }
  // Grid marquee: drag from empty #grid area, or Shift+drag from a card header.
  if (event.target === $('grid') || event.target.closest('.empty') || (handle && event.shiftKey)) {
    startMarquee(event);
    event.preventDefault();
    return;
  }
  const corner = event.target.closest('.corner');
  if (corner) {
    // Bottom-right corner of a card: drag to size it. The last column has no right border, so its corner sits at the
    // bottom left and widens it to the left.
    const nodes = cardNodes(), card = corner.closest('.card');
    const { columns, widths } = G.shape(ui.state.view);
    const column = nodes.indexOf(card) % columns;
    const dir = columns > 1 && column === columns - 1 ? -1 : 1;
    const pair = dir < 0 ? column - 1 : column;
    const pixels = columns > 1 ? nodes[pair].offsetWidth + (nodes[pair + 1]?.offsetWidth ?? nodes[pair].offsetWidth) : 1;
    const unitsPerPixel = columns > 1 ? (widths[pair] + widths[pair + 1]) / pixels : 0;
    drag = { x: event.clientX, y: event.clientY, pointer: event.pointerId, frozen: null, view: ui.state.view, corner: { column, dir, unitsPerPixel, rowPixels: card.offsetHeight } };
    capture(event.pointerId);
    event.preventDefault();
    return;
  }
  if (!handle) return;
  // Captured only once it really moves: until then a click or double click stays on the header.
  drag = { x: event.clientX, y: event.clientY, pointer: event.pointerId, frozen: null, from: handle.closest('.card').dataset.account, view: ui.state.view };
  handle.querySelector('.title')?.focus({ preventScroll: true });
  event.preventDefault();
}
function capture(pointer) {
  try { $('grid').setPointerCapture(pointer); } catch { /* the pointer is already gone */ }
}
const headerOf = event => (event.target.closest?.('button, .popup, .sync-row') ? null : event.target.closest?.('#grid .card header'));
function onDoubleClick(event) {
  const header = headerOf(event);
  if (!header || event.ctrlKey || event.shiftKey) return;
  const a = account(header.closest('.card').dataset.account);
  if (a) actions.max(a).catch(problem);
}
function onAuxClick(event) {
  const header = event.button === 1 && headerOf(event);
  if (!header || $('dialog').open) return;
  event.preventDefault();
  closePanels([header.closest('.card').dataset.account])?.catch(problem);
}

const cardOf = id => document.querySelector(`#grid .card[data-account="${id}"]`);
function onPointerMove(event) {
  if (!drag) return;
  const point = { clientX: event.clientX, clientY: event.clientY };
  drag.last = point;
  if (drag.corner) {
    if (!drag.frozen && Math.hypot(point.clientX - drag.x, point.clientY - drag.y) > 6) drag.frozen = freeze().catch(problem);
    if (drag.frozen) follow(drag, point);
    return;
  }
  if (!drag.frozen && Math.hypot(point.clientX - drag.x, point.clientY - drag.y) > 6) {
    capture(drag.pointer);
    ui.moving = true;
    const current = drag;
    drag.frozen = freeze().then(() => { if (drag === current) lift(current, current.last); }).catch(problem);
  }
  if (drag.slots) carry(drag, point);
}
/** Pick the card up. The slots are measured once: they do not move when the cards swap places. */
function lift(d, point) {
  const nodes = cardNodes();
  d.slots = nodes.map(n => n.getBoundingClientRect());
  d.order = nodes.map(n => n.dataset.account);
  d.home = d.over = d.order.indexOf(d.from);
  const node = cardOf(d.from);
  if (!node) return;
  node.classList.add('is-drag');
  if (!reducedMotion()) gsap.to(node, { ...LIFT, rotation: point.clientX > d.x ? 2 : -2 });
  carry(d, point);
}
/** The held card follows the pointer; the others glide aside to make room where it would land. */
function carry(d, { clientX, clientY }) {
  const over = d.slots.findIndex(r => clientX >= r.left && clientX <= r.right && clientY >= r.top && clientY <= r.bottom);
  if (over >= 0 && over !== d.over) preview(d, over);
  const node = cardOf(d.from);
  if (node) gsap.set(node, { x: clientX - d.x + d.slots[d.home].left - d.slots[d.over].left, y: clientY - d.y + d.slots[d.home].top - d.slots[d.over].top });
}
function preview(d, over) {
  const panels = d.view.panels;
  const view = G.move(d.view, d.from, panels.indexOf(d.order[over]) - panels.indexOf(d.from));
  const rest = cardNodes().filter(n => n.dataset.account !== d.from);
  gsap.killTweensOf(rest);
  const before = reducedMotion() ? null : Flip.getState(rest);
  d.over = over;
  ui.state = { ...ui.state, view };
  renderGrid();
  if (before) Flip.from(before, { ...FLIP, targets: rest });
}
async function endDrag(cancelled) {
  const done = drag;
  drag = null;
  if (!done) return;
  try { $('grid').releasePointerCapture(done.pointer); } catch { /* not captured */ }
  try {
    await done.frozen;
    if (done.corner) {
      if (!done.frozen) return; // a plain click on the corner
      if (!cancelled) {
        follow(done, done.last);
        if (!asking) ui.frozen = false;
        return await setView(ui.state.view);
      }
      ui.state = { ...ui.state, view: done.view };
      $('grid').style.gridTemplateColumns = columnsOf(G.shape(done.view).widths);
      $('grid').style.gridTemplateRows = rowsOf(G.shape(done.view));
      return await unfreeze();
    }
    if (!done.frozen) return; // a plain click on the header
    if (done.slots && cancelled && done.over !== done.home) preview(done, done.home);
    const node = cardOf(done.from);
    // It drops into its slot with the theme's springy settle; place() waits for that.
    if (node?.classList.contains('is-drag')) {
      if (reducedMotion()) gsap.set(node, { clearProps: 'transform' });
      else { gsap.killTweensOf(node); settle([gsap.to(node, DROP)], 900).then(() => node.classList.remove('is-drag')); }
      if (reducedMotion()) node.classList.remove('is-drag');
    }
    await settling;
    ui.moving = false;
    if (done.slots && !cancelled && done.over !== done.home) {
      // "frozen" stays true until render() has drawn the saved order and place() put the panels back.
      if (!asking) ui.frozen = false;
      return await setView(ui.state.view);
    }
  } catch (error) { problem(error); }
  ui.moving = false;
  await unfreeze();
}

// ---------- theme ----------
const dark = matchMedia('(prefers-color-scheme: dark)');
const narrow = matchMedia('(max-width: 880px)');
/** Pengaturan > Tema: 'sistem' (default) follows Windows; 'terang' or 'gelap' is the user's own pick. */
const themePick = () => localStorage.getItem('rj-theme') ?? 'sistem';
const savedTheme = () => { const pick = themePick(); return pick === 'sistem' ? (dark.matches ? 'gelap' : 'terang') : pick; };
// Before the first render, so a dark start never flashes the light colours.
document.documentElement.dataset.theme = savedTheme();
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
  // Below 880px the account list becomes a rail of avatars, as the prototype has it; wider, the user's choice.
  const onNarrow = () => { if (ui.state && !ui.frozen) applyRail(narrow.matches || localStorage.getItem('rj-rail') === 'mini'); };
  const listeners = [
    // On a phone the grid is hidden, so turning the phone or opening the keyboard reaches the panel only here.
    [window, 'resize', () => { if (PHONE) placeSoon(); }],
    [document, 'click', onClick], [document, 'keydown', onKeyDown], [window, 'popstate', onPanelBack], [document, 'contextmenu', onContextMenu], [dark, 'change', onTheme], [narrow, 'change', onNarrow],
    [$('search'), 'input', e => update({ search: e.target.value })],
    [window, 'pointermove', onMarqueeMove], [window, 'pointerup', endMarquee], [window, 'pointercancel', endMarquee],
    [grid, 'pointerdown', onPointerDown], [grid, 'pointermove', onPointerMove],
    [window, 'pointerup', () => endDrag(false)], [window, 'pointercancel', () => endDrag(true)],
    [grid, 'dblclick', onDoubleClick], [grid, 'auxclick', onAuxClick], [grid, 'scroll', onGridScroll],
  ];
  for (const [target, type, fn] of listeners) target.addEventListener(type, fn);
  window.rjChanged = () => refresh();
  const start = setTimeout(() => {
    applyTheme(savedTheme());
    applyRail(narrow.matches || localStorage.getItem('rj-rail') === 'mini');
    applyChat(!PHONE && localStorage.getItem('rj-chat') === 'buka');
    observer.observe(grid);
    refresh();
  });
  return () => {
    clearTimeout(start);
    observer.disconnect();
    for (const [target, type, fn] of listeners) target.removeEventListener(type, fn);
  };
}
