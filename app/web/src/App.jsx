// Components taken from the rj-tools-ui demo (TabStrip, Seg, dock, popover, dialog motion), applied to
// the RJ Tools screens. Account names, file names and origins are untrusted text: React only renders them as text.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { gsap } from 'gsap';
import { Icon } from './demo/Icons';
import { clipIndicator, flash, fullDur, growHeight, growIn, initMagnetic, motionDur, motionMode, popIn, pressPop, revealCards, revealList, shake } from './demo/motion';
import { chatKeyAction, chatStatusText } from './chat';
import { ABOUT, HELP } from './help.js';
import { Manager, PlatformIcon, PlatformStack } from './Manager';
import { Workflow } from './Workflow.jsx';
import * as A from '../../ui/accounts.js';
import { DAYS, G, TOAST_OUT, openPlatformIn, bindStep, ghostOut, cancelDialog, charCount, closeDialog, closeMenu, hpList, PHONE, releasePanel, stepPanel, columnsOf, rowsOf, connect, connectDialog, invoke, pill, connectMenu, dialogClosed, init, saveSite, status, stillFor, submitDialog, toggleTheme, ui, update } from './controller';

/** What full access means. The user chose it; the app must not make it sound smaller. */
const WARNING = 'Peringatan, akses penuh tanpa izin per akun: program apa pun di akun Windows Anda bisa tersambung tanpa didaftarkan, lalu membaca dan mengendalikan semua akun di semua situs. Termasuk mengirim, memposting, membayar, dan menghapus; mengisi password, kode, dan kartu; menambah, logout, dan menghapus akun; mengunggah file apa pun yang bisa Anda baca di PC ini, termasuk kunci dan data sesi; dan menyimpan unduhan, termasuk file program, ke folder mana pun kecuali folder Startup Windows. File program di tempat lain masih bisa dijalankan oleh Anda, Windows, atau aplikasi lain (misalnya lewat profil PowerShell atau folder XLSTART), jadi agent yang tertipu masih bisa mengambil alih PC ini. Halaman penipu bisa memancing agent melakukan semua itu, dan situs bisa membatasi akun Anda. Isi panel (teks dan gambar) dikirim ke aplikasi agent dan bisa diteruskan ke penyedia model AI-nya. Yang masih ada: tombol Stop, log, dan CAPTCHA tetap harus Anda selesaikan. RJ Tools tidak pernah membuka atau menjalankan file unduhan.';

const TABS = [['accounts', 'Akun'], ['tasks', 'Tugas'], ['workflow', 'Workflow'], ['agents', 'Agent'], ['scripts', 'Skrip'], ['materials', 'Bahan'], ['data', 'Data'], ['downloads', 'Unduhan'], ['sites', 'Platform']];
/** The dock's groups, as in the prototype: [label, first tool, tool after the last] in TABS order. */
const TOOL_GROUPS = [['Kerja', 0, 3], ['Otomasi', 3, 5], ['Aset', 5, 9]];
const PRESETS = [['1', '1 kolom', '1'], ['2', '2 kolom', '2'], ['2x2', '2×2', '2×2'], ['3', '3 kolom', '3']];
const TASK_STATUS = { antre: ['antre', 'plain'], dikerjakan: ['berjalan', 'info'], selesai: ['selesai', 'good'], gagal: ['Perlu Anda', 'warn'] };
const DOWNLOAD_STATUS = { running: ['berjalan', 'info'], done: ['selesai', 'good'], failed: ['gagal', 'bad'] };
const STATUS_KEY = { terlihat: 'terlihat', 'hidup, tersembunyi': 'hidup', tidur: 'tidur', tersimpan: 'tersimpan' };

/** The theme's pop on arrival; on the way out an inert copy leaves like the theme's toast. */
function usePop() {
  const node = useRef(null);
  useLayoutEffect(() => {
    const element = node.current;
    popIn(element);
    return () => ghostOut(element, TOAST_OUT);
  }, []);
  return node;
}

/** The theme's flash when a shown value changes (not on first draw). */
function useFlash(value) {
  const node = useRef(null), last = useRef(value);
  useLayoutEffect(() => {
    if (last.current === value) return;
    last.current = value;
    flash(node.current);
  }, [value]);
  return node;
}

function Seg({ view }) {
  const custom = G.customCount(view?.preset);
  const root = useRef(null), thumb = useRef(null), preset = view?.preset;
  const first = useRef(true);
  useLayoutEffect(() => {
    if (!preset) return;
    clipIndicator(thumb.current, root.current.querySelector('[aria-pressed="true"]'), { animate: !first.current, radius: 8 });
    first.current = false;
  }, [preset]);
  useEffect(() => {
    const redraw = () => clipIndicator(thumb.current, root.current.querySelector('[aria-pressed="true"]'), { animate: false, radius: 8 });
    const observer = new ResizeObserver(redraw);
    observer.observe(root.current);
    document.fonts?.ready.then(redraw);
    return () => observer.disconnect();
  }, []);
  return (
    <div className="seg seg--accent" ref={root} role="group" aria-label="Preset grid">
      <span className="seg__thumb" ref={thumb} />
      {PRESETS.map(([id, text, short]) => <button type="button" data-preset={id} aria-pressed={id === preset} aria-label={text} title={text} key={id}>{short}</button>)}
      <button type="button" id="columns-btn" data-do="columns-menu" aria-pressed={custom > 0} aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'columns'} aria-label={custom ? `Kolom kustom: ${custom} kolom` : 'Jumlah kolom kustom'} title="Pilih 1 sampai 9 kolom">{custom || 'Lain'}<Icon name="chevD" size="sm" /></button>
    </div>
  );
}

function Tile({ account: a, accounts }) {
  const index = accounts.findIndex(x => x.id === a.id);
  return <span className="av av--staff tile" style={{ '--h': `var(--h${(index % 5) + 1})` }}>{[...a.label.trim()][0]?.toUpperCase() ?? '?'}</span>;
}

const RowButton = ({ a, act, icon, children, tone = '' }) => <button type="button" className={`btn btn--sm${tone}`} data-do={act} data-id={a.id} aria-label={`${children}: ${a.label}`}>{icon && <Icon name={icon} />}{children}</button>;

const MenuItem = ({ a, act, icon, label, danger, keys, ...props }) => (
  <button type="button" className={`menu__item${danger ? ' menu__item--danger' : ''}`} data-do={act} data-id={a.id} aria-label={`${label}: ${a.label}`} aria-keyshortcuts={keys} {...props}><Icon name={icon} /><span>{label}</span>{keys && <small>{keys}</small>}</button>
);

/** The card's ⋯ menu, grouped as in the prototype: this panel, its platforms, the account. Only what works now. */
function CardMenu({ a, state }) {
  const view = state.view, tabs = a.tabs ?? [a.id];
  const item = (act, icon, label, keys, danger) => <MenuItem a={a} act={act} icon={icon} label={label} keys={keys} danger={danger} {...menuProps} />;
  const group = text => <p className="menu__group" role="presentation">{text}</p>;
  const canSplit = tabs.some(t => !view.panels.includes(t)) && view.panels.length < state.maxInGrid;
  return (
    <>
      {group('Panel ini')}
      {item('reload', 'refresh', 'Muat ulang', 'F5')}
      {item('home', 'home', 'Halaman awal')}
      {item('max', 'expand', view.maximized === a.id ? 'Kecilkan' : 'Perbesar', 'F11')}
      {item('hide', 'minus', 'Minimalkan', 'Ctrl+M')}
      {a.live && item(a.asleep ? 'wake' : 'sleep', a.asleep ? 'sun' : 'moon', a.asleep ? 'Bangunkan' : 'Tidurkan')}
      <div className="menu__sep" role="separator" />
      {group('Platform')}
      {item('open-tab', 'all', 'Buka platform lain…', 'Ctrl+T')}
      {tabs.length > 1 && item('close-tab', 'close', `Tutup tab ${a.siteName}`)}
      {canSplit && item('tab-split', 'external', 'Pisahkan jadi sel sendiri')}
      <div className="menu__sep" role="separator" />
      {group('Akun')}
      {item('rename', 'edit', 'Ganti nama', 'F2')}
      {item('move', 'tag', 'Pindah kategori')}
      {item('cookie-import-account', 'cookie', 'Impor cookie')}
      {item('logout', 'logout', 'Logout')}
      <div className="menu__sep" role="separator" />
      {item('delete', 'trash', 'Hapus akun…', undefined, true)}
    </>
  );
}

/** What can be done to an account. `inCard` adds the two header buttons a narrow card has no room for. */
function AccountActions({ a, state, props, inCard }) {
  const isShown = G.shownIds(state.view).includes(a.id), inGrid = state.view.panels.includes(a.id);
  const siblingInGrid = (a.tabs ?? []).some(t => t !== a.id && state.view.panels.includes(t));
  const item = (act, icon, label, danger) => <MenuItem a={a} act={act} icon={icon} label={label} danger={danger} {...props} />;
  return (
    <>
      {(PHONE || !isShown) && item('show', 'eye', PHONE ? 'Tampilkan' : a.live && !inGrid ? 'Pulihkan' : 'Tampilkan')}
      {inGrid && item('hide', 'minus', 'Minimalkan')}
      {isShown && item('toggle-select', 'check', ui.selected.has(a.id) ? 'Batal pilih' : 'Pilih panel')}
      {item('cookie-import-account', 'cookie', 'Impor cookie')}
      {a.live && item(a.asleep ? 'wake' : 'sleep', a.asleep ? 'sun' : 'moon', a.asleep ? 'Bangunkan' : 'Tidurkan')}
      {isShown && state.view.panels.length > 1 && <>{item('minimize-others', 'minus', 'Minimalkan panel lain')}{item('close-others', 'close', 'Tutup panel lain')}</>}
      <div className="menu__sep" role="separator" />
      {item('move', 'tag', 'Pindah kategori')}
      {item('rename', 'edit', 'Ganti nama')}
      {item('open-tab', 'all', 'Buka platform lain')}
      {!inGrid && siblingInGrid && item('tab-out', 'external', 'Keluarkan jadi panel')}
      {inGrid && siblingInGrid && item('tab-in', 'swap', 'Gabungkan kembali')}
      {a.tabs?.length > 1 && item('close-tab', 'minus', 'Tutup tab')}
      <div className="menu__sep" role="separator" />
      {a.live && item('close', 'close', 'Tutup panel')}
      {item('logout', 'logout', 'Logout')}
      {item('delete', 'trash', 'Hapus', true)}
    </>
  );
}

function syncInfo(state, id) {
  const sync = state?.sync;
  if (!sync?.enabled) return null;
  const list = Array.isArray(sync.accounts) ? sync.accounts : [];
  if (!list.includes(id)) return null;
  if (sync.leader === id) return { kind: 'leader', label: 'Pemimpin', tone: 'accent' };
  return { kind: 'synced', label: 'Sinkron', tone: 'good' };
}

const categoryChoices = (categories, tabs) => {
  const accounts = tabs.filter(a => a.id === a.account); // counted per account, not per tab
  const countOf = id => accounts.filter(a => (a.category ?? null) === id).length;
  return [
    { id: 'all', name: 'Semua', count: accounts.length },
    ...categories.map(c => ({ id: c.id, name: c.name, count: countOf(c.id) })),
    { id: 'uncategorized', name: 'Tanpa kategori', count: countOf(null) },
  ];
};

/** A themed drop-down instead of the system list, which cannot be styled or animated. */
/** "Semua platform": only accounts with a tab of that platform. */
const platformChoices = (sites, tabs) => [
  { id: '', name: 'Semua platform', count: A.perAccount(tabs).length },
  ...sites.map(s => ({ id: s.id, name: s.name, count: A.perAccount(tabs).filter(g => A.matches(g, '', s.id)).length })),
];

function CategoryBar({ categories, accounts, selected, sites, platform, summary }) {
  const choices = categoryChoices(categories, accounts);
  const current = choices.find(c => c.id === selected);
  const platformName = sites.find(s => s.id === platform)?.name ?? 'Semua platform';
  // On a phone the categories are chips to tap, as in the FigCraft HP screens; "Tanpa kategori" only when it has accounts.
  if (PHONE) return (
    <div className="catbar catbar--chips" role="group" aria-label="Filter kategori">
      {choices.filter(c => c.id !== 'uncategorized' || c.count).map(c => (
        <button type="button" className="chip" data-do="filter" data-id={c.id} aria-pressed={c.id === selected} key={c.id}>{c.name}</button>
      ))}
      <button type="button" className="ibtn ibtn--sm ibtn--ring" data-do="categories" aria-label="Kelola kategori" title="Buat atau kelola kategori"><Icon name="plus" /></button>
    </div>
  );
  const site = sites.find(s => s.id === platform);
  return (
    <>
      <div className="catbar">
        <Filter id="category-filter" act="category-menu" kind="category" value={selected} text={selected === 'all' ? 'Kategori' : current.name} on={selected !== 'all'} clear="filter" clearId="all" what="kategori" />
        <Filter id="platform-filter" act="platform-menu" kind="platform" value={platform} text={site?.name ?? 'Platform'} on={Boolean(site)} clear="platform-filter" clearId="" what="platform" />
      </div>
      {summary && <p className="filter-sum">{summary}{' · '}<button type="button" data-do="clear-filters">Hapus filter</button></p>}
    </>
  );
}

/** A filter of equal width: its value without a count; once set it is green with a ✕ that clears it. */
const Filter = ({ id, act, kind, value, text, on, clear, clearId, what }) => (
  <span className={`filter${on ? ' is-on' : ''}`}>
    <button type="button" id={id} className="btn btn--sm picker" data-do={act} value={value} aria-haspopup="menu" aria-expanded={ui.menu?.kind === kind} aria-label={`Filter ${what}: ${text}`} title={text}>
      <span>{text}</span>{!on && <Icon name="chevD" size="sm" />}
    </button>
    {on && <button type="button" className="filter__x" data-do={clear} data-id={clearId} aria-label={`Hapus filter ${what}`} title={`Hapus filter ${what}`}><Icon name="close" size="sm" /></button>}
  </span>
);

/** The account's platforms right under its row (not a floating menu): show one, or open another. */
function PlatformList({ a, tabs, shown }) {
  const box = useRef(null);
  useLayoutEffect(() => { growHeight(box.current); }, []);
  return (
    <ul className="plist" ref={box} aria-label={`Platform ${a.label}`}>
      {tabs.map(t => (
        <li key={t.id}>
          <button type="button" className={`plist__item${shown.has(t.id) ? ' is-on' : ''}`} data-do="platform-show" data-id={t.id} aria-current={shown.has(t.id) || undefined}>
            <PlatformIcon t={t} /><span>{t.siteName}</span><small>{A.placeText(t, shown)}</small>
          </button>
        </li>
      ))}
      <li><button type="button" className="plist__item plist__add" data-do="open-tab" data-id={a.id}><Icon name="plus" size="sm" /><span>Buka platform lain</span></button></li>
    </ul>
  );
}

