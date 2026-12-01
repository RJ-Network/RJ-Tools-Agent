// Components taken from the rj-tools-ui demo (PageHead, TabStrip, Seg, dock, CountUp, dialog motion), applied to
// the RJ Tools screens. Account names, file names and origins are untrusted text: React only renders them as text.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { gsap } from 'gsap';
import { Icon } from './demo/Icons';
import { clipIndicator, countTo, initMagnetic, motionDur, pressPop, revealHeading, revealList } from './demo/motion';
import { G, cancelDialog, closeDialog, closeMenu, columnsOf, connect, connectDialog, connectMenu, dialogClosed, init, invalidateCookiePreview, schedulePlace, status, submitDialog, toggleTheme, ui, update } from './controller';

/** What full access means. The user chose it; the app must not make it sound smaller. */
const WARNING = 'Peringatan, akses penuh tanpa izin per akun: program apa pun di akun Windows Anda bisa tersambung tanpa didaftarkan, lalu membaca dan mengendalikan semua akun di semua situs. Termasuk mengirim, memposting, membayar, dan menghapus; mengisi password, kode, dan kartu; menambah, logout, dan menghapus akun; mengunggah file apa pun yang bisa Anda baca di PC ini, termasuk kunci dan data sesi; dan menyimpan unduhan, termasuk file program, ke folder mana pun kecuali folder Startup Windows. File program di tempat lain masih bisa dijalankan oleh Anda, Windows, atau aplikasi lain (misalnya lewat profil PowerShell atau folder XLSTART), jadi agent yang tertipu masih bisa mengambil alih PC ini. Halaman penipu bisa memancing agent melakukan semua itu, dan situs bisa membatasi akun Anda. Isi panel (teks dan gambar) dikirim ke aplikasi agent dan bisa diteruskan ke penyedia model AI-nya. Yang masih ada: tombol Stop, log, dan CAPTCHA tetap harus Anda selesaikan. RJ Tools tidak pernah membuka atau menjalankan file unduhan.';

const TABS = [['accounts', 'Akun'], ['downloads', 'Unduhan'], ['agents', 'Agent']];
const PRESETS = [['1', '1 kolom'], ['2', '2 kolom'], ['2x2', '2×2'], ['3', '3 kolom']];
const DOWNLOAD_STATUS = { running: ['berjalan', 'info'], done: ['selesai', 'good'], failed: ['gagal', 'bad'] };
const STATUS_KEY = { terlihat: 'terlihat', 'hidup, tersembunyi': 'hidup', tidur: 'tidur', tersimpan: 'tersimpan' };
const PILL = { aktif: ['Aktif', 'good'], tidur: ['Ditidurkan', 'plain'], memuat: ['Memuat', 'warn'], agent: ['Dipakai agent', 'info'], perlu: ['Perlu Anda', 'warn'], dihentikan: ['Dihentikan', 'bad'] };

const time = seconds => new Date(seconds * 1000).toLocaleString('id-ID');

function TopTabs({ tab, counts }) {
  const track = useRef(null), pill = useRef(null), selector = `[data-tab="${tab}"]`;
  const first = useRef(true);
  useLayoutEffect(() => {
    // Only when the tab or a count changes: calling it on every render would restart the slide.
    clipIndicator(pill.current, track.current.querySelector(selector), { animate: !first.current, radius: 999 });
    first.current = false;
  }, [tab, counts.accounts, counts.downloads]);
  useEffect(() => {
    const redraw = () => clipIndicator(pill.current, track.current.querySelector(`[aria-pressed="true"]`), { animate: false, radius: 999 });
    const observer = new ResizeObserver(redraw);
    observer.observe(track.current);
    document.fonts?.ready.then(redraw);
    return () => observer.disconnect();
  }, []);
  const label = (id, text, original) => <>{text}{counts[id] !== undefined && <span className="tab__count" id={original ? `${id === 'accounts' ? 'account' : 'download'}-count` : undefined}>{counts[id]}</span>}</>;
  return (
    <nav className="tabs nav" aria-label="Isi sidebar">
      <div className="tabs__track" ref={track}>
        {TABS.map(([id, text]) => <button type="button" className="tab" data-tab={id} aria-pressed={tab === id} key={id}>{label(id, text, true)}</button>)}
        <span className="tabs__pill thumb" ref={pill} aria-hidden="true">
          {TABS.map(([id, text]) => <span className="tab" key={id}>{label(id, text, false)}</span>)}
        </span>
      </div>
    </nav>
  );
}

function Seg({ view }) {
  const root = useRef(null), thumb = useRef(null), preset = view?.preset;
  const first = useRef(true);
  useLayoutEffect(() => {
    if (!preset) return;
    clipIndicator(thumb.current, root.current.querySelector(`[data-preset="${preset}"]`), { animate: !first.current, radius: 99 });
    first.current = false;
  }, [preset]);
  useEffect(() => {
    const redraw = () => clipIndicator(thumb.current, root.current.querySelector('[aria-pressed="true"]'), { animate: false, radius: 99 });
    const observer = new ResizeObserver(redraw);
    observer.observe(root.current);
    document.fonts?.ready.then(redraw);
    return () => observer.disconnect();
  }, []);
  return (
    <div className="seg seg--accent" ref={root} role="group" aria-label="Preset grid">
      <span className="seg__thumb" ref={thumb} />
      {PRESETS.map(([id, text]) => <button type="button" data-preset={id} aria-pressed={id === preset} title={`${text}, maks. ${id === '2x2' ? 4 : G.PRESETS[id] * G.MAX_ROWS} panel`} key={id}>{text}</button>)}
    </div>
  );
}