function Accounts({ state }) {
  const list = useRef(null);
  const loaded = Boolean(state);
  const accounts = state?.accounts ?? [];
  const categories = state?.categories ?? [];
  // A deleted category cannot stay selected. The narrow sidebar has no filter, so it shows everyone.
  const selected = ui.category === 'uncategorized' || categories.some(c => c.id === ui.category) ? ui.category : 'all';
  const filter = ui.mini ? 'all' : selected;
  const shown = new Set(state ? G.shownIds(state.view) : []);
  const query = ui.search.trim().toLowerCase();
  const count = test => accounts.filter(test).length;
  // A removed platform cannot stay selected; the narrow sidebar shows everyone.
  const platform = (state?.sites ?? []).some(s => s.id === ui.platform) ? ui.platform : '';
  // One row per account; listed when it has a tab of the platform and any tab matches the search.
  const found = A.perAccount(accounts).filter(tabs => A.matches(tabs, query, ui.mini ? '' : platform));
  const groups = categories.length
    ? [...categories, { id: null, name: 'Tanpa kategori' }]
        .filter(c => filter === 'all' || (filter === 'uncategorized' ? c.id === null : c.id === filter))
        .map(c => ({ ...c, items: found.filter(tabs => (tabs[0].category ?? null) === c.id) }))
        .filter(g => g.items.length)
    : [{ id: null, name: '', items: found.filter(tabs => filter !== 'uncategorized' || (tabs[0].category ?? null) === null) }].filter(g => g.items.length);
  const listed = groups.map(g => g.items.map(tabs => tabs.map(a => a.id).join('+')).join()).join('|');
  useLayoutEffect(() => { if (loaded && ui.tab === 'accounts') revealList([...list.current.querySelectorAll('.section-label, li, :scope > p')].slice(0, 14), { x: -10, y: 0, stagger: 0.03 }); }, [loaded, ui.tab, ui.category, listed]);
  useLayoutEffect(() => { const open = list.current.querySelector('li.open .detail__clip'); if (open) revealList([open.firstElementChild, ...open.querySelectorAll('.menu__item, .menu__sep')], { y: 12 }); }, [ui.openRow]);
  const row = tabs => {
    // The row stands for the tab on screen, else an open one, else the first.
    const a = tabs.find(t => shown.has(t.id)) ?? tabs.find(t => t.live) ?? tabs[0];
    const now = status(a, shown), detail = PHONE && ui.openRow === a.id, sync = syncInfo(state, a.id);
    // Space goes to the name first, then the platforms; the status is a dot with its name as the tooltip.
    const [key, text] = A.accountStatus(tabs);
    const open = !PHONE && !ui.mini && ui.stackOpen === a.account;
    return (
      <li className={`srow${detail ? ' open' : ''}${key === 'tidur' ? ' is-asleep' : ''}`} data-account={a.id} data-acct={a.account} data-st={STATUS_KEY[now]} key={a.account}>
        <div className="srow__line">
          <button type="button" className="sitem" title={a.label} data-do={PHONE ? 'row' : 'show'} data-id={a.id} aria-expanded={PHONE ? detail : undefined} aria-label={`${a.label}, ${text}`}>
            <Tile account={a} accounts={accounts} />
            <i className={`sdot sdot--${key}`} title={text} aria-hidden="true" />
            <span className="cell__text meta"><b>{a.label}</b>{sync && <span className={`sync-chip sync-chip--${sync.tone}`}>{sync.label}</span>}</span>
          </button>
          <PlatformStack tabs={tabs} shown={shown} act="stack" id={a.account} open={open} label={a.label} />
        </div>
        {open && <PlatformList a={a} tabs={tabs} shown={shown} />}
        {PHONE && (
          <div className="detail">
            <div className="detail__clip">
              <p className="muted">{`${a.siteName} · ${a.origin} · ${now}`}</p>
              <div className="menu-list" role="group" aria-label={`Tindakan akun ${a.label}`}><AccountActions a={a} state={state} /></div>
            </div>
          </div>
        )}
      </li>
    );
  };
  const total = A.perAccount(accounts).length, listedCount = groups.reduce((n, g) => n + g.items.length, 0);
  const summary = A.filterSummary(listedCount, total, filter !== 'all' || Boolean(platform));
  return (
    <section id="tab-accounts" className="sidetab" aria-label="Akun tersimpan" hidden={ui.tab !== 'accounts'}>
      <p id="counts" className="sr-only">{state && `${accounts.length} tersimpan · ${count(a => a.live)} hidup · ${count(a => a.live && !a.asleep && shown.has(a.id))} terlihat · ${count(a => a.asleep)} tidur`}</p>
      <label className="inwrap search-wrap"><Icon name="search" /><input id="search" className="input" type="search" placeholder="Cari akun atau platform" aria-label="Cari akun atau platform" /></label>
      {loaded && <CategoryBar categories={categories} accounts={accounts} selected={selected} sites={state.sites} platform={platform} summary={summary} />}
      <div id="accounts" ref={list}>
        {groups.map(g => (
          <div className="group" data-category={g.id ?? ''} key={g.id ?? 'none'}>
            {g.name && <h3 className="section-label"><span>{g.name}</span><span>{g.items.length}</span></h3>}
            <ul aria-label={g.name || 'Akun'}>{g.items.map(row)}</ul>
          </div>
        ))}
        {(filter !== 'all' || platform) && !groups.length && <p className="muted">{query ? 'Tidak ada akun yang cocok dengan filter ini.' : 'Belum ada akun di filter ini.'}</p>}
      </div>
      <button type="button" className="btn side__add" data-do="add" aria-label="Tambah akun" title="Tambah akun"><Icon name="plus" size="sm" /><span>Tambah akun</span></button>
    </section>
  );
}

// ---------- the rooms: the prototype's table card, segmented tabs and list-and-detail ----------
const clock = seconds => new Date(seconds * 1000).toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit' });
/** Today only the time, else the date too. */
const when = seconds => {
  if (!seconds) return '-';
  const d = new Date(seconds * 1000);
  return d.toDateString() === new Date().toDateString() ? clock(seconds) : `${d.toLocaleDateString('id-ID', { day: 'numeric', month: 'short' })} ${clock(seconds)}`;
};
const accountName = (state, id) => state?.accounts.find(a => a.id === id)?.label ?? 'Akun dihapus';
const accountsText = (state, ids) => {
  if (!ids?.length) return '-';
  const names = ids.map(id => accountName(state, id));
  return names.length > 2 ? `${names[0]} dan ${names.length - 1} lainnya` : names.join(', ');
};
const runName = (state, kind, target) => kind === 'rekaman'
  ? `Skrip: ${state.recordings.find(r => r.id === target)?.name ?? 'dihapus'}`
  : kind === 'data' ? `Data: ${state.tables.find(t => t.id === target)?.name ?? 'dihapus'}`
  : kind === 'workflow' ? `Workflow: ${state.workflows?.find(w => w.id === target)?.name ?? 'dihapus'}` : 'Agent';
const taskRuns = (state, t) => t.run ? runName(state, t.run.kind, t.run.target) : t.agent ? `Agent: ${t.agent}` : 'Agent';
const taskAccounts = (state, t) => t.run?.kind === 'rekaman' || t.run?.kind === 'workflow' ? accountsText(state, t.run.accounts)
  : t.run?.kind === 'data' ? accountName(state, state.tables.find(x => x.id === t.run.target)?.account) : t.account ? accountName(state, t.account) : '-';
const repeatText = j => {
  const at = j.time.replace(':', '.');
  return j.repeat === 'mingguan' ? `tiap ${DAYS[j.day]} ${at}` : j.repeat === 'jam' ? `tiap ${j.every} jam dari ${at}` : `tiap hari ${at}`;
};
/** The next run by this PC's clock, as the backend counts slots (schedules run only while the app is open). */
function nextRun(j) {
  if (j.paused) return '-';
  const [h, m] = j.time.split(':').map(Number), now = new Date();
  const at = day => { const t = new Date(now); t.setDate(t.getDate() + day); t.setHours(h, m, 0, 0); return t; };
  let next = at(0);
  if (j.repeat === 'jam') {
    while (next <= now && next.getDate() === now.getDate()) next = new Date(next.getTime() + j.every * 3600e3);
    if (next.getDate() !== now.getDate()) next = at(1);
  } else if (j.repeat === 'mingguan') {
    let add = (j.day - now.getDay() + 7) % 7;
    if (add === 0 && next <= now) add = 7;
    next = at(add);
  } else if (next <= now) next = at(1);
  const days = Math.round((new Date(next).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / 864e5);
  const time = next.toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit' });
  return days === 0 ? `hari ini ${time}` : days === 1 ? `besok ${time}` : `${DAYS[next.getDay()]} ${time}`;
}

/** Rows and cards of a room come in with the theme's list motion when the room (or its view) opens. */
function useReveal(visible, key = '') {
  const root = useRef(null);
  useLayoutEffect(() => { if (visible) revealList([...root.current.querySelectorAll('.tcard, .rsplit__list, .rsplit__detail, .tbl__row')].slice(0, 18), { y: 10, stagger: 0.025 }); }, [visible, key]);
  return root;
}

/** The prototype's segmented tabs. Pressed: the thumb slides over (the theme's clip indicator). */
function Segmented({ items, value, field, label, onPick }) {
  const root = useRef(null), thumb = useRef(null), first = useRef(true);
  useLayoutEffect(() => {
    clipIndicator(thumb.current, root.current.querySelector('[aria-pressed="true"]'), { animate: !first.current, radius: 8 });
    first.current = false;
  }, [value]);
  useEffect(() => {
    const redraw = () => clipIndicator(thumb.current, root.current.querySelector('[aria-pressed="true"]'), { animate: false, radius: 8 });
    const observer = new ResizeObserver(redraw);
    observer.observe(root.current);
    return () => observer.disconnect();
  }, []);
  return (
    <div className="seg tseg" ref={root} role="group" aria-label={label}>
      <span className="seg__thumb" ref={thumb} />
      {items.map(([id, text]) => onPick
        ? <button type="button" aria-pressed={id === value} key={id} onClick={() => onPick(id)}>{text}</button>
        : <button type="button" data-do="set-ui" data-key={field} data-id={id} aria-pressed={id === value} key={id}>{text}</button>)}
    </div>
  );
}

const Find = ({ value, set, label }) => <label className="inwrap tsearch"><Icon name="search" /><input className="input" type="search" placeholder={label} aria-label={label} value={value} onChange={e => set(e.target.value)} /></label>;
const has = (q, ...parts) => !q || parts.join(' ').toLowerCase().includes(q);

/** The prototype's table: `cols` are [label, width, hide below this window width (1240 or 1000)]. */
function Table({ cols, label, id, empty, children }) {
  const template = below => cols.filter(c => !(below && c[2] >= below)).map(c => c[1]).join(' ');
  return (
    <div className="tbl" id={id} role="table" aria-label={label} style={{ '--c0': template(0), '--c1': template(1240), '--c2': template(1000) }}>
      <div className="tbl__row tbl__head" role="row">{cols.map(([text, , hide], i) => <span role="columnheader" data-hide={hide} key={i}>{text}</span>)}</div>
      {children}
      {empty && <p className="tbl__empty muted">{empty}</p>}
    </div>
  );
}
const Row = ({ cols, cells, ...props }) => <div className="tbl__row" role="row" {...props}>{cells.map((cell, i) => <span role="cell" data-hide={cols[i][2]} key={i}>{cell}</span>)}</div>;
const Pill = ({ tone, children }) => <span className={`pill pill--${tone}`}>{children}</span>;
const Trash = ({ act, id, label }) => <button type="button" className="ibtn ibtn--sm ibtn--flat" data-do={act} data-id={id} aria-label={label} title={label}><Icon name="trash" /></button>;

/** List on the left, the open item on the right; below 880px the list is a drop-down above it. */
function Split({ room, items, picked, label, empty, children }) {
  const [find, setFind] = useState('');
  const detail = useRef(null);
  const q = find.trim().toLowerCase();
  useLayoutEffect(() => { if (detail.current) revealList([...detail.current.children].slice(0, 8), { y: 8, stagger: 0.03 }); }, [picked]);
  return (
    <div className="rsplit">
      <div className="rsplit__list">
        <Find value={find} set={setFind} label={label} />
        {items.length > 0 && (
          <select className="select rsplit__select" aria-label={label} value={picked ?? ''} onChange={e => update({ pick: { ...ui.pick, [room]: e.target.value } })}>
            {items.map(x => <option value={x.id} key={x.id}>{x.title}</option>)}
          </select>
        )}
        <ul>
          {items.filter(x => has(q, x.title, x.meta)).map(x => (
            <li key={x.id}>
              <button type="button" className="rsplit__item" data-do="pick" data-room={room} data-id={x.id} aria-current={x.id === picked}>
                <span className="rsplit__icon"><Icon name={x.icon} /></span>
                <span className="meta"><b>{x.title}</b><small>{x.meta}</small></span>
              </button>
            </li>
          ))}
        </ul>
        {!items.length && <p className="muted">{empty}</p>}
      </div>
      <div className="rsplit__detail" ref={detail}>{children}</div>
    </div>
  );
}

const DetailHead = ({ title, pills, children }) => (
  <header className="dhead">
    <h2>{title}</h2>
    {pills}
    <span className="dhead__space" />
    {children}
  </header>
);

const AGENT_MAX = [['none', 'none'], ['read', 'read'], ['act', 'act']];
/** Platform: every field of a site module, as in the prototype. The records after the domains are notes only. */
function SiteForm({ site }) {
  const [agentMax, setAgentMax] = useState(site?.agentMax ?? 'none');
  const [error, setError] = useState('');
  const fail = useRef(null);
  const submit = async event => {
    event.preventDefault();
    const values = Object.fromEntries(new FormData(event.currentTarget));
    try { setError(''); await saveSite(site?.id ?? null, { ...values, agentMax }); } catch (problem) { setError(String(problem?.message ?? problem)); requestAnimationFrame(() => shake(fail.current)); }
  };
  const field = (name, label, value, props = {}) => <label className="field"><span>{label}</span><input className="input" name={name} defaultValue={value ?? ''} autoComplete="off" {...props} /></label>;
  return (
    <form className="site-form" onSubmit={submit} onReset={() => { setAgentMax(site?.agentMax ?? 'none'); setError(''); }}>
      <DetailHead title={site ? site.name : 'Platform baru'} pills={site && <Pill tone="plain">{`id: ${site.id}`}</Pill>} />
      <p className="muted">Akun baru dari platform ini langsung memakai alamat dan domain di sini. Akun yang sudah ada tidak berubah.</p>
      <div className="form-grid">
        {field('name', 'Nama platform', site?.name, { maxLength: 60 })}
        {field('address', 'Alamat awal', site?.startUrl, { placeholder: 'https://contoh.com' })}
        {field('domains', 'Daftar domain', site?.domains?.join(', '), { placeholder: 'contoh.com, cdn.contoh.com' })}
        {field('loginDomains', 'Domain login (loginDomains)', site?.loginDomains?.join(', '), { placeholder: 'login.contoh.com' })}
        {field('termsUrl', 'Alamat Terms (terms.url)', site?.termsUrl, { placeholder: 'https://contoh.com/terms' })}
        {field('checkedOn', 'Terms dicek pada (checkedOn)', site?.checkedOn, { type: 'date' })}
        {field('uploadFolders', 'Folder unggah (uploadFolders)', site?.uploadFolders?.join(', '), { placeholder: 'C:\\Unggah' })}
        <div className="field"><span>Batas agent (agentMax)</span><Segmented items={AGENT_MAX} value={agentMax} onPick={setAgentMax} label="Batas agent" /></div>
      </div>
      <p className="muted">Domain login, Terms, folder unggah, dan batas agent adalah catatan Anda: RJ Tools tidak membatasi agent per platform. Batas selain none perlu alamat Terms dan tanggal dicek.</p>
      <p className="form-error" role="alert" ref={fail}>{error}</p>
      <footer className="dfoot">
        {site && <button type="button" className="btn btn--sm btn--danger" data-do="site-delete" data-id={site.id}><Icon name="trash" size="sm" />Hapus platform</button>}
        <span className="dhead__space" />
        <button type="reset" className="btn btn--sm">Batal</button>
        <button type="submit" className="btn btn--sm btn--primary"><Icon name="check" size="sm" />Simpan</button>
      </footer>
    </form>
  );
}

function Sites({ state }) {
  const visible = ui.tab === 'sites';
  const sites = state?.sites ?? [];
  const picked = ui.pick.sites === 'baru' ? 'baru' : sites.find(s => s.id === ui.pick.sites)?.id ?? sites[0]?.id ?? 'baru';
  const root = useReveal(visible);
  const items = sites.map(s => ({ id: s.id, icon: 'globe', title: s.name, meta: `${state.accounts.filter(a => a.site === s.id).length} akun · ${s.startUrl}` }));
  return (
    <section id="tab-sites" className="sidetab room" aria-label="Platform" hidden={!visible} ref={root}>
      <Split room="sites" items={picked === 'baru' ? [...items, { id: 'baru', icon: 'plus', title: 'Platform baru', meta: 'belum disimpan' }] : items} picked={picked} label="Cari platform" empty="Belum ada platform.">
        {state && <SiteForm site={sites.find(s => s.id === picked)} key={picked} />}
      </Split>
    </section>
  );
}

const STEP = { click: 'klik', fill: 'ketik', select: 'pilih', check: 'centang', key: 'tombol', enter: 'enter', wheel: 'gulir', move: 'arahkan', submit: 'kirim' };
function RecordingDetail({ r, state }) {
  const [steps, setSteps] = useState(null);
  useEffect(() => {
    let live = true;
    invoke('get_recording', { id: r.id }).then(list => live && setSteps(list), problem => live && setSteps(String(problem)));
    return () => { live = false; };
  }, [r.id, r.materials?.join()]);
  const texts = state.materials.filter(m => m.kind !== 'file');
  return (
    <>
      <DetailHead title={r.name} pills={<><Pill tone="info">rekaman</Pill><Pill tone="plain">{`${r.steps} langkah`}</Pill></>}>
        <button type="button" className="btn btn--sm" data-do="task-recording" data-id={r.id}><Icon name="clipboard" size="sm" />Jadikan tugas</button>
        <button type="button" className="btn btn--sm btn--primary" data-do="record-play" data-id={r.id}><Icon name="play" size="sm" />Putar di panel terpilih</button>
      </DetailHead>
      <p className="muted">Langkah ketik bisa memakai Bahan: teks yang sama untuk semua akun, atau kumpulan yang memberi tiap akun baris berikutnya. Langkah yang elemennya belum muncul ditunggu sampai 10 detik.</p>
      {typeof steps === 'string' && <p className="form-error">{steps}</p>}
      <ol className="rsteps" aria-label={`Langkah ${r.name}`}>
        {Array.isArray(steps) && steps.map((s, i) => (
          <li key={i}>
            <span className="rsteps__n">{i + 1}</span>
            <b className="rsteps__act">{STEP[s.kind] ?? s.kind}</b>
            <span className="rsteps__target" title={s.target}>{s.target || '-'}</span>
            <span className="rsteps__value muted">{s.material ? `bahan: ${state.materials.find(m => m.id === s.material)?.name ?? 'dihapus'}` : typeof s.value === 'string' ? s.value : ''}</span>
            {s.kind === 'fill' && (
              <select className="select rsteps__bind" aria-label={`Isi langkah ${i + 1}`} value={s.material ?? ''} onChange={e => bindStep(r.id, i, e.target.value).catch(problem => update({ error: String(problem?.message ?? problem) }))}>
                <option value="">Teks rekaman</option>
                {texts.map(m => <option value={m.id} key={m.id}>{`Bahan: ${m.name}`}</option>)}
              </select>
            )}
          </li>
        ))}
      </ol>
      <footer className="dfoot">
        <button type="button" className="btn btn--sm" data-do="playback-stop"><Icon name="pause" size="sm" />Hentikan pemutaran</button>
        <span className="dhead__space" />
        <button type="button" className="btn btn--sm btn--danger" data-do="record-delete" data-id={r.id}><Icon name="trash" size="sm" />Hapus rekaman</button>
      </footer>
    </>
  );
}

function ScriptDetail({ x }) {
  return (
    <>
      <DetailHead title={x.name} pills={<><Pill tone="plain">skrip tempel</Pill><Pill tone="plain">{`${x.length.toLocaleString('id-ID')} karakter`}</Pill></>}>
        <button type="button" className="btn btn--sm" data-do="script-edit" data-id={x.id}><Icon name="edit" size="sm" />Ubah skrip</button>
        <button type="button" className="btn btn--sm btn--primary" data-do="script-run" data-id={x.id}><Icon name="play" size="sm" />Jalankan di panel terpilih</button>
      </DetailHead>
      <p className="muted">Skrip tempel (seperti bookmarklet) berjalan di satu panel, hanya saat Anda menekan tombolnya. Pilih satu panel dulu (menu panel, Pilih panel), atau biarkan hanya satu panel yang tampil.</p>
      <p className="muted"><b>Hati-hati:</b> skrip berjalan sebagai halaman yang sedang login di akun itu, jadi bisa membaca dan mengubah apa pun yang bisa dilakukan akun tersebut. Skrip tempelan dari orang lain bisa mencuri sesi atau akun Anda. Skrip tersimpan di PC ini, tidak bisa dilihat atau dijalankan agent, tidak ikut Kendali Bersama, dan tidak bisa dijadwalkan.</p>
      <footer className="dfoot"><span className="dhead__space" /><button type="button" className="btn btn--sm btn--danger" data-do="script-delete" data-id={x.id}><Icon name="trash" size="sm" />Hapus skrip</button></footer>
    </>
  );
}

function Scripts({ state }) {
  const visible = ui.tab === 'scripts';
  const root = useReveal(visible);
  const recordings = state?.recordings ?? [], scripts = state?.scripts ?? [];
  const items = [
    ...recordings.map(r => ({ id: r.id, icon: 'record', title: r.name, meta: `rekaman · ${r.steps} langkah` })),
    ...scripts.map(x => ({ id: x.id, icon: 'code', title: x.name, meta: `skrip tempel · ${x.length.toLocaleString('id-ID')} karakter` })),
  ];
  const picked = items.find(x => x.id === ui.pick.scripts)?.id ?? items[0]?.id;
  const recording = recordings.find(r => r.id === picked), script = scripts.find(x => x.id === picked);
  return (
    <section id="tab-scripts" className="sidetab room" aria-label="Skrip" hidden={!visible} ref={root}>
      <Split room="scripts" items={items} picked={picked} label="Cari skrip" empty="Belum ada skrip.">
        {recording ? <RecordingDetail r={recording} state={state} key={recording.id} />
          : script ? <ScriptDetail x={script} key={script.id} />
          : <p className="muted">Belum ada skrip. Tekan Rekam aksi untuk merekam langkah Anda di satu panel, atau Tambah skrip untuk menempel skrip Anda sendiri.</p>}
      </Split>
    </section>
  );
}

const TASK_VIEWS = [['antrean', 'Antrean'], ['jadwal', 'Jadwal'], ['riwayat', 'Riwayat']];
const QUEUE_COLS = [['Tugas', 'minmax(0, 1fr)'], ['Menjalankan', '200px', 1240], ['Akun', '160px'], ['Mulai', '120px', 1000], ['Status', '120px'], ['', '112px']];
const HISTORY_COLS = [['Tugas', 'minmax(0, 1fr)'], ['Menjalankan', '200px', 1240], ['Akun', '160px'], ['Selesai', '120px', 1000], ['Status', '120px'], ['', '40px']];
const SCHEDULE_COLS = [['Jadwal', 'minmax(0, 1fr)'], ['Menjalankan', '200px', 1240], ['Ulang', '180px'], ['Berikutnya', '140px', 1000], ['Status', '100px'], ['', '136px']];
function Tasks({ state }) {
  const visible = ui.tab === 'tasks', view = ui.taskView;
  const [find, setFind] = useState('');
  const root = useReveal(visible, view);
  const q = find.trim().toLowerCase();
  const tasks = (state?.tasks ?? []).filter(t => has(q, t.title, t.result ?? '', state && taskRuns(state, t)));
  const schedules = (state?.schedules ?? []).filter(j => has(q, j.target, state && runName(state, j.kind, j.target)));
  const queue = tasks.filter(t => t.status !== 'selesai').reverse(), done = tasks.filter(t => t.status === 'selesai').reverse();
  const title = t => <span className="cell__text"><b>{t.title}</b>{t.result && <small className="task__result">{t.result}</small>}</span>;
  return (
    <section id="tab-tasks" className="sidetab room" aria-label="Tugas" hidden={!visible} ref={root}>
      <div className="tcard">
        <div className="tcard__top"><Segmented items={TASK_VIEWS} value={view} field="taskView" label="Tampilan tugas" /><Find value={find} set={setFind} label="Cari tugas" /></div>
        {view === 'antrean' && (
          <Table id="tasks" cols={QUEUE_COLS} label="Antrean tugas" empty={!queue.length && 'Belum ada tugas. Tugas untuk agent menunggu di sini sampai agent mengambilnya (take_task); skrip rekaman dan tabel Data langsung berjalan.'}>
            {queue.map(t => {
              const [text, tone] = TASK_STATUS[t.status] ?? [t.status, 'plain'];
              return <Row cols={QUEUE_COLS} data-task={t.id} key={t.id} cells={[
                title(t), taskRuns(state, t), taskAccounts(state, t), t.status === 'antre' ? 'menunggu' : when(t.created), <Pill tone={tone}>{text}</Pill>,
                <span className="tbl__tools">{t.status === 'gagal' && <button type="button" className="btn btn--sm" data-do="task-retry" data-id={t.id}>Ulangi</button>}<Trash act="task-delete" id={t.id} label={`Hapus tugas: ${t.title}`} /></span>,
              ]} />;
            })}
          </Table>
        )}
        {view === 'riwayat' && (
          <Table id="tasks" cols={HISTORY_COLS} label="Riwayat tugas" empty={!done.length && 'Belum ada tugas yang selesai.'}>
            {done.map(t => <Row cols={HISTORY_COLS} data-task={t.id} key={t.id} cells={[title(t), taskRuns(state, t), taskAccounts(state, t), when(t.updated), <Pill tone="good">selesai</Pill>, <Trash act="task-delete" id={t.id} label={`Hapus tugas: ${t.title}`} />]} />)}
          </Table>
        )}
        {view === 'jadwal' && (
          <Table id="schedules" cols={SCHEDULE_COLS} label="Jadwal" empty={!schedules.length && 'Belum ada jadwal. Jadwal berjalan menurut jam PC ini, hanya saat aplikasi terbuka; yang terlambat lebih dari 15 menit dilewati. Skrip tempel tidak bisa dijadwalkan.'}>
            {schedules.map(j => <Row cols={SCHEDULE_COLS} data-schedule={j.id} key={j.id} cells={[
              <b>{j.kind === 'tugas' ? j.target : runName(state, j.kind, j.target).replace(/^\w+: /, '')}</b>,
              j.kind === 'tugas' ? 'Agent' : j.kind === 'workflow' ? `${runName(state, j.kind, j.target)} · ${accountsText(state, j.accounts)}` : runName(state, j.kind, j.target), repeatText(j), nextRun(j),
              <Pill tone={j.paused ? 'warn' : 'good'}>{j.paused ? 'dijeda' : 'aktif'}</Pill>,
              <span className="tbl__tools"><button type="button" className="btn btn--sm" data-do="schedule-toggle" data-id={j.id}>{j.paused ? 'Lanjutkan' : 'Jeda'}</button><Trash act="schedule-delete" id={j.id} label={`Hapus jadwal ${repeatText(j)}`} /></span>,
            ]} />)}
          </Table>
        )}
      </div>
    </section>
  );
}

const MAT_VIEWS = [['semua', 'Semua'], ['teks', 'Teks'], ['file', 'File'], ['kumpulan', 'Kumpulan']];
const MAT_COLS = [['Nama', 'minmax(0, 1fr)'], ['Jenis', '110px'], ['Isi', '260px', 1000], ['Dipakai oleh', '200px', 1240], ['Diubah', '120px', 1000], ['', '112px']];
function Materials({ state }) {
  const visible = ui.tab === 'materials', view = ui.matView;
  const [find, setFind] = useState('');
  const root = useReveal(visible, view);
  const q = find.trim().toLowerCase();
  const list = (state?.materials ?? []).filter(m => (view === 'semua' || m.kind === view) && has(q, m.name, m.detail));
  return (
    <section id="tab-materials" className="sidetab room" aria-label="Bahan" hidden={!visible} ref={root}>
      <div className="tcard">
        <div className="tcard__top"><Segmented items={MAT_VIEWS} value={view} field="matView" label="Jenis bahan" /><Find value={find} set={setFind} label="Cari bahan" /></div>
        <Table id="materials" cols={MAT_COLS} label="Daftar bahan" empty={!list.length && (q || view !== 'semua' ? 'Tidak ada bahan yang cocok.' : 'Belum ada bahan.')}>
          {list.map(m => <Row cols={MAT_COLS} data-material={m.id} key={m.id} cells={[
            <b>{m.name}</b>, <Pill tone={m.kind === 'kumpulan' ? 'info' : 'plain'}>{m.kind}</Pill>, <span className="tbl__clip" title={m.detail}>{m.detail}</span>,
            <span className={m.usedBy?.length ? 'tbl__clip' : 'muted'}>{m.usedBy?.length ? m.usedBy.join(', ') : 'tidak dipakai'}</span>, when(m.updated),
            <span className="tbl__tools"><button type="button" className="btn btn--sm" data-do="material-copy" data-id={m.id} title={m.kind === 'file' ? 'Salin path file' : 'Salin isi'}>Salin</button><Trash act="material-delete" id={m.id} label={`Hapus bahan: ${m.name}`} /></span>,
          ]} />)}
        </Table>
        <p className="muted tcard__note">Agent membaca Bahan lewat list_materials dan get_material (file untuk upload_file). Bahan tersimpan di PC ini tanpa enkripsi: jangan simpan kata sandi atau kode di sini.</p>
      </div>
    </section>
  );
}

function TableDetail({ t, state }) {
  const [rows, setRows] = useState(null);
  useEffect(() => {
    let live = true;
    invoke('get_table', { id: t.id }).then(list => live && setRows(list), problem => live && setRows(String(problem)));
    return () => { live = false; };
  }, [t.id, t.fetched]);
  const shown = Array.isArray(rows) ? rows.slice(0, 201) : [];
  const width = Math.max(1, ...shown.map(r => r.length));
  const cols = Array.from({ length: width }, (_, i) => [shown[0]?.[i] ?? '', 'minmax(120px, 1fr)']);
  return (
    <>
      <DetailHead title={t.name} pills={<><Pill tone="plain">{`${t.rows} baris`}</Pill>{t.fetched ? <Pill tone="good">{`diambil ${when(t.fetched)}`}</Pill> : <Pill tone="warn">belum diambil</Pill>}</>}>
        <button type="button" className="btn btn--sm" data-do="table-fetch" data-id={t.id}><Icon name="refresh" size="sm" />Ambil ulang</button>
        <button type="button" className="btn btn--sm" data-do="table-export" data-id={t.id}><Icon name="download" size="sm" />Ekspor CSV</button>
        <Trash act="table-delete" id={t.id} label={`Hapus tabel: ${t.name}`} />
      </DetailHead>
      <p className="muted">{`${accountName(state, t.account)}, tabel ke-${t.index} di halamannya. Hanya teks yang terlihat yang diambil.`}</p>
      {typeof rows === 'string' && <p className="form-error">{rows}</p>}
      {shown.length > 0 && (
        <div className="tbl-scroll">
          <Table id="data-rows" cols={cols} label={`Isi tabel ${t.name}`} empty={rows.length > 201 && `${rows.length - 201} baris lagi tidak ditampilkan. Ekspor untuk semuanya.`}>
            {shown.slice(1).map((r, i) => <Row cols={cols} key={i} cells={cols.map((_, c) => r[c] ?? '')} />)}
          </Table>
        </div>
      )}
    </>
  );
}

function Data({ state }) {
  const visible = ui.tab === 'data';
  const root = useReveal(visible);
  const tables = state?.tables ?? [];
  const picked = tables.find(t => t.id === ui.pick.data)?.id ?? tables[0]?.id;
  const items = tables.map(t => ({ id: t.id, icon: 'grid', title: t.name, meta: `${accountName(state, t.account)} · ${t.rows} baris` }));
  const table = tables.find(t => t.id === picked);
  return (
    <section id="tab-data" className="sidetab room" aria-label="Data" hidden={!visible} ref={root}>
      <Split room="data" items={items} picked={picked} label="Cari tabel" empty="Belum ada tabel.">
        {table ? <TableDetail t={table} state={state} key={table.id} />
          : <p className="muted">Belum ada tabel. Buka halaman yang berisi tabel di panel akun, lalu tekan Tambah tabel. Tabel disimpan dengan namanya, bisa diambil ulang, dijadwalkan di Tugas, dan diekspor ke CSV.</p>}
      </Split>
    </section>
  );
}

const DOWNLOAD_COLS = [['File', 'minmax(0, 1fr)'], ['Akun', '140px'], ['Asal', '200px', 1000], ['Mulai', '110px'], ['Status', '100px'], ['', '168px']];
function Downloads({ state }) {
  const visible = ui.tab === 'downloads';
  const root = useReveal(visible);
  const list = state?.downloads ?? [];
  return (
    <section id="tab-downloads" className="sidetab room" aria-label="Unduhan" hidden={!visible} ref={root}>
      <div className="tcard">
        <div className="tcard__top"><p className="muted" id="download-dir">{state && `Disimpan di ${state.downloadDir}. File tidak dibuka otomatis.`}</p></div>
        <Table id="downloads" cols={DOWNLOAD_COLS} label="Unduhan" empty={!list.length && 'Belum ada unduhan.'}>
          {list.map(d => {
            const [text, tone] = DOWNLOAD_STATUS[d.status] ?? [d.status, 'plain'];
            return <Row cols={DOWNLOAD_COLS} key={d.id} title={d.file} cells={[
              <span className="tbl__clip"><b>{d.file.split('\\').pop()}</b></span>, d.account, <span className="tbl__clip">{d.origin}</span>, when(d.started), <Pill tone={tone}>{text}</Pill>,
              d.status === 'done' ? <button type="button" className="btn btn--sm" data-do="reveal" data-id={d.id}>Tampilkan di folder</button> : '',
            ]} />;
          })}
        </Table>
      </div>
    </section>
  );
}

const LOG_COLS = [['Waktu', '110px'], ['Agent', '110px'], ['Akun', '140px'], ['Perintah', 'minmax(0, 1fr)'], ['Domain', '220px', 1000], ['Hasil', '140px']];
function Agents({ state }) {
  const visible = ui.tab === 'agents';
  const root = useReveal(visible);
  const [find, setFind] = useState('');
  const q = find.trim().toLowerCase();
  const log = (ui.log ?? []).filter(e => has(q, e.agent, e.account, e.tool, e.domain ?? '', e.result));
  return (
    <section id="tab-agents" className="sidetab room" aria-label="Akses agent AI" hidden={!visible} ref={root}>
      <div className="tcard">
        <div className="tcard__top"><p className="muted">Log agent, terbaru di atas. Tanpa isi ketikan; disimpan 30 hari.</p><Find value={find} set={setFind} label="Cari di log agent" /></div>
        <Table id="agent-log" cols={LOG_COLS} label="Log agent" empty={ui.log && !log.length && (q ? 'Tidak ada baris yang cocok.' : 'Belum ada.')}>
          {log.slice(0, 500).map((e, i) => <Row cols={LOG_COLS} key={`${e.time}-${i}`} cells={[when(e.time), e.agent, e.account || '-', e.tool, <span className="tbl__clip">{e.domain || '-'}</span>, <Pill tone={e.result === 'ok' ? 'good' : e.result === 'mulai' ? 'info' : 'warn'}>{e.result}</Pill>]} />)}
        </Table>
      </div>
      <div className="tcard agent-info">
        <p className="muted">Perintah MCP (stdio). NAMA hanya label untuk log:<code id="agent-command">{state && `"${state.agentCommand}" --agent NAMA`}</code></p>
        <p className="muted" id="agent-note">{state && (state.agentAccess ? WARNING : 'Akses agent mati di sesi ini: pipa lokal tidak terbuka.')}</p>
      </div>
    </section>
  );
}

function ToolButton({ a, act, icon, label, title, className = '', ...props }) {
  return <button type="button" className={`ibtn ibtn--sm ibtn--flat icon${className}`} data-do={act} data-id={a.id} title={title ?? label} aria-label={`${label}: ${a.label}`} {...props}><Icon name={icon} /></button>;
}

/** The theme's popover menu (Overlays.tsx: PopView and openMenu). It opens from `menu.anchor`, or at the
 *  pointer for a right click. */
function PopMenu({ menu, label, focus, children }) {
  const node = useRef(null);
  const [place, setPlace] = useState(null);
  const isContext = menu.x !== undefined; // at the pointer: a right click
  const anchor = () => document.querySelector(menu.anchor);
  const items = () => [...node.current.querySelectorAll('[role^="menuitem"]:not(:disabled)')];
  useLayoutEffect(() => {
    const width = node.current.offsetWidth, height = node.current.offsetHeight;
    if (isContext) {
      const left = Math.max(10, Math.min(menu.x, innerWidth - width - 10));
      const top = Math.max(10, Math.min(menu.y, innerHeight - height - 10));
      setPlace({ left, top, origin: `${Math.max(0, Math.min(width, menu.x - left))}px ${Math.max(0, Math.min(height, menu.y - top))}px` });
    } else {
      const from = anchor()?.getBoundingClientRect();
      if (!from) return;
      const left = Math.max(10, Math.min(['category', 'platform', 'platforms'].includes(menu.kind) ? from.left : from.right - width, innerWidth - width - 10));
      const above = from.bottom + 8 + height > innerHeight - 10 && from.top - height - 8 > 10;
      const top = above ? from.top - height - 8 : Math.max(10, Math.min(from.bottom + 8, innerHeight - height - 10));
      setPlace({ left, top, origin: `${from.left + from.width / 2 - left}px ${above ? '100%' : '0%'}` });
    }
    connectMenu(() => gsap.to(node.current, { scale: 0.96, opacity: 0, duration: motionDur(0.15), ease: 'power2.in' }));
  }, [menu.key]);
  useLayoutEffect(() => {
    if (!place) return;
    gsap.fromTo(node.current, { scale: 0.92, opacity: 0, y: -6, transformOrigin: place.origin }, { scale: 1, opacity: 1, y: 0, duration: motionDur(0.4), ease: 'back.out(2)', clearProps: 'transform,opacity' });
    (node.current.querySelector(focus ?? '[aria-checked="true"]') ?? items()[0])?.focus({ preventScroll: true });
  }, [place]);
  useEffect(() => {
    const outside = event => {
      if (event.button === 2) return;
      if (!node.current.contains(event.target) && (isContext || !anchor()?.contains(event.target))) closeMenu();
    };
    const resized = () => closeMenu();
    document.addEventListener('pointerdown', outside, true);
    addEventListener('resize', resized);
    return () => { document.removeEventListener('pointerdown', outside, true); removeEventListener('resize', resized); };
  }, [isContext]);
  const onKeyDown = event => {
    const all = items(), at = all.indexOf(document.activeElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: all.length - 1 }[event.key];
    if (event.key === 'Tab') closeMenu({ focus: !isContext }); // the focus then moves on from the menu button
    if (to === undefined) return;
    event.preventDefault();
    all[(to + all.length) % all.length].focus();
  };
  return (
    <div className={`pop pop--${menu.kind}`} ref={node} style={place ? { left: place.left, top: place.top } : { left: -9999, top: 0 }} onKeyDown={onKeyDown}>
      <div role="menu" aria-label={label}>{children}</div>
    </div>
  );
}

const menuProps = { role: 'menuitem', tabIndex: -1 };

/** Palet perintah (Ctrl+K): scripts, materials, tools, commands and accounts in one filtered list, grouped
 *  as in the prototype. Its rows are the same data-tab / data-do buttons as elsewhere, so the shell's click
 *  handler runs them. */
const COMMANDS = [['add', 'Tambah akun'], ['search', 'Cari akun'], ['mgr-open', 'Kelola akun'], ['site-add', 'Tambah platform'], ['script-add', 'Tambah skrip'], ['record-start', 'Rekam aksi'], ['task-agent', 'Tambah tugas untuk agent'], ['material-add', 'Tambah bahan'], ['table-add', 'Tambah tabel'], ['wf-new', 'Workflow baru'], ['rail', 'Lipat atau lebarkan sidebar'], ['stop-all', 'Stop semua agent'], ['resume-all', 'Lanjutkan semua agent'], ['settings', 'Pengaturan'], ['chat', 'Obrolan agent'], ['agent-settings', 'Pengaturan agent'], ['help', 'Cara penggunaan'], ['about', 'Tentang RJ Tools']];
function Palette({ state }) {
  const node = useRef(null), input = useRef(null);
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const q = query.trim().toLowerCase();
  const rows = [
    ...state.recordings.map(r => ({ key: `r${r.id}`, group: 'Skrip', text: r.name, hint: `putar di panel terpilih · ${r.steps} langkah`, props: { 'data-do': 'record-play', 'data-id': r.id } })),
    ...state.scripts.map(x => ({ key: `s${x.id}`, group: 'Skrip', text: x.name, hint: 'jalankan di panel terpilih', props: { 'data-do': 'script-run', 'data-id': x.id } })),
    ...state.materials.map(m => ({ key: `m${m.id}`, group: 'Bahan', text: m.name, hint: `salin · ${m.kind}`, props: { 'data-do': 'material-copy', 'data-id': m.id } })),
    ...TABS.map(([id, text], i) => ({ key: `t${id}`, group: 'Buka', text, hint: `Ctrl+${i + 1}`, props: { 'data-tab': id } })),
    ...COMMANDS.map(([act, text]) => ({ key: `c${act}`, group: 'Perintah', text, props: { 'data-do': act } })),
    ...state.accounts.map(a => ({ key: `a${a.id}`, group: 'Akun', text: a.label, hint: a.siteName, props: { 'data-do': 'goto', 'data-id': a.id } })),
  ].filter(r => !q || `${r.text} ${r.hint ?? ''} ${r.group}`.toLowerCase().includes(q)).slice(0, 60);
  const pick = Math.min(active, rows.length - 1);
  useLayoutEffect(() => {
    popIn(node.current);
    input.current.focus();
    connectMenu(() => gsap.to(node.current, { scale: 0.97, opacity: 0, duration: motionDur(0.15), ease: 'power2.in' }));
    const outside = event => { if (!node.current.contains(event.target)) closeMenu(); };
    document.addEventListener('pointerdown', outside, true);
    return () => document.removeEventListener('pointerdown', outside, true);
  }, []);
  useLayoutEffect(() => { node.current.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' }); }, [pick]);
  const onKeyDown = event => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step) { event.preventDefault(); setActive(Math.max(0, Math.min(rows.length - 1, pick + step))); }
    if (event.key === 'Enter' && rows[pick]) { event.preventDefault(); node.current.querySelector('[aria-selected="true"]').click(); }
  };
  return (
    <div className="pop pop--palette" ref={node} role="dialog" aria-label="Palet perintah" onKeyDown={onKeyDown}>
      <label className="inwrap"><Icon name="search" /><input ref={input} className="input" type="search" placeholder="Cari skrip, bahan, alat, perintah, atau akun" aria-label="Cari skrip, bahan, alat, perintah, atau akun" aria-controls="palette-list" value={query} onChange={e => { setQuery(e.target.value); setActive(0); }} /></label>
      <div id="palette-list" role="listbox" aria-label="Hasil">
        {rows.map((r, i) => (
          <div role="presentation" key={r.key}>
            {r.group !== rows[i - 1]?.group && <p className="palette__group" role="presentation">{r.group.toUpperCase()}</p>}
            <button type="button" className="menu__item" role="option" tabIndex={-1} aria-selected={i === pick} onPointerMove={() => i !== pick && setActive(i)} {...r.props}>
              <span>{r.text}</span>{r.hint && <small>{r.hint}</small>}
            </button>
          </div>
        ))}
        {!rows.length && <p className="muted">Tidak ada yang cocok.</p>}
      </div>
    </div>
  );
}

/** Perlu Anda: what waits on the user, opened from the status bar. */
function Needs({ state, menu }) {
  const waiting = state.accounts.filter(a => a.agent.needsUser);
  const failed = state.downloads.filter(d => d.status === 'failed');
  const failedTasks = state.tasks.filter(t => t.status === 'gagal');
  const row = (key, title, note, button) => <li key={key}><span className="cell__text meta"><b>{title}</b><small>{note}</small></span>{button}</li>;
  return (
    <PopMenu menu={menu} label="Perlu Anda">
      <ul id="needs-user" className="needs" aria-label="Perlu Anda">
        {waiting.map(a => row(a.id, a.label, `${a.siteName} · agent menunggu Anda (misalnya CAPTCHA atau kode)`, <button type="button" className="btn btn--sm btn--primary" {...menuProps} data-do="goto" data-id={a.id}>Buka panel</button>))}
        {failed.map(d => row(d.id, d.file.split('\\').pop(), `Unduhan gagal · ${d.account} · ${when(d.started)}`, <button type="button" className="btn btn--sm" {...menuProps} data-tab="downloads">Lihat Unduhan</button>))}
        {failedTasks.map(t => row(t.id, t.title, `Tugas gagal${t.agent ? ` · agent ${t.agent}` : ''}${t.result ? ` · ${t.result}` : ''}`, <button type="button" className="btn btn--sm" {...menuProps} data-tab="tasks">Lihat Tugas</button>))}
        {!waiting.length && !failed.length && !failedTasks.length && <li className="muted">Tidak ada yang menunggu Anda.</li>}
      </ul>
    </PopMenu>
  );
}

const ADD_MENUS = {
  'add-task': ['Tambah tugas', [['task-agent', 'bot', 'Tugas untuk agent'], ['task-recording', 'record', 'Jalankan skrip rekaman'], ['task-data', 'grid', 'Ambil tabel Data'], ['task-workflow', 'branch', 'Jalankan workflow']]],
  'chat-menu': ['Obrolan agent', [['agent-settings', 'gear', 'Pengaturan agent'], ['chat-clear', 'trash', 'Kosongkan obrolan']]],
  'add-schedule': ['Tambah jadwal', [['schedule-task', 'bot', 'Jadwalkan tugas agent'], ['schedule-recording', 'record', 'Jadwalkan skrip rekaman'], ['schedule-data', 'grid', 'Jadwalkan tabel Data'], ['schedule-workflow', 'branch', 'Jadwalkan workflow']]],
};

function Menus({ state }) {
  const menu = ui.menu;
  if (!menu || !state) return null;
  if (menu.kind === 'palette') return <Palette state={state} key={menu.key} />;
  if (menu.kind === 'needs') return <Needs state={state} menu={menu} key={menu.key} />;
  if (ADD_MENUS[menu.kind]) {
    const [label, items] = ADD_MENUS[menu.kind];
    return (
      <PopMenu menu={menu} label={label} key={menu.key}>
        {items.map(([act, icon, text]) => <button type="button" className="menu__item" {...menuProps} data-do={act} key={act}><Icon name={icon} /><span>{text}</span></button>)}
      </PopMenu>
    );
  }
  if (menu.kind === 'category') {
    return (
      <PopMenu menu={menu} label="Filter kategori" key={menu.key}>
        {categoryChoices(state.categories, state.accounts).map(c => (
          <button type="button" className="menu__item" role="menuitemradio" tabIndex={-1} aria-checked={menu.value === c.id} data-do="filter" data-id={c.id} key={c.id}><Icon name="check" /><span>{c.name}</span><small>{c.count}</small></button>
        ))}
        <div className="menu__sep" role="separator" />
        <button type="button" className="menu__item" {...menuProps} data-do="categories"><Icon name="plus" /><span>Kategori baru</span></button>
      </PopMenu>
    );
  }
  if (menu.kind === 'platform') {
    return (
      <PopMenu menu={menu} label="Filter platform" key={menu.key}>
        {platformChoices(state.sites, state.accounts).map(c => (
          <button type="button" className="menu__item" role="menuitemradio" tabIndex={-1} aria-checked={menu.value === c.id} data-do="platform-filter" data-id={c.id} key={c.id || 'all'}><Icon name="check" /><span>{c.name}</span><small>{c.count}</small></button>
        ))}
      </PopMenu>
    );
  }
  if (menu.kind === 'columns') {
    return (
      <PopMenu menu={menu} label="Jumlah kolom" key={menu.key}>
        {Array.from({ length: G.MAX_CUSTOM }, (_, i) => i + 1).map(n => (
          <button type="button" className="menu__item" role="menuitemradio" tabIndex={-1} aria-checked={menu.value === `custom:${n}`} data-do="set-columns" data-id={n} key={n}><Icon name="check" /><span>{`${n} kolom`}</span></button>
        ))}
      </PopMenu>
    );
  }
  if (menu.kind === 'layouts') {
    return (
      <PopMenu menu={menu} label="Tata letak tersimpan" key={menu.key}>
        {state.slots.map((used, i) => (
          <div className="slot-row" role="none" key={i}>
            <span><b>{`Tata letak ${i + 1}`}</b><small>{used ? 'Tersimpan' : 'Kosong'}</small></span>
            <button type="button" className="btn btn--sm btn--primary" {...menuProps} data-do="load-slot" data-slot={i} disabled={!used} aria-label={`Muat tata letak ${i + 1}`}>Muat</button>
            <button type="button" className="btn btn--sm" {...menuProps} data-do="save-slot" data-slot={i} aria-label={`Simpan ke tata letak ${i + 1}`}>Simpan</button>
          </div>
        ))}
      </PopMenu>
    );
  }
  const a = state.accounts.find(x => x.id === menu.id);
  if (!a) return null;
  if (menu.kind === 'platforms') return <PlatformPicker a={a} state={state} menu={menu} key={menu.key} />;
  return <PopMenu menu={menu} label={`Aksi lain: ${a.label}`} key={menu.key}>{menu.kind === 'card' ? <CardMenu a={a} state={state} /> : <AccountActions a={a} state={state} props={menuProps} />}</PopMenu>;
}

/** "+" on a card: every platform, "Terbuka" when this account already has it (then it only switches to that tab). */
function PlatformPicker({ a, state, menu }) {
  const [query, setQuery] = useState('');
  const [cell, setCell] = useState(openPlatformIn() === 'sel');
  const q = query.trim().toLowerCase();
  const open = new Set(state.accounts.filter(t => t.account === a.account).map(t => t.site));
  const sites = state.sites.filter(s => !q || s.name.toLowerCase().includes(q));
  const onKeyDown = event => {
    if (event.key !== 'Enter') return;
    event.preventDefault();
    event.currentTarget.closest('.pop').querySelector('[data-do="platform-open"]')?.click();
  };
  return (
    <PopMenu menu={menu} label={`Buka platform di ${a.label}`} focus=".pfpick__search input">
      <p className="pfpick__title" role="presentation">{`Buka platform di ${a.label}`}</p>
      <label className="inwrap pfpick__search"><Icon name="search" /><input className="input" type="search" placeholder="Cari platform…" aria-label="Cari platform" value={query} onChange={e => setQuery(e.target.value)} onKeyDown={onKeyDown} /></label>
      {sites.map(s => {
        const has = open.has(s.id);
        return (
          <button type="button" className={`menu__item pfpick__item${has ? ' is-open' : ''}`} {...menuProps} data-do="platform-open" data-id={a.id} data-site={s.id} data-cell={cell ? '1' : ''} key={s.id}>
            <PlatformIcon t={{ site: s.id, siteName: s.name }} />
            <span className="cell__text meta"><b>{s.name}</b><small>{has ? 'Sudah terbuka di akun ini' : 'Sesi login akun ini dipakai'}</small></span>
            <em>{has ? 'Terbuka' : 'Buka'}</em>
          </button>
        );
      })}
      {!sites.length && <p className="muted pfpick__none" role="presentation">{state.sites.length ? 'Tidak ada platform yang cocok.' : 'Belum ada platform. Tambah dulu di Platform.'}</p>}
      <label className="pfpick__cell"><input type="checkbox" checked={cell} onChange={e => setCell(e.target.checked)} />Buka di sel baru, bukan sebagai tab</label>
    </PopMenu>
  );
}

/** The account's tabs, one platform each, in one login session. A click shows that tab in this cell; the tab that
 *  leaves stays alive, hidden, so its page (an OTP form, say) is still there when the user comes back. */
function TabStrip({ a, state }) {
  const tabs = (a.tabs ?? [a.id]).map(id => state.accounts.find(t => t.id === id)).filter(Boolean);
  const list = useRef(null), thumb = useRef(null);
  useLayoutEffect(() => {
    const active = list.current.querySelector('.ptab.is-active');
    const slide = ui.tabSlide?.account === a.account && ui.tabSlide;
    if (slide) {
      // This cell just switched tabs: the marker moves from the tab it showed before.
      ui.tabSlide = null;
      clipIndicator(thumb.current, list.current.querySelector(`.ptab[data-tab="${slide.from}"]`), { animate: false, radius: 7 });
    }
    clipIndicator(thumb.current, active, { animate: Boolean(slide), radius: 7 });
  });
  const onKeyDown = event => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const all = [...list.current.querySelectorAll('[role="tab"]')];
    const next = all[(all.indexOf(document.activeElement) + step + all.length) % all.length];
    next?.focus();
    next?.click();
  };
  return (
    <div className="tabbar">
      <div className="tabs" role="tablist" aria-label={`Tab platform ${a.label}`} ref={list} onKeyDown={onKeyDown}>
        <span className="tabs__thumb" ref={thumb} aria-hidden="true" />
        {tabs.map(t => {
          const own = t.id !== a.id && state.view.panels.includes(t.id), active = t.id === a.id;
          return (
            <span className={`ptab${active ? ' is-active' : ''}`} data-tab={t.id} role="presentation" key={t.id}>
              <button type="button" role="tab" className={`tab${own ? ' is-out' : ''}${t.asleep ? ' is-asleep' : ''}`} aria-selected={active} tabIndex={active ? 0 : -1}
                data-do="tab" data-id={t.id} data-from={a.id} title={own ? `${t.siteName}: punya panel sendiri` : t.siteName}><PlatformIcon t={t} /><span>{t.siteName}</span></button>
              {/* The last tab cannot be closed: an account always keeps one. */}
              {active && tabs.length > 1 && <button type="button" className="tab__x" data-do="close-tab" data-id={t.id} tabIndex={-1} aria-label={`Tutup tab ${t.siteName}: ${a.label}`} title={`Tutup tab ${t.siteName}`}><Icon name="close" size="sm" /></button>}
            </span>
          );
        })}
      </div>
      <button type="button" className="ibtn tabs__add" data-do="open-tab" data-id={a.id} aria-label={`Buka platform: ${a.label}`} aria-haspopup="dialog" aria-expanded={ui.menu?.kind === 'platforms' && ui.menu.id === a.id} title="Buka platform (Ctrl+T)"><Icon name="plus" size="sm" /></button>
    </div>
  );
}