function CountUp({ value }) {
  const node = useRef(null);
  useLayoutEffect(() => { countTo(node.current, value, v => String(Math.round(v)), { duration: 1.2 }); }, [value]);
  return <span ref={node}>0</span>;
}

function Head({ state }) {
  const root = useRef(null), title = useRef(null);
  useLayoutEffect(() => {
    revealHeading(title.current);
    gsap.fromTo(root.current.querySelectorAll('.stat'), { opacity: 0, x: -14 }, { opacity: 1, x: 0, duration: motionDur(0.6), ease: 'expo.out', stagger: motionDur(0.07), delay: motionDur(0.15), clearProps: 'transform,opacity' });
    initMagnetic(root.current);
  }, []);
  const shown = new Set(state ? G.shownIds(state.view) : []);
  const accounts = state?.accounts ?? [];
  const asleep = accounts.filter(a => a.asleep).length;
  const stats = [['users', accounts.length, 'akun tersimpan', false], ['monitor', shown.size, 'panel di layar', true], ['moon', asleep, 'panel tidur', false]];
  const undrawn = state && !state.view.maximized ? state.view.panels.length - shown.size : 0;
  return (
    <header className="head" ref={root}>
      <h1 className="head__title" ref={title} data-text="Sesi" tabIndex={-1}>Sesi</h1>
      <div className="head__stats">
        {stats.map(([icon, value, label, accent]) => (
          <div className="stat" key={label}>
            <span className={`stat__ico${accent ? ' stat__ico--accent' : ''}`}><Icon name={icon} /></span>
            <span><span className="stat__value"><CountUp value={value} /></span><span className="stat__label">{label}</span></span>
          </div>
        ))}
      </div>
      <div className="head__actions" role="toolbar" aria-label="Tata letak">
        <Seg view={state?.view} />
        <select id="slot" className="select select--sm" aria-label="Slot tata letak">
          {(state?.slots ?? []).map((used, i) => <option value={i} key={i}>{`Tata letak ${i + 1}${used ? '' : ' (kosong)'}`}</option>)}
        </select>
        <button type="button" className="btn" data-do="save-slot">Simpan</button>
        <button type="button" className="btn btn--primary magnetic" data-do="load-slot">Muat</button>
      </div>
      <p id="overflow" className="muted">{undrawn > 0 ? `${shown.size} dari ${state.view.panels.length} panel tampil. Pilih 3 kolom untuk melihat semua.` : ''}</p>
    </header>
  );
}

function Tile({ account: a, accounts }) {
  const index = accounts.findIndex(x => x.id === a.id);
  return <span className="av av--staff tile" style={{ '--h': `var(--h${(index % 5) + 1})` }}>{[...a.label.trim()][0]?.toUpperCase() ?? '?'}</span>;
}

const RowButton = ({ a, act, icon, children, tone = '' }) => <button type="button" className={`btn btn--sm${tone}`} data-do={act} data-id={a.id} aria-label={`${children}: ${a.label}`}>{icon && <Icon name={icon} />}{children}</button>;
const QuickButton = ({ a, act, icon, children, tone = '' }) => <button type="button" className={`allpages__btn${tone}`} data-do={act} data-id={a.id} title={children} aria-label={`${children}: ${a.label}`}><Icon name={icon} /><span>{children}</span></button>;

const MenuItem = ({ a, act, icon, label, danger, ...props }) => (
  <button type="button" className={`menu__item${danger ? ' menu__item--danger' : ''}`} data-do={act} data-id={a.id} aria-label={`${label}: ${a.label}`} {...props}><Icon name={icon} />{label}</button>
);

/** What can be done to an account besides showing it; the sidebar row and the card menu list the same. */
const accountItems = (a, props) => (
  <>
    <MenuItem a={a} act="move" icon="tag" label="Pindah kategori" {...props} />
    <MenuItem a={a} act="rename" icon="edit" label="Ganti nama" {...props} />
    <div className="menu__sep" role="separator" />
    <MenuItem a={a} act="logout" icon="logout" label="Logout" {...props} />
    <MenuItem a={a} act="delete" icon="trash" label="Hapus" danger {...props} />
  </>
);

function syncInfo(state, id) {
  const sync = state?.sync;
  if (!sync?.enabled) return null;
  const list = Array.isArray(sync.accounts) ? sync.accounts : [];
  if (!list.includes(id)) return null;
  if (sync.leader === id) return { kind: 'leader', label: 'Pemimpin', tone: 'accent' };
  const raw = sync.statuses?.[id];
  const val = typeof raw === 'string' ? raw.toLowerCase() : typeof raw?.status === 'string' ? raw.status.toLowerCase() : '';
  if (val === 'lagging' || val === 'behind' || val === 'tertinggal' || val === 'desynced' || val === 'out_of_sync' || val === 'stale') {
    return { kind: 'lagging', label: 'Tertinggal', tone: 'warn' };
  }
  return { kind: 'synced', label: 'Sinkron', tone: 'good' };
}