function Card({ a, state }) {
  const view = ui.grid.view;
  // Agent status changes with every command; React patches the existing nodes, so Stop never moves from under the pointer.
  const [text, tone, key] = pill(a);
  const pillTitle = key === 'agent' ? `Dipakai: ${a.agent.busy}` : text;
  const [stopIcon, stopLabel, stopAct] = a.agent.stopped ? ['play', 'Lanjutkan agent', 'agent-resume'] : ['pause', 'Stop agent', 'agent-stop'];
  const delay = ui.grid.enter[a.id];
  // While panels move the body stays empty: a loading note must never flash through a transition.
  const note = ui.tooSmall.has(a.id) ? 'Jendela terlalu kecil' : ui.moving ? '' : ui.frozen ? 'Panel disembunyikan sementara.' : ui.placed.has(a.id) && a.live ? '' : 'Memuat panel…';
  const pillNode = useFlash(key);
  const check = useRef(null), wasPicked = useRef(ui.selected.has(a.id));
  useLayoutEffect(() => {
    const now = ui.selected.has(a.id);
    if (now && !wasPicked.current) popIn(check.current.querySelector('svg'));
    wasPicked.current = now;
  });
  const still = !a.asleep && stillFor(a);
  const picked = ui.selected.has(a.id);
  const sync = syncInfo(state, a.id);
  return (
    <section className={`card${delay === undefined ? '' : ' enter'}${picked ? ' is-selected' : ''}${sync ? ' is-synced' : ''}`} style={delay === undefined ? undefined : { '--delay': `${delay}ms` }} data-account={a.id} aria-label={`Panel ${a.label}`}>
      <header>
        <div className="top-row">
          <button type="button" ref={check} className="check sel-check card-sel" role="checkbox" aria-checked={picked} data-do="toggle-select" data-id={a.id} aria-label={`Pilih panel ${a.label}`} title={picked ? 'Batal pilih' : 'Pilih panel'}><Icon name="check" /></button>
          <Tile account={a} accounts={state.accounts} />
          <div className="title" tabIndex={0} title={`${a.label} · ${a.origin}\nSeret kepala panel untuk mengurutkan. Ctrl+klik: pilih. Ctrl+A: pilih semua. Alt+panah: pindah. Ctrl+panah: lebar kolom.`}>
            <b>{a.label}</b>
          </div>
          <span ref={pillNode} className={`cstate cstate--${tone}`} data-st={key} title={pillTitle} role="img" aria-label={`Status: ${pillTitle}`}><span className="pill-text">{text}</span></span>
          <div className="tools">
            {/* Stop shows only while an agent works here or is stopped; "Stop all" is lifted only by "resume all". */}
            {(a.agent.busy || a.agent.stopped) && <ToolButton a={a} act={stopAct} icon={stopIcon} label={stopLabel} className=" is-alert" disabled={state.agentsStopped} title={state.agentsStopped ? 'Semua agent dihentikan. Lanjutkan semua di tab Agent.' : stopLabel} />}
            <ToolButton a={a} act="max" icon="expand" label="Perbesar" title={view.maximized === a.id ? 'Kecilkan (F11)' : 'Perbesar (F11)'} aria-pressed={view.maximized === a.id} />
            <ToolButton a={a} act="more" icon="more" label="Aksi lainnya" aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'card' && ui.menu.id === a.id} />
          </div>
        </div>
        <TabStrip a={a} state={state} />
        {sync && (
          <div className="sync-row">
            <span className={`pill pill--${sync.tone} sync-pill`}>{sync.label}</span>
          </div>
        )}
        {a.popup && <div className="popup"><RowButton a={a} act="popup">{`Buka popup di sini (${a.popup})`}</RowButton><RowButton a={a} act="dismiss-popup">Abaikan</RowButton></div>}
      </header>
      <div className="body">
        {a.asleep
          ? <div className="note"><p>Panel tidur untuk menghemat memori. Bangun lagi saat dipakai agent.</p><RowButton a={a} act="wake" tone=" btn--primary">Bangunkan</RowButton></div>
          : <span>{note === 'Memuat panel…' && <i className="live" aria-hidden="true" />}{note}</span>}
        {still && <img src={still} alt="" />}
      </div>
      {!view.maximized && <span className={`corner${ui.grid.shape.columns > 1 && ui.grid.ids.indexOf(a.id) % ui.grid.shape.columns === ui.grid.shape.columns - 1 ? ' corner--left' : ''}`} aria-hidden="true" title="Tarik untuk mengubah ukuran" />}
    </section>
  );
}

function SyncBar({ state }) {
  const sync = state?.sync;
  const active = Boolean(sync?.enabled);
  const count = ui.selected.size;
  const syncCount = sync?.accounts?.length ?? count;
  const node = usePop(), counter = useFlash(count), status = useFlash(`${active}${sync?.paused}`);
  return (
    <div ref={node} id="syncbar" className={`syncbar${active ? ' is-active' : ''}`} role="toolbar" aria-label="Pilihan panel dan kendali bersama">
      {active && <span ref={status} className={`pill pill--${sync.paused ? 'warn' : 'good'}`}>{`${sync.paused ? 'Sinkron dijeda' : 'Sinkron aktif'} · ${syncCount} panel`}</span>}
      {count > 0 && <span ref={counter} className="syncbar__count">{`${count} dipilih`}</span>}
      {count > 0 && <>
        <button type="button" className="ibtn ibtn--sm ibtn--ring" data-do="minimize-selected" aria-label="Minimalkan panel terpilih" title="Minimalkan panel terpilih (Ctrl+M)"><Icon name="minus" /></button>
        <button type="button" className="ibtn ibtn--sm ibtn--ring syncbar__close" data-do="close-selected" aria-label="Tutup panel terpilih" title="Tutup panel terpilih (Ctrl+W)"><Icon name="close" /></button>
      </>}
      <button type="button" className="btn btn--sm btn--ghost" data-do="select-all-panels" title="Pilih semua panel (Ctrl+A)">Semua</button>
      {active ? (
        <>
          <button type="button" className="btn btn--sm" data-do="sync-pause"><Icon name={sync.paused ? 'play' : 'pause'} size="sm" />{sync.paused ? 'Lanjutkan' : 'Jeda'}</button>
          <button type="button" className="btn btn--sm btn--danger" data-do="sync-stop">Matikan</button>
        </>
      ) : (
        <button type="button" className="btn btn--sm btn--primary magnetic" data-do="sync-start" disabled={count < 2} title={count < 2 ? 'Pilih minimal 2 panel' : 'Aktifkan kendali bersama'}><Icon name="link" size="sm" />Kendali bersama</button>
      )}
      {count > 0 && <button type="button" className="btn btn--sm btn--ghost" data-do="clear-select" title="Batal pilih (Esc)">Batal</button>}
    </div>
  );
}