function CategoryBar({ categories, accounts, selected }) {
  const countOf = id => accounts.filter(a => (a.category ?? null) === id).length;
  const uncategorized = countOf(null);
  return (
    <div className="catbar">
      <select id="category-filter" className="select select--sm" aria-label="Filter kategori" value={selected} onChange={e => update({ category: e.target.value })}>
        <option value="all">{`Semua (${accounts.length})`}</option>
        {categories.map(c => <option value={c.id} key={c.id}>{`${c.name} (${countOf(c.id)})`}</option>)}
        <option value="uncategorized">{`Tanpa kategori (${uncategorized})`}</option>
      </select>
      <button type="button" className="ibtn ibtn--sm ibtn--ring" data-do="categories" aria-label="Kelola kategori" title="Buat atau kelola kategori"><Icon name="plus" /></button>
    </div>
  );
}

function Accounts({ state }) {
  const list = useRef(null);
  const loaded = Boolean(state);
  useLayoutEffect(() => { if (loaded && ui.tab === 'accounts') revealList([...list.current.children].slice(0, 14), { x: -10, y: 0, stagger: 0.03 }); }, [loaded, ui.tab]);
  const accounts = state?.accounts ?? [];
  const categories = state?.categories ?? [];
  // A deleted category cannot stay selected. The narrow sidebar has no filter, so it shows everyone.
  const selected = ui.category === 'uncategorized' || categories.some(c => c.id === ui.category) ? ui.category : 'all';
  const filter = ui.mini ? 'all' : selected;
  const shown = new Set(state ? G.shownIds(state.view) : []);
  const query = ui.search.trim().toLowerCase();
  const count = test => accounts.filter(test).length;
  const found = accounts.filter(a => !query || `${a.label} ${a.origin} ${a.siteName}`.toLowerCase().includes(query));
  const groups = categories.length
    ? [...categories, { id: null, name: 'Tanpa kategori' }]
        .filter(c => filter === 'all' || (filter === 'uncategorized' ? c.id === null : c.id === filter))
        .map(c => ({ ...c, items: found.filter(a => (a.category ?? null) === c.id) }))
        .filter(g => g.items.length)
    : [{ id: null, name: '', items: found.filter(a => filter !== 'uncategorized' || (a.category ?? null) === null) }].filter(g => g.items.length);
  const row = a => {
    const now = status(a, shown), open = ui.openRow === a.id, picked = ui.selected.has(a.id), sync = syncInfo(state, a.id);
    return (
      <li className={`${open ? 'open' : ''}${picked ? ' is-selected' : ''}`.trim()} data-account={a.id} data-st={STATUS_KEY[now]} key={a.id}>
        <div className="sitem-row">
          <button type="button" className="check sel-check" role="checkbox" aria-checked={picked} data-do="toggle-select" data-id={a.id} aria-label={`Pilih ${a.label}`} title={picked ? 'Batal pilih' : 'Pilih akun'}><Icon name="check" /></button>
          <button type="button" className="sitem" title={`${a.label} · ${now}`} data-do="row" data-id={a.id} aria-expanded={open} aria-label={`${a.label}, ${now}. Tindakan akun`}>
            <Tile account={a} accounts={accounts} />
            <span className="cell__text meta">
              <b>{a.label}</b>
              <small>{now}{sync && <span className={`sync-chip sync-chip--${sync.tone}`}>{sync.label}</span>}</small>
            </span>
            <span className="dot" aria-hidden="true" />
          </button>
        </div>
        <div className="detail">
          <p className="muted">{`${a.siteName} · ${a.origin}`}</p>
          <div className="actions quick allpages__new">
            {!shown.has(a.id) && <QuickButton a={a} act="show" icon="eye">Tampilkan</QuickButton>}
            {state.view.panels.includes(a.id) && <QuickButton a={a} act="hide" icon="eyeoff">Sembunyikan</QuickButton>}
            {a.live && !a.asleep && <QuickButton a={a} act="sleep" icon="moon">Tidurkan</QuickButton>}
            {a.asleep && <QuickButton a={a} act="wake" icon="sun" tone=" btn--primary">Bangunkan</QuickButton>}
            {a.live && <QuickButton a={a} act="close" icon="close">Tutup panel</QuickButton>}
          </div>
          <div className="menu-list" role="group" aria-label={`Tindakan akun ${a.label}`}>
            <MenuItem a={a} act="cookie-import-account" icon="cookie" label="Impor cookie" />
            {accountItems(a)}
          </div>
        </div>
      </li>
    );
  };
  return (
    <section id="tab-accounts" className="sidetab" aria-label="Akun tersimpan" hidden={ui.tab !== 'accounts'}>
      <p id="counts" className="muted">{state && `${accounts.length} tersimpan · ${count(a => a.live)} hidup · ${count(a => a.live && !a.asleep && shown.has(a.id))} terlihat · ${count(a => a.asleep)} tidur`}</p>
      <label className="inwrap search-wrap"><Icon name="search" /><input id="search" className="input" type="search" placeholder="Cari akun" aria-label="Cari akun" /></label>
      <div className="side-quick">
        <button type="button" className="btn btn--sm side-cookie-btn" data-do="cookie-import"><Icon name="cookie" size="sm" />Impor cookie</button>
      </div>
      {loaded && <CategoryBar categories={categories} accounts={accounts} selected={selected} />}
      <div id="accounts" ref={list}>
        {groups.map(g => (
          <div className="group" data-category={g.id ?? ''} key={g.id ?? 'none'}>
            {g.name && <h3 className="section-label"><span>{g.name}</span><span>{g.items.length}</span></h3>}
            <ul aria-label={g.name || 'Akun'}>{g.items.map(row)}</ul>
          </div>
        ))}
        {filter !== 'all' && !groups.length && <p className="muted">{query ? 'Tidak ada akun yang cocok di kategori ini.' : 'Belum ada akun di kategori ini.'}</p>}
      </div>
    </section>
  );
}