function TrayChip({ a, accounts }) {
  const node = usePop();
  return <button ref={node} type="button" className="tray__chip" data-do="show" data-id={a.id} title={`Pulihkan panel ${a.label}${a.asleep ? ' (tidur)' : ''}`} aria-label={`Pulihkan panel ${a.label}`}><Tile account={a} accounts={accounts} /><span>{a.label}</span><Icon name={a.asleep ? 'moon' : 'expand'} size="sm" /></button>;
}

/** Minimized panels: alive but out of the grid. A click brings one back to its old place. */
function Tray({ state }) {
  const hidden = state?.accounts.filter(a => a.live && !state.view.panels.includes(a.id)) ?? [];
  if (!hidden.length) return null;
  return (
    <div id="tray" role="group" aria-label="Panel diminimalkan">
      {hidden.length > 1 && <button type="button" className="tray__chip tray__all" data-do="restore-all" title="Pulihkan semua panel (Ctrl+Shift+M)" aria-label="Pulihkan semua panel"><Icon name="expand" size="sm" /><span>Semua</span></button>}
      {hidden.map(a => <TrayChip a={a} accounts={state.accounts} key={a.id} />)}
    </div>
  );
}

function Grid({ state }) {
  const model = ui.grid;
  const cards = model ? model.ids.map(id => state.accounts.find(a => a.id === id)).filter(Boolean) : [];
  const empty = Boolean(model) && !cards.length;
  useLayoutEffect(() => { if (empty) revealList([...document.querySelectorAll('#grid > .empty')], { y: 12 }); }, [empty]);
  return (
    <div id="grid" aria-label="Grid panel" style={model && { gridTemplateColumns: columnsOf(model.shape.widths), gridTemplateRows: rowsOf(model.shape) }}>
      {cards.map(a => <Card a={a} state={state} key={a.id} />)}
      {model && !cards.length && (state.accounts.length
        ? <p className="empty">Grid kosong. Klik nama akun di kiri, lalu Tampilkan.</p>
        : <div className="empty"><span className="empty__icon"><Icon name="users" /></span><b>Belum ada akun.</b><button type="button" className="btn btn--primary magnetic" data-do="add">Tambah akun</button></div>)}
    </div>
  );
}

/** Messages live below the grid: anything drawn over a native panel would be hidden by it. */
function MessageBar({ state }) {
  const node = useRef(null);
  const toastIn = element => gsap.fromTo(element, { y: 30, opacity: 0, scale: 0.94 }, { y: 0, opacity: 1, scale: 1, duration: motionDur(0.5), ease: 'back.out(1.8)', clearProps: 'transform,opacity', overwrite: true });
  useLayoutEffect(() => { if (ui.status.text) toastIn(node.current); }, [ui.status.seq]);
  const alert = useRef(null);
  const notice = ui.error || state?.notices.at(-1) || '';
  const tools = ui.tab === 'accounts' && (ui.selected.size > 0 || Boolean(state?.sync?.enabled));
  useLayoutEffect(() => { if (notice) shake(alert.current); }, [notice]);
  return (
    <div className={`msgbar${tools ? ' has-tools' : ''}`}>
      {state?.sync?.recording && (
        <span className="rec-chip" role="status">
          <span className="rec-dot" aria-hidden="true" />
          {`Merekam di ${state.accounts.find(a => a.id === state.sync.recording.account)?.label ?? 'panel'} · ${state.sync.recording.steps} langkah`}
          <button type="button" className="btn btn--sm btn--primary" data-do="record-save" disabled={!state.sync.recording.steps}>Selesai</button>
          <button type="button" className="btn btn--sm" data-do="record-cancel">Batal</button>
        </span>
      )}
      {ui.tab === 'accounts' && <Tray state={state} />}
      <span id="status" className="toast" role="status" aria-live="polite" ref={node}>{ui.status.text}</span>
      <span ref={alert} id="notice" role="alert" title={notice}>{notice}</span>
      <button type="button" className="btn btn--sm" data-do="dismiss" id="dismiss" hidden={!notice}>Tutup pesan</button>
      {tools && <SyncBar state={state} />}
    </div>
  );
}

function CookieBox({ name, label }) {
  const [length, setLength] = useState(0);
  return (
    <label className="field">
      <span>{label}</span>
      <textarea className="textarea cookie-box" name={name} rows={6} spellCheck={false} autoComplete="off" autoCapitalize="off" aria-describedby="cookie-hint" placeholder="Tempel cookie di sini (Ctrl+V)" onInput={event => setLength(event.currentTarget.value.length)} />
      <small id="cookie-hint">{length ? `${length.toLocaleString('id-ID')} karakter ditempel. Isinya disamarkan.` : 'JSON array atau header Cookie. Isinya disamarkan.'}</small>
    </label>
  );
}

/* A textarea lays out its whole text again on every key. Longer scripts stay out of it: they are shown one
   read-only page at a time, a paste replaces them, and the form sends them from a hidden field. */
const BIG_SCRIPT = 200000, SCRIPT_PAGE = 20000;
const newlines = text => text.replace(/\r\n?/g, '\n'); // as a textarea keeps them

/** A script the user reads and replaces: plain monospace text, with its length. */
function CodeBox({ name, label, value, placeholder }) {
  const [text, setText] = useState(value); // what the box started with, or the whole big script
  const [length, setLength] = useState(() => charCount(value));
  const [page, setPage] = useState(0);
  const big = text.length > BIG_SCRIPT, pages = Math.ceil(text.length / SCRIPT_PAGE);
  const box = useRef(null), swapped = useRef(false);
  const replace = next => { swapped.current = true; setText(next); setLength(charCount(next)); setPage(0); };
  useLayoutEffect(() => { if (swapped.current) { swapped.current = false; box.current.focus(); } }, [text]);
  useLayoutEffect(() => { if (big) box.current.scrollTop = 0; }, [page, big]);
  const onPaste = event => {
    const clip = newlines(event.clipboardData.getData('text/plain')), el = event.currentTarget;
    if (!clip) return;
    if (big) { event.preventDefault(); replace(clip); return; }
    if (el.value.length - (el.selectionEnd - el.selectionStart) + clip.length <= BIG_SCRIPT) return; // an ordinary paste
    event.preventDefault();
    replace(el.value.slice(0, el.selectionStart) + clip + el.value.slice(el.selectionEnd));
  };
  const onInput = event => { // typing, or text that arrived without a paste (drag and drop)
    const next = event.currentTarget.value;
    if (next.length > BIG_SCRIPT) replace(next); else setLength(charCount(next));
  };
  return (
    <div className="field">
      <span id="code-label">{label}</span>
      {big
        ? <textarea key="page" ref={box} id="code-text" aria-labelledby="code-label" className="textarea code-box" rows={8} readOnly value={text.slice(page * SCRIPT_PAGE, (page + 1) * SCRIPT_PAGE)} spellCheck={false} aria-describedby="code-big code-count" onPaste={onPaste} />
        : <textarea key="edit" ref={box} id="code-text" aria-labelledby="code-label" className="textarea code-box" name={name} rows={8} defaultValue={text} spellCheck={false} autoComplete="off" autoCapitalize="off" aria-describedby="code-count" placeholder={placeholder} onPaste={onPaste} onInput={onInput} />}
      {big && <>
        <input type="hidden" name={name} value={text} />
        <small id="code-big">Skrip besar: ditampilkan per halaman dan tidak bisa diketik. Tempel di kotak ini untuk mengganti seluruh isinya.</small>
        <div className="code-pages">
          <button type="button" className="btn btn--sm" id="code-prev" disabled={page === 0} onClick={() => setPage(page - 1)}>Sebelumnya</button>
          <span id="code-page">{`Halaman ${page + 1} / ${pages}`}</span>
          <button type="button" className="btn btn--sm" id="code-next" disabled={page >= pages - 1} onClick={() => setPage(page + 1)}>Berikutnya</button>
          <button type="button" className="btn btn--sm" id="code-clear" onClick={() => replace('')}>Kosongkan</button>
        </div>
      </>}
      <small id="code-count">{`${length.toLocaleString('id-ID')} karakter`}</small>
    </div>
  );
}

/** A dialog field as segmented buttons; the form reads the choice from the hidden input. */
function SegField({ f }) {
  const [value, setValue] = useState(f.value);
  return <div className="field"><span>{f.label}</span><Segmented items={f.options.map(o => [o.value, o.label])} value={value} onPick={setValue} label={f.label} /><input type="hidden" name={f.name} value={value} /></div>;
}

function DialogFields({ fields, categories }) {
  const [site, setSite] = useState(fields.find(f => f.name === 'site')?.options[0]?.value);
  const chosen = ui.state?.sites.find(s => s.id === site);
  return (
    <>
      {fields.map(f => f.type === 'help'
        ? <HelpView tab={f.tab} section={f.section} key={f.name} />
        : f.type === 'cookies'
        ? <CookieBox name={f.name} label={f.label} key={f.name} />
        : f.type === 'password'
        ? <label className="field" key={f.name}><span>{f.label}</span><input className="input" type="password" name={f.name} maxLength={f.max ?? 256} autoComplete="new-password" placeholder={f.placeholder ?? ''} /></label>
        : f.type === 'check'
        ? <label className="field field--check" key={f.name}><input type="checkbox" name={f.name} /><span>{f.label}</span></label>
        : f.type === 'seg'
        ? <SegField f={f} key={f.name} />
        : f.type === 'code'
        ? <CodeBox name={f.name} label={f.label} value={f.value} placeholder={f.placeholder} key={f.name} />
        : <label className="field" key={f.name}>
            <span>{f.label}</span>
            {f.options
              ? <select className="select" name={f.name} defaultValue={f.value} onChange={f.name === 'site' ? e => setSite(e.target.value) : undefined}>{f.options.map(o => <option value={o.value} key={o.value}>{o.label}</option>)}</select>
              : <input className="input" name={f.name} defaultValue={f.value ?? ''} maxLength={f.max ?? 2000} autoComplete="off" placeholder={f.placeholder ?? ''} />}
          </label>)}
      {chosen && fields.some(f => f.name === 'site') && <p className="muted site-hint">{`Membuka ${chosen.startUrl}. Alamat dan domain diambil dari platform.`}</p>}
      {Boolean(categories?.length) && <>
        <h3 className="section-label">Kategori tersimpan</h3>
        <div className="cat-list">
          {categories.map(c => (
            <div className="cat-row" data-category={c.id} key={c.id}>
              <input className="input" name={`name:${c.id}`} defaultValue={c.name} maxLength={40} autoComplete="off" aria-label={`Nama kategori ${c.name}`} />
              <label className="ibtn ibtn--sm ibtn--ring cat-remove" title="Hapus kategori saat disimpan"><input type="checkbox" name={`remove:${c.id}`} aria-label={`Hapus kategori ${c.name}`} /><Icon name="trash" /></label>
            </div>
          ))}
        </div>
      </>}
    </>
  );
}

/** Bantuan's body: Tentang RJ Tools, or Cara penggunaan with one section per menu (text from help.js). */
function HelpView({ tab: startTab, section: startSection }) {
  const [tab, setTab] = useState(startTab);
  const [section, setSection] = useState(startSection);
  const body = useRef(null), list = useRef(null);
  const s = HELP.find(x => x.id === section);
  useLayoutEffect(() => { revealList([...body.current.children], { y: 10, stagger: 0.04 }); }, [tab, section]);
  useLayoutEffect(() => { if (tab === 'usage') list.current?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' }); }, [tab]);
  return (
    <div className="help">
      <Segmented items={[['about', 'Tentang RJ Tools'], ['usage', 'Cara penggunaan']]} value={tab} onPick={setTab} label="Bagian bantuan" />
      {tab === 'about'
        ? <div className="help__body" ref={body}>
            <h3><Icon name="logo" />{`RJ Tools Agent ${ABOUT.version}`}</h3>
            <p>{ABOUT.intro}</p>
            <ul>{ABOUT.points.map(p => <li key={p}>{p}</li>)}</ul>
            <h4>Pintasan keyboard</h4>
            <dl className="help__keys">{ABOUT.keys.map(([k, v]) => <div key={k}><dt><kbd>{k}</kbd></dt><dd>{v}</dd></div>)}</dl>
          </div>
        : <div className="help__usage">
            <nav className="help__nav" aria-label="Menu" ref={list}>
              {HELP.map(x => <button type="button" className="help__link" aria-current={x.id === section} onClick={() => setSection(x.id)} key={x.id}>{x.title}</button>)}
            </nav>
            <div className="help__body" ref={body} key={section} aria-live="polite">
              <h3>{s.title}</h3>
              <p>{s.intro}</p>
              <ol>{s.steps.map(t => <li key={t}>{t}</li>)}</ol>
              <h4>Tombol dan menu</h4>
              <p className="help__chips">{s.buttons.map(b => <span className="pill" key={b}>{b}</span>)}</p>
            </div>
          </div>}
    </div>
  );
}

/** The demo's modal, on a native <dialog> so focus stays trapped and the page behind stays inert. */
function Dialog() {
  const node = useRef(null), d = ui.dialog;
  useLayoutEffect(() => {
    connectDialog(() => gsap.to(node.current, { scale: 0.94, opacity: 0, duration: motionDur(0.2), ease: 'power2.in' }).then(() => gsap.set(node.current, { clearProps: 'transform,opacity' })));
  }, []);
  useLayoutEffect(() => {
    if (!d || !motionDur(1)) return;
    // showModal() runs right after this render: measure on the next frame, then grow out of the button that opened it.
    const frame = requestAnimationFrame(() => {
      const from = d.opener?.getBoundingClientRect(), box = node.current.getBoundingClientRect();
      const x = from?.width ? from.left + from.width / 2 - box.left : box.width / 2;
      const y = from?.width ? from.top + from.height / 2 - box.top : box.height / 2;
      gsap.fromTo(node.current, { scale: 0.86, opacity: 0, transformOrigin: `${x}px ${y}px` }, { scale: 1, opacity: 1, duration: motionDur(0.5), ease: 'back.out(1.5)', clearProps: 'transform,opacity' });
    });
    return () => cancelAnimationFrame(frame);
  }, [d?.key]);
  return (
    <dialog id="dialog" className={`modal${d?.wide ? ' modal--wide' : ''}`} aria-labelledby="dialog-title" ref={node} onCancel={cancelDialog} onClose={dialogClosed}>
      <form method="dialog" id="dialog-form" onSubmit={submitDialog}>
        <div className="modal__head"><div style={{ flex: 1, minWidth: 0 }}><h2 id="dialog-title">{d?.title}</h2><p id="dialog-text" hidden={!d?.text}>{d?.text}</p></div><button type="button" className="ibtn ibtn--flat ibtn--sm" aria-label="Tutup" disabled={ui.submitting} onClick={closeDialog}><Icon name="close" /></button></div>
        <div className="modal__body">
          <div id="dialog-fields">
            {d && <DialogFields fields={d.fields} categories={d.categories} key={d.key} />}
          </div>
          {d?.target && <p className="cookie-target"><Icon name="cookie" size="sm" /><span>Ke akun <b>{d.target.label}</b><small>{d.target.origin}</small></span></p>}
          <p id="dialog-error" role="alert">{ui.dialogError}</p>
        </div>
        <div className="modal__foot">
          <button type="button" className="btn" id="dialog-cancel" hidden={Boolean(d?.target || d?.info)} disabled={ui.submitting} onClick={closeDialog}>Batal</button>
          <button type="submit" className={`btn magnetic ${d?.danger ? 'btn--primary is-danger' : 'btn--primary'}`} id="dialog-ok" disabled={ui.submitting}>{d?.ok}</button>
        </div>
      </form>
    </dialog>
  );
}

const TOOL_ICON = { accounts: 'users', sites: 'globe', scripts: 'code', tasks: 'clipboard', materials: 'box', data: 'grid', downloads: 'download', agents: 'activity', workflow: 'branch' };

/** The prototype's left dock: the eight tools, a thumb that slides to the open one, then theme and settings. */
function Dock({ state }) {
  const tools = useRef(null), thumb = useRef(null), first = useRef(true);
  const darkNow = ui.theme === 'gelap';
  const counts = { accounts: state?.accounts.length, tasks: state?.tasks?.filter(t => t.status === 'antre' || t.status === 'dikerjakan').length, downloads: state?.downloads.filter(d => d.status === 'running').length };
  const move = animate => {
    const at = tools.current.querySelector('[aria-pressed="true"]');
    if (!at) return;
    const to = { y: at.offsetTop, height: at.offsetHeight, opacity: 1 };
    if (animate) gsap.to(thumb.current, { ...to, duration: motionDur(0.5), ease: 'expo.out', overwrite: true });
    else gsap.set(thumb.current, to);
  };
  useLayoutEffect(() => { move(!first.current); first.current = false; }, [ui.tab]);
  useEffect(() => {
    const observer = new ResizeObserver(() => move(false));
    observer.observe(tools.current);
    return () => observer.disconnect();
  }, []);
  const item = (icon, label, props) => <button type="button" className="tooldock__btn tooldock__btn--small" aria-label={label} title={label} {...props}><Icon name={icon} /></button>;
  return (
    <nav className="tooldock" aria-label="Alat">
      <span className="tooldock__logo" title="RJ Tools"><Icon name="logo" /></span>
      <span className="tooldock__line" aria-hidden="true" />
      <div className="tooldock__tools" ref={tools}>
        <span className="tooldock__thumb" ref={thumb} aria-hidden="true" />
        {TABS.map(([id, text], i) => [
          TOOL_GROUPS.filter(g => g[1] === i).map(([name]) => <span className="tooldock__group" aria-hidden="true" key={name}>{name}</span>),
          <button type="button" className="tooldock__btn" data-tab={id} aria-pressed={ui.tab === id} title={`${text} (Ctrl+${i + 1})`} key={id}>
            <Icon name={TOOL_ICON[id]} />
            <span className="tooldock__label">{text}</span>
            {Boolean(counts[id]) && <span className="tooldock__count" id={id === 'accounts' ? 'account-count' : id === 'downloads' ? 'download-count' : undefined}>{counts[id]}</span>}
          </button>
        ])}
      </div>
      <span className="tooldock__space" />
      {item('panel', ui.mini ? 'Lebarkan sidebar' : 'Lipat sidebar', { id: 'rail', 'data-do': 'rail', 'aria-expanded': !ui.mini, hidden: ui.tab !== 'accounts' })}
      {item(darkNow ? 'sun' : 'moon', darkNow ? 'Mode terang' : 'Mode gelap', { id: 'theme', onClick: e => toggleTheme(e.currentTarget) })}
      {item('help', 'Bantuan', { id: 'help', 'data-do': 'help' })}
      {item('gear', 'Pengaturan', { id: 'settings', 'data-do': 'settings' })}
    </nav>
  );
}

/** On a phone the dock becomes a bottom bar: four tools and "Lain", which opens a sheet with the rest. */
if (PHONE) document.documentElement.dataset.device = 'hp';
const NAV = [['accounts', 'Akun'], ['tasks', 'Tugas'], ['materials', 'Bahan'], ['data', 'Data']];
const MORE = [['sites', 'Platform'], ['scripts', 'Skrip'], ['downloads', 'Unduhan'], ['agents', 'Agent'], ['workflow', 'Workflow']];

function BottomNav({ state, more, setMore }) {
  const bar = useRef(null), thumb = useRef(null), first = useRef(true);
  const inMore = MORE.some(([id]) => id === ui.tab);
  const counts = { accounts: state?.accounts.length, tasks: state?.tasks?.filter(t => t.status === 'antre' || t.status === 'dikerjakan').length };
  const move = animate => {
    const at = bar.current.querySelector('[aria-current="page"]');
    if (!at) return;
    const to = { x: at.offsetLeft, width: at.offsetWidth, opacity: 1 };
    if (animate) gsap.to(thumb.current, { ...to, duration: motionDur(0.5), ease: 'expo.out', overwrite: true });
    else gsap.set(thumb.current, to);
  };
  useLayoutEffect(() => { move(!first.current); first.current = false; }, [ui.tab]);
  useEffect(() => {
    const observer = new ResizeObserver(() => move(false));
    observer.observe(bar.current);
    return () => observer.disconnect();
  }, []);
  return (
    <nav className="botnav" aria-label="Alat" ref={bar}>
      <span className="botnav__thumb" ref={thumb} aria-hidden="true" />
      {NAV.map(([id, text]) => (
        <button type="button" className="botnav__btn" data-tab={id} aria-current={ui.tab === id ? 'page' : undefined} key={id}>
          <Icon name={TOOL_ICON[id]} /><span>{text}</span>
          {Boolean(counts[id]) && <span className="botnav__count">{counts[id]}</span>}
        </button>
      ))}
      <button type="button" className="botnav__btn" aria-current={inMore ? 'page' : undefined} aria-haspopup="dialog" aria-expanded={more} onClick={() => setMore(true)}>
        <Icon name="more" /><span>{inMore ? MORE.find(([id]) => id === ui.tab)[1] : 'Lain'}</span>
      </button>
    </nav>
  );
}

/** "Alat lain": the dim backdrop fades, the sheet rises, its tiles pop in; closing plays it backwards. */
function MoreSheet({ open, setMore }) {
  const [shown, setShown] = useState(open);
  const sheet = useRef(null), dim = useRef(null);
  const darkNow = ui.theme === 'gelap';
  useEffect(() => { if (open) setShown(true); }, [open]);
  useLayoutEffect(() => {
    if (!shown || !sheet.current) return;
    if (open) {
      gsap.fromTo(dim.current, { opacity: 0 }, { opacity: 1, duration: motionDur(0.25) });
      gsap.fromTo(sheet.current, { yPercent: 100 }, { yPercent: 0, duration: motionDur(0.5), ease: 'expo.out' });
      revealList([...sheet.current.querySelectorAll('.moresheet__tile')], { y: 12, stagger: 0.03 });
      sheet.current.querySelector('.moresheet__tile')?.focus();
    } else {
      gsap.to(dim.current, { opacity: 0, duration: motionDur(0.2) });
      gsap.to(sheet.current, { yPercent: 100, duration: motionDur(0.3), ease: 'power2.in', onComplete: () => setShown(false) });
    }
  }, [open, shown]);
  useEffect(() => {
    if (!open) return;
    const key = e => e.key === 'Escape' && setMore(false);
    document.addEventListener('keydown', key);
    return () => document.removeEventListener('keydown', key);
  }, [open]);
  if (!shown) return null;
  const close = () => setMore(false);
  const tile = (icon, label, props) => <button type="button" className="moresheet__tile" onClick={close} {...props}><Icon name={icon} /><span>{label}</span></button>;
  return (
    <div className="moresheet" role="dialog" aria-modal="true" aria-label="Alat lain">
      <div className="moresheet__dim" ref={dim} onClick={close} />
      <div className="moresheet__sheet" ref={sheet}>
        <span className="moresheet__grip" aria-hidden="true" />
        <h2>Alat lain</h2>
        <div className="moresheet__grid">
          {MORE.map(([id, text]) => <span key={id}>{tile(TOOL_ICON[id], text, { 'data-tab': id, 'aria-current': ui.tab === id ? 'page' : undefined })}</span>)}
          {tile(darkNow ? 'sun' : 'moon', darkNow ? 'Mode terang' : 'Mode gelap', { onClick: e => { toggleTheme(e.currentTarget); close(); } })}
          {tile('help', 'Bantuan', { 'data-do': 'help' })}
          {tile('gear', 'Pengaturan', { 'data-do': 'settings' })}
        </div>
      </div>
    </div>
  );
}

const HEADS = {
  accounts: 'Panel akun di grid. Klik nama akun untuk tindakan, seret kepala panel untuk mengurutkan.',
  sites: 'Alamat awal dan domain tiap platform. Akun baru tinggal memilih platformnya.',
  scripts: 'Rekaman langkah dan skrip tempel, dijalankan di panel yang Anda pilih.',
  tasks: 'Antrean untuk agent, skrip rekaman, dan tabel Data. Jadwal mengikuti jam PC ini.',
  materials: 'Teks, file, dan kumpulan baris yang siap dipakai skrip rekaman dan agent.',
  data: 'Tabel dari halaman panel, disimpan dengan nama, bisa diambil ulang dan diekspor ke CSV.',
  downloads: 'File yang diunduh panel akun. Tidak pernah dibuka otomatis.',
  agents: 'Log perintah agent AI lewat MCP.',
  workflow: 'Rangkaian node yang menjalankan aksi di panel akun, dari bahan sampai unduhan.',
};

/** The head's count beside the tool name, as in the prototype ("4 panel · 6 akun"). */
const n = list => list?.length ?? 0;
const COUNTS = {
  accounts: s => `${n(s?.accounts.filter(a => a.live))} panel · ${n(s?.accounts)} akun`,
  sites: s => `${n(s?.sites)} platform`,
  scripts: s => `${n(s?.recordings) + n(s?.scripts)} skrip`,
  tasks: s => ui.taskView === 'jadwal' ? `${n(s?.schedules?.filter(j => !j.paused))} jadwal aktif` : `${n(s?.tasks?.filter(t => t.status !== 'selesai'))} tugas`,
  materials: s => `${n(s?.materials)} bahan`,
  data: s => `${n(s?.tables)} tabel`,
  downloads: s => `${n(s?.downloads)} unduhan`,
  agents: () => 'Akses agent AI',
  workflow: s => `${n(s?.workflows)} workflow`,
};

/** A head button: on a narrow window only its icon stays, so it always carries its name for screen readers. */
const HeadButton = ({ icon, text, primary, ...props }) => <button type="button" className={`btn btn--sm${primary ? ' btn--primary' : ''}`} aria-label={text} title={text} {...props}><Icon name={icon} size="sm" /><span className="head__word">{text}</span></button>;

function HeadTools({ state }) {
  switch (ui.tab) {
    case 'accounts': return (
      <>
        <Seg view={state?.view} />
        <button type="button" id="layouts" className="btn btn--sm picker" data-do="layouts" aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'layouts'} aria-label="Tata letak"><Icon name="layers" size="sm" /><span className="head__word">Tata letak</span><Icon name="chevD" size="sm" /></button>
        <HeadButton id="manager-btn" icon="users" text="Kelola akun" data-do="mgr-open" aria-haspopup="dialog" />
        {Boolean(state?.scripts?.length) && (
          <div id="scriptbar" className="scriptbar" role="group" aria-label="Skrip: jalankan di panel yang dipilih">
            {state.scripts.map(x => <button type="button" className="btn btn--sm" data-do="script-run" data-id={x.id} title={`Jalankan di panel terpilih: ${x.name}`} key={x.id}><Icon name="code" size="sm" /><span>{x.name}</span></button>)}
          </div>
        )}
      </>
    );
    case 'sites': return <HeadButton icon="plus" text="Tambah platform" primary data-do="site-add" />;
    case 'scripts': return <><HeadButton icon="record" text="Rekam aksi" data-do="record-start" disabled={Boolean(state?.sync?.recording)} /><HeadButton icon="plus" text="Tambah skrip" primary data-do="script-add" /></>;
    case 'tasks': return ui.taskView === 'jadwal'
      ? <HeadButton id="schedule-add" icon="plus" text="Tambah jadwal" primary data-do="schedule-menu" aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'add-schedule'} />
      : <HeadButton id="task-add" icon="plus" text="Tambah tugas" primary data-do="task-menu" aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'add-task'} />;
    case 'materials': return <><HeadButton icon="upload" text="Impor" data-do="material-import" /><HeadButton icon="plus" text="Tambah bahan" primary data-do="material-add" /></>;
    case 'data': return <><HeadButton icon="download" text="Ekspor" data-do="table-export" disabled={!state?.tables?.length} /><HeadButton icon="plus" text="Tambah tabel" primary data-do="table-add" /></>;
    case 'agents': return <><HeadButton icon="play" text="Lanjutkan semua" data-do="resume-all" /><HeadButton icon="refresh" text="Muat ulang log" data-do="load-log" /></>;
    case 'workflow': return <><HeadButton icon="layers" text="Dari templat" data-do="wf-template" /><HeadButton icon="plus" text="Workflow baru" primary data-do="wf-new" /></>;
    default: return null;
  }
}

/** The page head: the open tool's name (as on the dock), a line on what it holds, and its own buttons. */
function Head({ state }) {
  const node = useRef(null);
  useLayoutEffect(() => { revealList([...node.current.querySelectorAll('h1, p, .head__tools > *')], { y: 8, stagger: 0.03 }); }, [ui.tab]);
  return (
    <header className="pagehead" ref={node}>
      <div className="pagehead__text" title={HEADS[ui.tab]}><h1>{TABS.find(([id]) => id === ui.tab)[1]}</h1><p>{COUNTS[ui.tab](state)}</p></div>
      <div className="head__tools" role="toolbar" aria-label={`Tindakan ${TABS.find(([id]) => id === ui.tab)[1]}`}>
        <HeadTools state={state} />
        <span className="head__sep" aria-hidden="true" />
        <HeadButton icon="chat" text="Obrolan agent" primary={ui.chat} data-do="chat" aria-expanded={ui.chat} aria-controls="chat" />
        <button type="button" className="ibtn ibtn--sm" data-do="help" data-id={ui.tab} aria-label={`Cara penggunaan ${TABS.find(([id]) => id === ui.tab)[1]}`} title="Cara penggunaan"><Icon name="help" /></button>
      </div>
    </header>
  );
}