function useReveal(visible) {
  const root = useRef(null);
  useLayoutEffect(() => { if (visible) revealList([...root.current.children], { y: 12 }); }, [visible]);
  return root;
}

function Downloads({ state }) {
  const visible = ui.tab === 'downloads';
  const root = useReveal(visible);
  return (
    <section id="tab-downloads" className="sidetab" aria-label="Unduhan" hidden={!visible} ref={root}>
      <p className="muted" id="download-dir">{state && `Disimpan di ${state.downloadDir}. File tidak dibuka otomatis.`}</p>
      <ul id="downloads">
        {(state?.downloads ?? []).map(d => {
          const [text, tone] = DOWNLOAD_STATUS[d.status] ?? [d.status, 'plain'];
          return (
            <li key={d.id}>
              <span>{d.file.split('\\').pop()}</span>
              <span className={`pill pill--${tone}`}>{text}</span>
              <span className="muted">{`${d.account} · ${d.origin} · ${time(d.started)}`}</span>
              <span className="muted">{d.file}</span>
              {d.status === 'done' && <button type="button" className="btn btn--sm" data-do="reveal" data-id={d.id}>Tampilkan di folder</button>}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function Agents({ state }) {
  const visible = ui.tab === 'agents';
  const root = useReveal(visible);
  return (
    <section id="tab-agents" className="sidetab" aria-label="Akses agent AI" hidden={!visible} ref={root}>
      <p className="muted" id="agent-note">{state && (state.agentAccess ? WARNING : 'Akses agent mati di sesi ini: pipa lokal tidak terbuka.')}</p>
      <p className="muted">Perintah MCP (stdio). NAMA hanya label untuk log:<code id="agent-command">{state && `"${state.agentCommand}" --agent NAMA`}</code></p>
      <div className="actions"><button type="button" className="btn btn--sm" data-do="resume-all">Lanjutkan semua</button><button type="button" className="btn btn--sm" data-do="load-log">Muat ulang log</button></div>
      <p className="muted">Log agent, terbaru di atas. Tanpa isi ketikan; disimpan 30 hari.</p>
      <ul id="agent-log" aria-label="Log agent">
        {ui.log && (ui.log.length ? ui.log.map((e, i) => <li key={`${e.time}-${i}`}>{`${time(e.time)} · ${e.agent} · ${e.account || '-'} · ${e.tool} · ${e.result}${e.domain ? ` · ${e.domain}` : ''}`}</li>) : <li className="muted">Belum ada.</li>)}
      </ul>
    </section>
  );
}

function ToolButton({ a, act, icon, label, title, className = '', ...props }) {
  return <button type="button" className={`ibtn ibtn--sm ibtn--flat icon${className}`} data-do={act} data-id={a.id} title={title ?? label} aria-label={`${label}: ${a.label}`} {...props}><Icon name={icon} /></button>;
}

/** The theme's popover menu (Overlays.tsx: PopView and openMenu) for card "..." menu and account right-click context menu. */
function CardMenu({ a, state, menu }) {
  const node = useRef(null);
  const [place, setPlace] = useState(null);
  const isContext = menu.kind === 'context';
  const anchor = () => document.querySelector(`#grid .card[data-account="${a.id}"] [data-do="more"]`);
  const items = () => [...node.current.querySelectorAll('[role="menuitem"]')];
  useLayoutEffect(() => {
    const width = node.current.offsetWidth, height = node.current.offsetHeight;
    if (isContext) {
      const left = Math.max(10, Math.min(menu.x, innerWidth - width - 10));
      const top = Math.max(10, Math.min(menu.y, innerHeight - height - 10));
      setPlace({ left, top, origin: `${Math.max(0, Math.min(width, menu.x - left))}px ${Math.max(0, Math.min(height, menu.y - top))}px` });
    } else {
      const from = anchor()?.getBoundingClientRect();
      if (!from) return;
      const left = Math.max(10, Math.min(from.right - width, innerWidth - width - 10));
      const above = from.bottom + 8 + height > innerHeight - 10 && from.top - height - 8 > 10;
      const top = above ? from.top - height - 8 : Math.max(10, Math.min(from.bottom + 8, innerHeight - height - 10));
      setPlace({ left, top, origin: `${from.left + from.width / 2 - left}px ${above ? '100%' : '0%'}` });
    }
    connectMenu(() => gsap.to(node.current, { scale: 0.96, opacity: 0, duration: motionDur(0.15), ease: 'power2.in' }));
  }, [menu.key]);
  useLayoutEffect(() => {
    if (!place) return;
    gsap.fromTo(node.current, { scale: 0.92, opacity: 0, y: -6, transformOrigin: place.origin }, { scale: 1, opacity: 1, y: 0, duration: motionDur(0.4), ease: 'back.out(2)', clearProps: 'transform,opacity' });
    items()[0]?.focus({ preventScroll: true });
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
  const props = { role: 'menuitem', tabIndex: -1 };
  const shown = new Set(state ? G.shownIds(state.view) : []);
  const isShown = shown.has(a.id);
  const inGrid = Boolean(state?.view.panels.includes(a.id));
  const picked = ui.selected.has(a.id);
  return (
    <div className="pop" ref={node} style={place ? { left: place.left, top: place.top } : { left: -9999, top: 0 }} onKeyDown={onKeyDown}>
      <div role="menu" aria-label={`Aksi lain: ${a.label}`}>
        {isContext ? (
          <>
            <MenuItem a={a} act="toggle-select" icon="check" label={picked ? 'Batal pilih' : 'Pilih akun'} {...props} />
            {!isShown && <MenuItem a={a} act="show" icon="eye" label="Tampilkan" {...props} />}
            {inGrid && <MenuItem a={a} act="hide" icon="eyeoff" label="Sembunyikan" {...props} />}
            <MenuItem a={a} act="cookie-import-account" icon="cookie" label="Impor cookie" {...props} />
            {a.live && <MenuItem a={a} act={a.asleep ? 'wake' : 'sleep'} icon={a.asleep ? 'sun' : 'moon'} label={a.asleep ? 'Bangunkan' : 'Tidurkan'} {...props} />}
            {isShown && <>
              <MenuItem a={a} act="left" icon="chevL" label="Pindah kiri" {...props} />
              <MenuItem a={a} act="right" icon="chevR" label="Pindah kanan" {...props} />
            </>}
            <div className="menu__sep" role="separator" />
            <MenuItem a={a} act="move" icon="tag" label="Pindah kategori" {...props} />
            <MenuItem a={a} act="rename" icon="edit" label="Ganti nama" {...props} />
            <div className="menu__sep" role="separator" />
            {a.live && <MenuItem a={a} act="close" icon="close" label="Tutup panel" {...props} />}
            <MenuItem a={a} act="logout" icon="logout" label="Logout" {...props} />
            <MenuItem a={a} act="delete" icon="trash" label="Hapus" danger {...props} />
          </>
        ) : (
          <>
            <MenuItem a={a} act="left" icon="chevL" label="Pindah kiri" {...props} />
            <MenuItem a={a} act="right" icon="chevR" label="Pindah kanan" {...props} />
            <MenuItem a={a} act={a.asleep ? 'wake' : 'sleep'} icon={a.asleep ? 'sun' : 'moon'} label={a.asleep ? 'Bangunkan' : 'Tidurkan'} {...props} />
            <MenuItem a={a} act="hide" icon="eyeoff" label="Sembunyikan" {...props} />
            <MenuItem a={a} act="cookie-import-account" icon="cookie" label="Impor cookie" {...props} />
            <div className="menu__sep" role="separator" />
            {accountItems(a, props)}
          </>
        )}
      </div>
    </div>
  );
}

function Card({ a, state }) {
  const view = ui.grid.view;
  // Agent status changes with every command; React patches the existing nodes, so Stop never moves from under the pointer.
  const key = a.agent.stopped ? 'dihentikan' : a.asleep ? 'tidur' : !a.live ? 'memuat' : a.agent.busy ? 'agent' : a.agent.needsUser ? 'perlu' : 'aktif';
  const [text, tone] = PILL[key];
  const pillText = key === 'agent' ? `Dipakai: ${a.agent.busy}` : text;
  const [stopIcon, stopLabel, stopAct] = a.agent.stopped ? ['play', 'Lanjutkan agent', 'agent-resume'] : ['pause', 'Stop agent', 'agent-stop'];
  const delay = ui.grid.enter[a.id];
  const note = ui.tooSmall.has(a.id) ? 'Jendela terlalu kecil' : ui.frozen ? 'Panel disembunyikan sementara.' : 'Memuat panel…';
  const still = !a.asleep && ui.stills[a.id];
  const picked = ui.selected.has(a.id);
  const sync = syncInfo(state, a.id);
  return (
    <section className={`card${delay === undefined ? '' : ' enter'}${picked ? ' is-selected' : ''}${sync ? ' is-synced' : ''}`} style={delay === undefined ? undefined : { '--delay': `${delay}ms` }} data-account={a.id} aria-label={`Panel ${a.label}`}>
      <header>
        <div className="top-row">
          <button type="button" className="check sel-check card-sel" role="checkbox" aria-checked={picked} data-do="toggle-select" data-id={a.id} aria-label={`Pilih panel ${a.label}`} title={picked ? 'Batal pilih' : 'Pilih panel'}><Icon name="check" /></button>
          <Tile account={a} accounts={state.accounts} />
          <div className="title" tabIndex={0} title={`${a.label} · ${a.origin}\nSeret untuk menukar posisi. Shift+seret: pilih banyak. Alt+panah: pindah. Ctrl+panah: lebar kolom.`}>
            <b>{a.label}</b><span className="origin"><bdi dir="ltr">{a.origin}</bdi></span>
          </div>
          <span className={`pill pill--${tone}`} data-st={key} title={pillText} role="img" aria-label={`Status: ${pillText}`}><span className="pill-text">{pillText}</span></span>
        </div>
        <div className="tools">
          {/* "Stop all" is lifted only by "resume all", not card by card. */}
          <ToolButton a={a} act={stopAct} icon={stopIcon} label={stopLabel} className={a.agent.busy || a.agent.stopped ? ' is-alert' : ''} disabled={state.agentsStopped} title={state.agentsStopped ? 'Semua agent dihentikan. Lanjutkan semua di tab Agent.' : stopLabel} />
          <ToolButton a={a} act="reload" icon="refresh" label="Muat ulang" />
          <ToolButton a={a} act="home" icon="home" label="Halaman awal" />
          <ToolButton a={a} act="max" icon="expand" label="Perbesar" title={view.maximized === a.id ? 'Kecilkan' : 'Perbesar'} aria-pressed={view.maximized === a.id} />
          <ToolButton a={a} act="more" icon="more" label="Aksi lainnya" aria-haspopup="menu" aria-expanded={ui.menu?.kind !== 'context' && ui.menu?.id === a.id} />
          <ToolButton a={a} act="close" icon="close" label="Tutup panel" />
        </div>
        {sync && (
          <div className="sync-row">
            <span className={`pill pill--${sync.tone} sync-pill`}>{sync.label}</span>
            {sync.kind === 'lagging' && <button type="button" className="btn btn--sm sync-resync" data-do="resync-account" data-id={a.id}>Ikutkan</button>}
          </div>
        )}
        {a.popup && <div className="popup"><RowButton a={a} act="popup">{`Buka popup di sini (${a.popup})`}</RowButton><RowButton a={a} act="dismiss-popup">Abaikan</RowButton></div>}
      </header>
      <div className="body">
        {a.asleep
          ? <div className="note"><p>Panel tidur. Ditidurkan manual untuk menghemat memori.</p><RowButton a={a} act="wake" tone=" btn--primary">Bangunkan</RowButton></div>
          : <span>{note}</span>}
        {still && <img src={still} alt="" />}
      </div>
    </section>
  );
}

function SyncBar({ state }) {
  const sync = state?.sync;
  const active = Boolean(sync?.enabled);
  const count = ui.selected.size;
  const syncCount = sync?.accounts?.length ?? count;
  return (
    <div id="syncbar" className={`syncbar${active ? ' is-active' : ''}`} role="toolbar" aria-label="Pilihan akun dan kendali bersama">
      <div className="syncbar__info">
        {active && (
          <span className={`pill pill--${sync.paused ? 'warn' : 'good'}`}>
            {sync.paused ? `Kendali bersama dijeda (${syncCount} panel)` : `Kendali bersama aktif (${syncCount} panel)`}
          </span>
        )}
        {count > 0 && <span className="syncbar__count">{`${count} akun dipilih`}</span>}
      </div>
      <div className="syncbar__actions">
        <button type="button" className="btn btn--sm" data-do="select-all-panels">Pilih semua panel</button>
        {count > 0 && <button type="button" className="btn btn--sm" data-do="show-selected">Tampilkan</button>}
        {count > 0 && <button type="button" className="btn btn--sm btn--ghost" data-do="clear-select">Batal pilih</button>}
        {active ? (
          <>
            <button type="button" className="btn btn--sm" data-do="sync-pause">
              <Icon name={sync.paused ? 'play' : 'pause'} size="sm" />
              {sync.paused ? 'Lanjutkan' : 'Jeda'}
            </button>
            <button type="button" className="btn btn--sm btn--danger" data-do="sync-stop">
              <Icon name="close" size="sm" />
              Matikan
            </button>
          </>
        ) : (
          <button type="button" className="btn btn--sm btn--primary" data-do="sync-start" disabled={count < 2} title={count < 2 ? 'Pilih minimal 2 akun' : 'Aktifkan kendali bersama'}>
            <Icon name="link" size="sm" />
            Kendali bersama
          </button>
        )}
      </div>
    </div>
  );
}

function Grid({ state }) {
  const model = ui.grid;
  const cards = model ? model.ids.map(id => state.accounts.find(a => a.id === id)).filter(Boolean) : [];
  return (
    <div id="grid" aria-label="Grid panel" style={model && { gridTemplateColumns: columnsOf(model.shape.widths), gridTemplateRows: `repeat(${model.shape.rows}, minmax(0, 1fr))` }}>
      {cards.map(a => <Card a={a} state={state} key={a.id} />)}
      {model && !cards.length && (state.accounts.length
        ? <p className="empty">Grid kosong. Klik nama akun di kiri, lalu Tampilkan.</p>
        : <div className="empty"><span className="empty__icon"><Icon name="users" /></span><b>Belum ada akun.</b><button type="button" className="btn btn--primary" data-do="add">Tambah akun</button></div>)}
      {ui.gutters.map((left, border) => <div className="gutter" tabIndex={0} role="separator" aria-orientation="vertical" aria-label={`Lebar kolom ${border + 1}. Gunakan panah kiri dan kanan.`} data-border={border} style={{ left }} key={border} />)}
    </div>
  );
}

/** Messages live below the grid: anything drawn over a native panel would be hidden by it. */
function MessageBar({ state }) {
  const node = useRef(null);
  useLayoutEffect(() => {
    if (!ui.status.text) return;
    node.current.style.animation = 'none';
    void node.current.offsetWidth; // restart the entrance animation for every message
    node.current.style.animation = '';
  }, [ui.status.seq]);
  const busy = state?.accounts.find(a => a.agent.busy);
  const stopped = state?.accounts.filter(a => a.agent.stopped).length;
  const agent = !state?.agentAccess ? '' : state.agentsStopped ? 'Semua agent dihentikan' : busy ? `Agent ${busy.agent.busy} memakai ${busy.label}` : `Agent: akses penuh${stopped ? `, ${stopped} akun dihentikan` : ''}`;
  const notice = ui.error || state?.notices.at(-1) || '';
  return (
    <div className="msgbar">
      <span id="agent-state" role="status">{agent}</span>
      <button type="button" className="btn btn--sm btn--danger" data-do="stop-all" id="stop-all" hidden={!state?.agentAccess || state.agentsStopped}>Stop semua agent</button>
      <span id="status" className="toast" role="status" aria-live="polite" ref={node}>{ui.status.text}</span>
      <span id="notice" role="alert" title={notice}>{notice}</span>
      <button type="button" className="btn btn--sm" data-do="dismiss" id="dismiss" hidden={!notice}>Tutup pesan</button>
    </div>
  );
}

function DialogFields({ fields, categories }) {
  // Only the site select decides whether the address fields show; other selects must not touch it.
  const [site, setSite] = useState(fields.find(f => f.name === 'site')?.options[0]?.value);
  const needsAddress = ui.state?.sites.find(s => s.id === site)?.needsAddress;
  return (
    <>
      {fields.map(f => f.type === 'button'
        ? <div className="field" key={f.name}><button type="button" className="btn" data-do={f.action}>{f.label}</button></div>
        : <label className="field" key={f.name} hidden={f.needsAddress && !needsAddress}>
            {f.type === 'checkbox'
              ? <><input type="checkbox" name={f.name} required={f.required} /><span>{f.label}</span></>
              : <><span>{f.label}</span>{f.options
                ? <select className="select" name={f.name} defaultValue={f.value} onChange={f.name === 'site' ? e => setSite(e.target.value) : undefined} data-cookie-input={f.cookieInput ? 'true' : undefined}>{f.options.map(o => <option value={o.value} key={o.value}>{o.label}</option>)}</select>
                : <input className="input" name={f.name} defaultValue={f.value ?? ''} maxLength={f.max ?? 2000} autoComplete="off" placeholder={f.placeholder ?? ''} data-cookie-input={f.cookieInput ? 'true' : undefined} />}</>}
          </label>)}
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

/** The demo's modal, on a native <dialog> so focus stays trapped and the page behind stays inert. */
function Dialog() {
  const node = useRef(null), d = ui.dialog;
  useLayoutEffect(() => {
    connectDialog(() => gsap.to(node.current, { scale: 0.94, opacity: 0, duration: 0.2, ease: 'power2.in' }).then(() => gsap.set(node.current, { clearProps: 'transform,opacity' })));
  }, []);
  useLayoutEffect(() => {
    if (!d || motionDur(1) === 0) return;
    // showModal() runs right after this render: measure on the next frame, then grow out of the button that opened it.
    const frame = requestAnimationFrame(() => {
      const from = d.opener?.getBoundingClientRect(), box = node.current.getBoundingClientRect();
      const x = from?.width ? from.left + from.width / 2 - box.left : box.width / 2;
      const y = from?.width ? from.top + from.height / 2 - box.top : box.height / 2;
      gsap.fromTo(node.current, { scale: 0.86, opacity: 0, transformOrigin: `${x}px ${y}px` }, { scale: 1, opacity: 1, duration: 0.5, ease: 'back.out(1.5)', clearProps: 'transform,opacity' });
    });
    return () => cancelAnimationFrame(frame);
  }, [d?.key]);
  return (
    <dialog id="dialog" className="modal" aria-labelledby="dialog-title" ref={node} onCancel={cancelDialog} onClose={dialogClosed}>
      <form method="dialog" id="dialog-form" onSubmit={submitDialog}
        onPaste={event => { if (ui.dialog?.cookieImport) event.preventDefault(); }}
        onKeyDown={event => { if (ui.dialog?.cookieImport && (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'v') event.preventDefault(); }}>
        <div className="modal__head"><div style={{ flex: 1, minWidth: 0 }}><h2 id="dialog-title">{d?.title}</h2><p id="dialog-text" hidden={!d?.text}>{d?.text}</p></div><button type="button" className="ibtn ibtn--flat ibtn--sm" aria-label="Tutup" disabled={ui.submitting} onClick={closeDialog}><Icon name="close" /></button></div>
        <div className="modal__body">
          <div id="dialog-fields" onInput={event => { if (event.target.dataset.cookieInput) invalidateCookiePreview(); }} onChange={event => { if (event.target.dataset.cookieInput) invalidateCookiePreview(); }}>
            {d && <DialogFields fields={d.fields} categories={d.categories} key={d.key} />}
          </div>
          {d?.cookieImport && <>
            <button type="button" className="btn btn--primary" data-do="paste-cookies" disabled={ui.submitting}>Tempel dari clipboard</button>
            {ui.cookiePreview && <section className="cookie-preview" aria-label="Pratinjau cookie">
              <p>{`Tujuan: ${ui.cookiePreview.target}`}</p>
              <p>{`${ui.cookiePreview.accepted} diterima · ${ui.cookiePreview.skipped.length} dilewati`}</p>
              <p className="muted">{ui.cookiePreview.warning}</p>
              {ui.cookiePreview.has_session && <p className="muted">Cookie sesi dapat hilang saat panel ditutup.</p>}
              {ui.cookiePreview.defaults.map(item => <p className="muted" key={item}>{`Diisi aplikasi: ${item}`}</p>)}
              <ul>{ui.cookiePreview.cookies.map((cookie, i) => <li key={`${cookie.name}-${i}`}>{`${cookie.name} · ${cookie.domain}${cookie.path} · ${cookie.same_site} · Secure=${cookie.secure} · HttpOnly=${cookie.http_only} · ${cookie.expires}`}</li>)}</ul>
              {ui.cookiePreview.skipped.map((item, i) => <p className="muted" key={`${item.entry}-${i}`}>{`Entri ${item.entry} dilewati: ${item.reason}`}</p>)}
            </section>}
          </>}
          <p id="dialog-error" role="alert">{ui.dialogError}</p>
        </div>
        <div className="modal__foot">
          <button type="button" className="btn" id="dialog-cancel" disabled={ui.submitting} onClick={closeDialog}>Batal</button>
          <button type="submit" className={`btn ${d?.danger ? 'btn--primary is-danger' : 'btn--primary'}`} id="dialog-ok" disabled={ui.submitting}>{d?.ok}</button>
        </div>
      </form>
    </dialog>
  );
}

function Dock() {
  const darkNow = ui.theme === 'gelap';
  const railLabel = ui.mini ? 'Lebarkan sidebar' : 'Lipat sidebar';
  const item = (icon, label, props) => (
    <button type="button" className="dock__btn" aria-label={label} {...props}><Icon name={icon} /><span className="dock__tip" aria-hidden="true">{label}</span></button>
  );
  return (
    <nav className="dock" aria-label="Aksi cepat">
      {item('search', 'Cari akun', { 'data-do': 'search' })}
      {item('plus', 'Tambah akun', { 'data-do': 'add' })}
      {item('cookie', 'Impor cookie', { 'data-do': 'cookie-import' })}
      {item('panel', railLabel, { id: 'rail', 'data-do': 'rail', 'aria-expanded': !ui.mini })}
      <span className="dock__sep" aria-hidden="true" />
      {item(darkNow ? 'sun' : 'moon', darkNow ? 'Mode terang' : 'Mode gelap', { id: 'theme', onClick: e => toggleTheme(e.currentTarget) })}
    </nav>
  );
}

/** The demo's entrance: brand, tabs, indicator, then the dock and its buttons. */
function useEntrance(root) {
  useLayoutEffect(() => {
    const q = selector => root.current.querySelectorAll(selector);
    const timeline = gsap.timeline();
    timeline.fromTo(q('.top > .brand'), { y: -14, opacity: 0 }, { y: 0, opacity: 1, duration: motionDur(0.6), ease: 'expo.out', clearProps: 'transform,opacity' });
    timeline.fromTo(q('.tabs__track > .tab'), { y: -10, opacity: 0 }, { y: 0, opacity: 1, duration: motionDur(0.5), ease: 'power3.out', stagger: motionDur(0.03), clearProps: 'transform,opacity' }, motionDur(0.05));
    timeline.fromTo(q('.tabs__pill'), { scale: 0.6 }, { scale: 1, duration: motionDur(0.6), ease: 'back.out(2.2)', clearProps: 'transform' }, motionDur(0.3));
    timeline.fromTo(q('.dock'), { x: -90 }, { x: 0, duration: motionDur(0.8), ease: 'expo.out', clearProps: 'transform' }, motionDur(0.12));
    timeline.fromTo(q('.dock__btn'), { opacity: 0, scale: 0.6 }, { opacity: 1, scale: 1, duration: motionDur(0.45), ease: 'back.out(2.4)', stagger: motionDur(0.03), clearProps: 'transform,opacity' }, motionDur(0.3));
  }, []);
}

export function App() {
  const [, setVersion] = useState(0);
  const root = useRef(null);
  useLayoutEffect(() => { connect(() => flushSync(() => setVersion(v => v + 1))); }, []);
  useEffect(() => init(), []);
  useEffect(() => {
    // The demo pops the icon of a pressed button.
    const press = event => { const b = event.target.closest?.('.ibtn, .dock__btn, .seg button'); if (b && !b.disabled) pressPop(b); };
    document.addEventListener('pointerdown', press);
    return () => document.removeEventListener('pointerdown', press);
  }, []);
  useEntrance(root);
  const state = ui.state;
  const syncBarVisible = ui.selected.size > 0 || Boolean(state?.sync?.enabled);
  const prevSyncBar = useRef(syncBarVisible);
  useLayoutEffect(() => {
    if (prevSyncBar.current !== syncBarVisible) {
      prevSyncBar.current = syncBarVisible;
      const frame = requestAnimationFrame(() => schedulePlace());
      return () => cancelAnimationFrame(frame);
    }
  }, [syncBarVisible]);
  return (
    <div className="shell" ref={root}>
      <header className="top">
        <span className="brand"><span className="brand__mark"><Icon name="logo" /></span><span className="brand__name">RJ Tools</span></span>
        <TopTabs tab={ui.tab} counts={{ accounts: state?.accounts.length ?? 0, downloads: state?.downloads.length ?? 0 }} />
        <span aria-hidden="true" />
      </header>
      <Dock />
      <aside className="side card-surface" aria-label="Akun dan unduhan">
        <Accounts state={state} />
        <Downloads state={state} />
        <Agents state={state} />
      </aside>
      <main>
        <Head state={state} />
        {Boolean(state?.pendingDeletion) && <p id="pending" role="alert">{`Data sesi lama (${state.pendingDeletion} profil) belum terhapus seluruhnya dari PC ini. Dicoba lagi saat RJ Tools dibuka. Tutup program lain yang mungkin memakai filenya.`}</p>}
        {!state?.pendingDeletion && <p id="pending" role="alert" hidden />}
        {syncBarVisible && <SyncBar state={state} />}
        <Grid state={state} />
        <MessageBar state={state} />
      </main>
      {ui.menu && state?.accounts.some(a => a.id === ui.menu.id) && <CardMenu a={state.accounts.find(a => a.id === ui.menu.id)} state={state} menu={ui.menu} key={ui.menu.key ?? ui.menu.id} />}
      <div id="marquee" className="marquee-box" hidden />
      <Dialog />
    </div>
  );
}