/** The prototype's bottom bar: agent state, what runs, what waits on the user, the palette and Stop. */
function StatusBar({ state }) {
  const used = state?.accounts.filter(a => a.agent.busy) ?? [];
  const busy = used[0];
  const stopped = state?.accounts.filter(a => a.agent.stopped).length;
  const own = chatStatusText(state?.builtin);
  const agent = own && !state.agentsStopped ? own : !state?.agentAccess ? '' : state.agentsStopped ? 'Semua agent dihentikan' : busy ? `Agent ${busy.agent.busy} memakai ${used.length > 1 ? `${used.length} akun` : busy.label}` : `Agent: akses penuh${stopped ? `, ${stopped} akun dihentikan` : ''}`;
  const live = state?.accounts.filter(a => a.live).length ?? 0;
  const running = state?.tasks?.filter(t => t.status === 'dikerjakan').length ?? 0;
  const waiting = (state?.accounts.filter(a => a.agent.needsUser).length ?? 0) + (state?.downloads.filter(d => d.status === 'failed').length ?? 0) + (state?.tasks?.filter(t => t.status === 'gagal').length ?? 0);
  const agentNode = useFlash(agent), waitingNode = useFlash(waiting), runningNode = useFlash(running);
  const tone = own && !state.agentsStopped ? 'busy' : !state?.agentAccess ? 'off' : state.agentsStopped ? 'warn' : busy ? 'busy' : 'on';
  return (
    <footer className="status" aria-label="Status">
      <span className={`status__dot status__dot--${tone}`} aria-hidden="true" />
      <span ref={agentNode} id="agent-state" role="status">{agent || 'Agent: akses mati'}</span>
      <span className="status__where">{state && `${live} panel hidup dari ${state.accounts.length} akun`}</span>
      {running > 0 && <><span className="status__sep" aria-hidden="true" /><button type="button" ref={runningNode} className="status__link" data-tab="tasks">{`${running} tugas berjalan`}</button></>}
      <span className="status__space" />
      <button type="button" ref={waitingNode} id="needs-btn" className={`status__chip status__needs${waiting ? ' is-on' : ''}`} data-do="needs" aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'needs'} title="Yang menunggu Anda"><Icon name="bell" size="sm" />Perlu Anda<b>{waiting}</b></button>
      <button type="button" className="status__chip status__find" data-do="palette" title="Palet perintah"><Icon name="search" size="sm" /><span className="head__word">Cari akun, skrip, perintah</span><kbd>Ctrl K</kbd></button>
      {state?.agentAccess && state.agentsStopped && <button type="button" className="btn btn--sm" data-do="resume-all">Lanjutkan semua</button>}
      <button type="button" className="btn btn--sm btn--danger" data-do="stop-all" id="stop-all" hidden={!state?.agentAccess || state.agentsStopped}><Icon name="pause" size="sm" />Stop semua agent</button>
    </footer>
  );
}

/** Terang/Gelap 01: the Obrolan agent beside the tool; on a phone (HP 05) a sheet from the bottom. */
function ChatPanel({ state }) {
  const node = useRef(null), list = useRef(null), seen = useRef(0);
  const open = ui.chat, built = state?.builtin, settings = state?.agentSettings;
  const lines = built?.chat ?? [], ready = Boolean(settings?.keySet), running = Boolean(built?.running);
  useLayoutEffect(() => {
    if (!open || !node.current) return;
    seen.current = lines.length; // what is there on opening comes in with the panel
    const tween = PHONE ? revealCards([node.current], { y: 40 }) : growIn([node.current], { axis: 'x', duration: 0.6 });
    return () => tween.kill();
  }, [open]);
  useLayoutEffect(() => {
    if (!open || !list.current) return;
    const items = [...list.current.children];
    if (items.length < seen.current) seen.current = 0; // cleared
    const fresh = items.slice(seen.current);
    seen.current = items.length;
    if (fresh.length) revealList(fresh, { y: 8 });
    list.current.scrollTop = list.current.scrollHeight;
  });
  if (!open) return null;
  const grow = e => { e.target.style.height = ''; e.target.style.height = `${Math.min(e.target.scrollHeight, 160)}px`; };
  const key = e => {
    if (chatKeyAction(e) !== 'send') return;
    e.preventDefault();
    if (!running) document.getElementById('chat-send')?.click();
  };
  return (
    <aside id="chat" className="chat" ref={node} aria-label="Obrolan agent">
      {PHONE && <span className="chat__grip" aria-hidden="true" />}
      <header className="chat__head">
        <h2>Obrolan agent</h2>
        {ready && <small>{settings.model}</small>}
        <span className="chat__space" />
        <button type="button" id="chat-more" className="ibtn" data-do="chat-menu" aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'chat-menu'} aria-label="Menu obrolan"><Icon name="more" size="sm" /></button>
        <button type="button" className="ibtn" data-do="chat" aria-label="Tutup obrolan"><Icon name="close" size="sm" /></button>
      </header>
      {ready
        ? <ol className="chat__list" ref={list} aria-live="polite">
            {lines.map((l, i) => <li className={`chat__msg chat__msg--${l.kind}`} key={i}>{l.kind === 'end' ? <Pill tone="warn">{l.text}</Pill> : l.text}</li>)}
          </ol>
        : <div className="chat__setup tcard">
            <b>Agent bawaan belum diatur.</b>
            <p className="muted">Pilih penyedia model dan isi API key. Setiap perintah memakai kuota API berbayar dari akun penyedia Anda.</p>
            <button type="button" className="btn btn--sm btn--primary" data-do="agent-settings"><Icon name="gear" size="sm" />Pengaturan agent</button>
          </div>}
      <div className="chat__foot">
        <textarea id="chat-input" className="textarea chat__input" rows={1} maxLength={8000} placeholder="Tulis perintah untuk agent" aria-label="Tulis perintah untuk agent" disabled={!ready} onInput={grow} onKeyDown={key} />
        {running
          ? <button type="button" id="chat-send" className="btn btn--danger chat__send" data-do="chat-stop"><Icon name="pause" size="sm" />Stop</button>
          : <button type="button" id="chat-send" className="btn btn--primary chat__send chat__send--icon" data-do="chat-send" aria-label="Kirim" disabled={!ready}><Icon name="send" size="sm" /></button>}
      </div>
    </aside>
  );
}

/** The demo's entrance: the dock slides in, its tools pop, then the head and the status bar. */
function useEntrance(root) {
  useLayoutEffect(() => {
    if (motionMode !== 'penuh') return;
    const q = selector => root.current.querySelectorAll(selector);
    const timeline = gsap.timeline();
    timeline.fromTo(q('.tooldock'), { x: -90 }, { x: 0, duration: motionDur(0.8), ease: 'expo.out', clearProps: 'transform' });
    timeline.fromTo(q('.tooldock__btn, .tooldock__logo'), { opacity: 0, scale: 0.6 }, { opacity: 1, scale: 1, duration: motionDur(0.45), ease: 'back.out(2.4)', stagger: motionDur(0.03), clearProps: 'transform,opacity' }, motionDur(0.15));
    timeline.fromTo(q('.pagehead'), { y: -14, opacity: 0 }, { y: 0, opacity: 1, duration: motionDur(0.6), ease: 'expo.out', clearProps: 'transform,opacity' }, motionDur(0.1));
    if (PHONE) timeline.fromTo(q('.botnav'), { y: 90 }, { y: 0, duration: motionDur(0.8), ease: 'expo.out', clearProps: 'transform' }, 0);
    timeline.fromTo(q('.status'), { y: 24, opacity: 0 }, { y: 0, opacity: 1, duration: motionDur(0.6), ease: 'expo.out', clearProps: 'transform,opacity' }, motionDur(0.25));
  }, []);
}

/** Phone (HP 02): one account's panel over the screen. The native panel sits in `.body`; the head and the dots swipe. */
function PanelScreen({ state }) {
  const node = useRef(null), start = useRef(null);
  const a = state?.accounts.find(x => x.id === ui.hpPanel);
  const list = hpList(), at = list.indexOf(ui.hpPanel), open = Boolean(a);
  useLayoutEffect(() => {
    if (!open) return;
    // The native panel waits for the end: it cannot move with the HTML.
    const timeline = gsap.timeline({ onComplete: () => requestAnimationFrame(() => releasePanel()) });
    timeline.fromTo(node.current, { y: 24, opacity: 0 }, { y: 0, opacity: 1, duration: fullDur(0.45), ease: 'expo.out', clearProps: 'transform,opacity' });
    timeline.add(revealList([...node.current.querySelectorAll('.hp__head > *')], { y: 8, stagger: 0.04 }), motionDur(0.08));
    return () => timeline.kill();
  }, [open]);
  if (!a) return null;
  // Not on the panel itself: a native view gets those touches, not the page.
  const swipe = {
    onPointerDown: e => { start.current = e.clientX; },
    onPointerUp: e => { const dx = e.clientX - (start.current ?? e.clientX); start.current = null; if (Math.abs(dx) >= 60) stepPanel(dx < 0 ? 1 : -1); },
    onPointerCancel: () => { start.current = null; },
  };
  const [text, tone] = pill(a);
  return (
    <section id="hp-panel" className="hp" ref={node} aria-label={`Panel ${a.label}`}>
      <header className="hp__head" {...swipe}>
        <button type="button" className="ibtn" data-do="hp-back" aria-label="Kembali ke Akun"><Icon name="chevL" /></button>
        <span className="hp__title hp__swap"><b>{a.label}</b><small><bdi dir="ltr">{a.origin}</bdi></small></span>
        <span className={`pill pill--${tone} hp__swap`}>{text}</span>
        <button type="button" className="ibtn" data-do="hp-more" aria-haspopup="dialog" aria-expanded={ui.hpSheet} aria-label={`Tindakan panel ${a.label}`}><Icon name="more" /></button>
      </header>
      <div className="body hp__swap">
        {a.asleep
          ? <div className="hp__note"><p>Panel ini sedang tidur.</p><button type="button" className="btn btn--sm" data-do="wake" data-id={a.id}><Icon name="sun" size="sm" />Bangunkan</button></div>
          : !a.live && <p className="hp__note muted">Memuat panel…</p>}
      </div>
      <div className="hp__dots" {...swipe} role="status">
        {list.map((id, i) => <span className={i === at ? 'is-on' : ''} key={id} aria-hidden="true" />)}
        <small>{`${at + 1} dari ${list.length} panel`}</small>
      </div>
    </section>
  );
}

/** The panel screen's ⋯ sheet. The native panel stays hidden until the sheet has gone. */
function PanelSheet({ state }) {
  const [shown, setShown] = useState(false);
  const sheet = useRef(null), dim = useRef(null);
  const a = state?.accounts.find(x => x.id === ui.hpPanel), open = ui.hpSheet && Boolean(a);
  useEffect(() => { if (open) setShown(true); }, [open]);
  useLayoutEffect(() => {
    if (!shown || !sheet.current) return;
    if (open) {
      gsap.fromTo(dim.current, { opacity: 0 }, { opacity: 1, duration: motionDur(0.25) });
      gsap.fromTo(sheet.current, { yPercent: 100 }, { yPercent: 0, duration: motionDur(0.5), ease: 'expo.out' });
      revealList([...sheet.current.querySelectorAll('.hpsheet__item')], { y: 10, stagger: 0.03 });
      sheet.current.querySelector('.hpsheet__item')?.focus();
    } else {
      gsap.to(dim.current, { opacity: 0, duration: motionDur(0.2) });
      gsap.to(sheet.current, { yPercent: 100, duration: fullDur(0.3), ease: 'power2.in', onComplete: () => { setShown(false); releasePanel(); } });
    }
  }, [open, shown]);
  useEffect(() => {
    if (!open) return;
    const key = e => e.key === 'Escape' && update({ hpSheet: false });
    document.addEventListener('keydown', key);
    return () => document.removeEventListener('keydown', key);
  }, [open]);
  if (!shown || !a) return null;
  // The click also reaches the app's own handler, which runs the item's action.
  const close = () => update({ hpSheet: false, hpHold: true });
  const item = (act, icon, label, danger) => (
    <button type="button" className={`hpsheet__item${danger ? ' hpsheet__item--danger' : ''}`} data-do={act} data-id={a.id} onClick={close}><Icon name={icon} /><span>{label}</span></button>
  );
  return (
    <div className="moresheet" role="dialog" aria-modal="true" aria-label={`Tindakan panel ${a.label}`}>
      <div className="moresheet__dim" ref={dim} onClick={() => update({ hpSheet: false, hpHold: true })} />
      <div className="moresheet__sheet" ref={sheet}>
        <span className="moresheet__grip" aria-hidden="true" />
        <h2>{a.label}</h2>
        <div className="hpsheet__list">
          {item('reload', 'refresh', 'Muat ulang')}
          {item('home', 'home', 'Beranda')}
          {a.popup && item('popup', 'external', `Popup (${a.popup})`)}
          {a.live && item(a.asleep ? 'wake' : 'sleep', a.asleep ? 'sun' : 'moon', a.asleep ? 'Bangunkan' : 'Tidurkan')}
          {item('close', 'close', 'Tutup')}
          {item('logout', 'logout', 'Keluar akun', true)}
        </div>
      </div>
    </div>
  );
}

export function App() {
  const [, setVersion] = useState(0);
  const [more, setMore] = useState(false);
  const root = useRef(null);
  useLayoutEffect(() => { connect(() => flushSync(() => setVersion(v => v + 1))); }, []);
  useEffect(() => init(), []);
  useEffect(() => {
    // The demo's press pop, for every button. A keyboard press only sends "click" (detail 0).
    const press = event => {
      if (event.type === 'click' && event.detail !== 0) return;
      const b = event.target.closest?.('button, .cat-remove');
      if (b && !b.disabled) pressPop(b);
    };
    document.addEventListener('pointerdown', press);
    document.addEventListener('click', press, true);
    return () => { document.removeEventListener('pointerdown', press); document.removeEventListener('click', press, true); };
  }, []);
  useLayoutEffect(() => { initMagnetic(root.current); });
  useEntrance(root);
  const state = ui.state;
  return (
    <div className={`shell${ui.hpPanel ? ' is-hp-panel' : ''}`} ref={root}>
      <Dock state={state} />
      <Head state={state} />
      <aside className="side" aria-label={TABS.find(([id]) => id === ui.tab)[1]}>
        <Accounts state={state} />
        <Sites state={state} />
        <Scripts state={state} />
        <Tasks state={state} />
        <Materials state={state} />
        <Data state={state} />
        <Downloads state={state} />
        <Agents state={state} />
        <Workflow state={state} />
      </aside>
      <main>
        {Boolean(state?.pendingDeletion) && <p id="pending" role="alert">{`Data sesi lama (${state.pendingDeletion} profil) belum terhapus seluruhnya dari PC ini. Dicoba lagi saat RJ Tools dibuka. Tutup program lain yang mungkin memakai filenya.`}</p>}
        {!state?.pendingDeletion && <p id="pending" role="alert" hidden />}
        <Grid state={state} />
        <MessageBar state={state} />
      </main>
      <ChatPanel state={state} />
      <StatusBar state={state} />
      {PHONE && <BottomNav state={state} more={more} setMore={setMore} />}
      {PHONE && <MoreSheet open={more} setMore={setMore} />}
      {PHONE && <PanelScreen state={state} />}
      {PHONE && <PanelSheet state={state} />}
      <Menus state={state} />
      <div id="marquee" className="marquee-box" hidden />
      <Dialog />
      <Manager />
    </div>
  );
}
