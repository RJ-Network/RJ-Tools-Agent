// Components taken from the rj-tools-ui demo (TabStrip, Seg, dock, popover, dialog motion), applied to
// the RJ Tools screens. Account names, file names and origins are untrusted text: React only renders them as text.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { gsap } from 'gsap';
import { Icon } from './demo/Icons';
import { clipIndicator, flash, initMagnetic, motionDur, popIn, pressPop, revealList, shake } from './demo/motion';
import { Manager } from './Manager';
import { G, TOAST_OUT, ghostOut, cancelDialog, charCount, closeDialog, closeMenu, columnsOf, rowsOf, connect, connectDialog, pill, connectMenu, dialogClosed, init, status, stillFor, submitDialog, toggleTheme, ui, update } from './controller';

/** What full access means. The user chose it; the app must not make it sound smaller. */
const WARNING = 'Peringatan, akses penuh tanpa izin per akun: program apa pun di akun Windows Anda bisa tersambung tanpa didaftarkan, lalu membaca dan mengendalikan semua akun di semua situs. Termasuk mengirim, memposting, membayar, dan menghapus; mengisi password, kode, dan kartu; menambah, logout, dan menghapus akun; mengunggah file apa pun yang bisa Anda baca di PC ini, termasuk kunci dan data sesi; dan menyimpan unduhan, termasuk file program, ke folder mana pun kecuali folder Startup Windows. File program di tempat lain masih bisa dijalankan oleh Anda, Windows, atau aplikasi lain (misalnya lewat profil PowerShell atau folder XLSTART), jadi agent yang tertipu masih bisa mengambil alih PC ini. Halaman penipu bisa memancing agent melakukan semua itu, dan situs bisa membatasi akun Anda. Isi panel (teks dan gambar) dikirim ke aplikasi agent dan bisa diteruskan ke penyedia model AI-nya. Yang masih ada: tombol Stop, log, dan CAPTCHA tetap harus Anda selesaikan. RJ Tools tidak pernah membuka atau menjalankan file unduhan.';

const TABS = [['accounts', 'Akun'], ['sites', 'Platform'], ['scripts', 'Skrip'], ['tasks', 'Tugas'], ['materials', 'Bahan'], ['data', 'Data'], ['downloads', 'Unduhan'], ['agents', 'Agent']];
const PRESETS = [['1', '1 kolom', '1'], ['2', '2 kolom', '2'], ['2x2', '2×2', '2×2'], ['3', '3 kolom', '3']];
const TASK_STATUS = { antre: ['antre', 'plain'], dikerjakan: ['dikerjakan', 'info'], selesai: ['selesai', 'good'], gagal: ['gagal', 'bad'] };
const DOWNLOAD_STATUS = { running: ['berjalan', 'info'], done: ['selesai', 'good'], failed: ['gagal', 'bad'] };
const STATUS_KEY = { terlihat: 'terlihat', 'hidup, tersembunyi': 'hidup', tidur: 'tidur', tersimpan: 'tersimpan' };

const time = seconds => new Date(seconds * 1000).toLocaleString('id-ID');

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

function TopTabs({ tab, counts }) {
  const track = useRef(null), pill = useRef(null), selector = `[data-tab="${tab}"]`;
  const first = useRef(true);
  useLayoutEffect(() => {
    // Only when the tab or a count changes: calling it on every render would restart the slide.
    clipIndicator(pill.current, track.current.querySelector(selector), { animate: !first.current, radius: 999 });
    first.current = false;
  }, [tab, counts.accounts, counts.sites, counts.scripts, counts.tasks, counts.downloads]);
  useEffect(() => {
    const redraw = () => clipIndicator(pill.current, track.current.querySelector(`[aria-pressed="true"]`), { animate: false, radius: 999 });
    const observer = new ResizeObserver(redraw);
    observer.observe(track.current);
    document.fonts?.ready.then(redraw);
    return () => observer.disconnect();
  }, []);
  const label = (id, text, original) => <>{text}{counts[id] !== undefined && <span className="tab__count" id={original && (id === 'accounts' || id === 'downloads') ? `${id === 'accounts' ? 'account' : 'download'}-count` : undefined}>{counts[id]}</span>}</>;
  return (
    <nav className="tabs nav" aria-label="Alat">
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
  const custom = G.customCount(view?.preset);
  const root = useRef(null), thumb = useRef(null), preset = view?.preset;
  const first = useRef(true);
  useLayoutEffect(() => {
    if (!preset) return;
    clipIndicator(thumb.current, root.current.querySelector('[aria-pressed="true"]'), { animate: !first.current, radius: 99 });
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
      {PRESETS.map(([id, text, short]) => <button type="button" data-preset={id} aria-pressed={id === preset} aria-label={text} title={text} key={id}>{short}{id !== '2x2' && <span className="seg__word">kolom</span>}</button>)}
      <button type="button" id="columns-btn" data-do="columns-menu" aria-pressed={custom > 0} aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'columns'} aria-label={custom ? `Kolom kustom: ${custom} kolom` : 'Jumlah kolom kustom'} title="Pilih 1 sampai 9 kolom">{custom || 'Lain'}<Icon name="chevD" size="sm" /></button>
    </div>
  );
}

function Toolbar({ state }) {
  return (
    <div className="head__actions" role="toolbar" aria-label="Tata letak">
      <Seg view={state?.view} />
      <button type="button" id="layouts" className="btn btn--sm picker" data-do="layouts" aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'layouts'}><Icon name="panel" size="sm" /><span>Tata letak</span><Icon name="chevD" size="sm" /></button>
      <button type="button" id="manager-btn" className="btn btn--sm" data-do="mgr-open" aria-haspopup="dialog" title="Kelola banyak akun sekaligus"><Icon name="all" size="sm" /><span>Kelola akun</span></button>
      {Boolean(state?.scripts?.length) && (
        <div id="scriptbar" className="scriptbar" role="group" aria-label="Skrip: jalankan di panel yang dipilih">
          {state.scripts.map(x => <button type="button" className="btn btn--sm" data-do="script-run" data-id={x.id} title={`Jalankan di panel terpilih: ${x.name}`} key={x.id}><Icon name="code" size="sm" /><span>{x.name}</span></button>)}
        </div>
      )}
    </div>
  );
}

function Tile({ account: a, accounts }) {
  const index = accounts.findIndex(x => x.id === a.id);
  return <span className="av av--staff tile" style={{ '--h': `var(--h${(index % 5) + 1})` }}>{[...a.label.trim()][0]?.toUpperCase() ?? '?'}</span>;
}

const RowButton = ({ a, act, icon, children, tone = '' }) => <button type="button" className={`btn btn--sm${tone}`} data-do={act} data-id={a.id} aria-label={`${children}: ${a.label}`}>{icon && <Icon name={icon} />}{children}</button>;

const MenuItem = ({ a, act, icon, label, danger, ...props }) => (
  <button type="button" className={`menu__item${danger ? ' menu__item--danger' : ''}`} data-do={act} data-id={a.id} aria-label={`${label}: ${a.label}`} {...props}><Icon name={icon} /><span>{label}</span></button>
);

/** What can be done to an account. `inCard` adds the two header buttons a narrow card has no room for. */
function AccountActions({ a, state, props, inCard }) {
  const isShown = G.shownIds(state.view).includes(a.id), inGrid = state.view.panels.includes(a.id);
  const item = (act, icon, label, danger) => <MenuItem a={a} act={act} icon={icon} label={label} danger={danger} {...props} />;
  return (
    <>
      {!isShown && item('show', 'eye', a.live && !inGrid ? 'Pulihkan' : 'Tampilkan')}
      {inGrid && item('hide', 'minus', 'Minimalkan')}
      {isShown && item('toggle-select', 'check', ui.selected.has(a.id) ? 'Batal pilih' : 'Pilih panel')}
      {item('cookie-import-account', 'cookie', 'Impor cookie')}
      {a.live && item(a.asleep ? 'wake' : 'sleep', a.asleep ? 'sun' : 'moon', a.asleep ? 'Bangunkan' : 'Tidurkan')}
      {isShown && state.view.panels.length > 1 && <>{item('minimize-others', 'minus', 'Minimalkan panel lain')}{item('close-others', 'close', 'Tutup panel lain')}</>}
      <div className="menu__sep" role="separator" />
      {item('move', 'tag', 'Pindah kategori')}
      {item('rename', 'edit', 'Ganti nama')}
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

const categoryChoices = (categories, accounts) => {
  const countOf = id => accounts.filter(a => (a.category ?? null) === id).length;
  return [
    { id: 'all', name: 'Semua', count: accounts.length },
    ...categories.map(c => ({ id: c.id, name: c.name, count: countOf(c.id) })),
    { id: 'uncategorized', name: 'Tanpa kategori', count: countOf(null) },
  ];
};

/** A themed drop-down instead of the system list, which cannot be styled or animated. */
function CategoryBar({ categories, accounts, selected }) {
  const current = categoryChoices(categories, accounts).find(c => c.id === selected);
  return (
    <div className="catbar">
      <button type="button" id="category-filter" className="btn btn--sm picker" data-do="category-menu" value={selected} aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'category'} aria-label={`Filter kategori: ${current.name} (${current.count})`}>
        <span>{current.name}</span><small>{current.count}</small><Icon name="chevD" size="sm" />
      </button>
      <button type="button" className="ibtn ibtn--sm ibtn--ring" data-do="categories" aria-label="Kelola kategori" title="Buat atau kelola kategori"><Icon name="plus" /></button>
    </div>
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
  const found = accounts.filter(a => !query || `${a.label} ${a.origin} ${a.siteName}`.toLowerCase().includes(query));
  const groups = categories.length
    ? [...categories, { id: null, name: 'Tanpa kategori' }]
        .filter(c => filter === 'all' || (filter === 'uncategorized' ? c.id === null : c.id === filter))
        .map(c => ({ ...c, items: found.filter(a => (a.category ?? null) === c.id) }))
        .filter(g => g.items.length)
    : [{ id: null, name: '', items: found.filter(a => filter !== 'uncategorized' || (a.category ?? null) === null) }].filter(g => g.items.length);
  const listed = groups.map(g => g.items.map(a => a.id).join()).join('|');
  useLayoutEffect(() => { if (loaded && ui.tab === 'accounts') revealList([...list.current.querySelectorAll('.section-label, li, :scope > p')].slice(0, 14), { x: -10, y: 0, stagger: 0.03 }); }, [loaded, ui.tab, ui.category, listed]);
  useLayoutEffect(() => { const open = list.current.querySelector('li.open .detail__clip'); if (open) revealList([open.firstElementChild, ...open.querySelectorAll('.menu__item, .menu__sep')], { y: 12 }); }, [ui.openRow]);
  const row = a => {
    const now = status(a, shown), open = ui.openRow === a.id, sync = syncInfo(state, a.id);
    return (
      <li className={open ? 'open' : ''} data-account={a.id} data-st={STATUS_KEY[now]} key={a.id}>
        <button type="button" className="sitem" title={`${a.label} · ${now}`} data-do="row" data-id={a.id} aria-expanded={open} aria-label={`${a.label}, ${now}. Tindakan akun`}>
          <Tile account={a} accounts={accounts} />
          <span className="cell__text meta">
            <b>{a.label}</b>
            <small>{now}{sync && <span className={`sync-chip sync-chip--${sync.tone}`}>{sync.label}</span>}</small>
          </span>
          <span className="dot" aria-hidden="true" />
        </button>
        <div className="detail">
          <div className="detail__clip">
            <p className="muted">{`${a.siteName} · ${a.origin}`}</p>
            <div className="menu-list" role="group" aria-label={`Tindakan akun ${a.label}`}><AccountActions a={a} state={state} /></div>
          </div>
        </div>
      </li>
    );
  };
  return (
    <section id="tab-accounts" className="sidetab" aria-label="Akun tersimpan" hidden={ui.tab !== 'accounts'}>
      <p id="counts" className="muted">{state && `${accounts.length} tersimpan · ${count(a => a.live)} hidup · ${count(a => a.live && !a.asleep && shown.has(a.id))} terlihat · ${count(a => a.asleep)} tidur`}</p>
      <label className="inwrap search-wrap"><Icon name="search" /><input id="search" className="input" type="search" placeholder="Cari akun" aria-label="Cari akun" /></label>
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

function Sites({ state }) {
  const visible = ui.tab === 'sites';
  const root = useReveal(visible);
  const sites = state?.sites ?? [];
  return (
    <section id="tab-sites" className="sidetab" aria-label="Platform" hidden={!visible} ref={root}>
      <RoomHead title="Platform" />
      <p className="muted">Platform menentukan alamat awal dan domain yang boleh dibuka akun. Isi sekali di sini; saat menambah akun Anda cukup memilih platform, tanpa mengisi URL atau domain.</p>
      <div className="actions"><button type="button" className="btn btn--sm btn--primary" data-do="site-add"><Icon name="plus" size="sm" />Tambah platform</button></div>
      <ul id="sites" aria-label="Daftar platform">
        {sites.map(s => {
          const used = state.accounts.filter(a => a.site === s.id).length;
          return (
            <li className="site" data-site={s.id} key={s.id}>
              <span className="cell__text meta">
                <b>{s.name}</b>
                <small>{used} akun</small>
                <small className="site__where" title={s.startUrl}>{`${s.startUrl}${s.domains?.length ? ` · ${s.domains.join(', ')}` : ''}`}</small>
              </span>
              <span className="site__tools">
                <button type="button" className="ibtn ibtn--sm ibtn--flat" data-do="site-edit" data-id={s.id} aria-label={`Ubah platform: ${s.name}`} title="Ubah platform"><Icon name="edit" /></button>
                <button type="button" className="ibtn ibtn--sm ibtn--flat" data-do="site-delete" data-id={s.id} aria-label={`Hapus platform: ${s.name}`} title="Hapus platform (akun tidak ikut terhapus)"><Icon name="trash" /></button>
              </span>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function Scripts({ state }) {
  const visible = ui.tab === 'scripts';
  const root = useReveal(visible);
  const scripts = state?.scripts ?? [];
  const recordings = state?.recordings ?? [];
  const recording = state?.sync?.recording;
  return (
    <section id="tab-scripts" className="sidetab" aria-label="Skrip" hidden={!visible} ref={root}>
      <RoomHead title="Skrip" />
      <p className="muted">Skrip Anda sendiri (seperti bookmarklet) dijalankan di satu panel lewat tombolnya di atas, hanya saat Anda menekannya. Pilih satu panel dulu (menu panel, Pilih panel), atau biarkan hanya satu panel yang tampil.</p>
      <p className="muted"><b>Hati-hati:</b> skrip berjalan sebagai halaman yang sedang login di akun itu, jadi bisa membaca dan mengubah apa pun yang bisa dilakukan akun tersebut. Skrip tempelan dari orang lain bisa mencuri sesi atau akun Anda. Tempel hanya skrip yang Anda tulis atau baca dan percaya. Skrip tersimpan di PC ini dan tidak dikirim ke mana pun, tidak bisa dilihat atau dijalankan agent, dan tidak ikut Kendali Bersama.</p>
      <div className="actions"><button type="button" className="btn btn--sm btn--primary" data-do="script-add"><Icon name="plus" size="sm" />Tambah skrip</button></div>
      <h3 className="section-label"><span>Skrip tempel</span><span>{scripts.length}</span></h3>
      <ul id="scripts" aria-label="Daftar skrip">
        {scripts.map(x => (
          <li className="site script" data-script={x.id} key={x.id}>
            <span className="cell__text meta"><b>{x.name}</b><small>{x.length.toLocaleString('id-ID')} karakter</small></span>
            <span className="site__tools">
              <button type="button" className="ibtn ibtn--sm ibtn--flat" data-do="script-edit" data-id={x.id} aria-label={`Ubah skrip: ${x.name}`} title="Ubah skrip"><Icon name="edit" /></button>
              <button type="button" className="ibtn ibtn--sm ibtn--flat" data-do="script-delete" data-id={x.id} aria-label={`Hapus skrip: ${x.name}`} title="Hapus skrip"><Icon name="trash" /></button>
            </span>
          </li>
        ))}
      </ul>
      <h3 className="section-label"><span>Skrip rekaman</span><span>{recordings.length}</span></h3>
      <p className="muted">Rekam langkah Anda sekali di satu panel (klik, ketikan, pilihan, gulir), lalu putar ulang di panel yang Anda pilih. Langkah yang elemennya belum muncul ditunggu sampai 10 detik.</p>
      <div className="actions">
        <button type="button" className="btn btn--sm btn--primary" data-do="record-start" disabled={Boolean(recording)}><Icon name="record" size="sm" />Rekam di panel terpilih</button>
        <button type="button" className="btn btn--sm" data-do="playback-stop">Hentikan pemutaran</button>
      </div>
      <ul id="recordings" aria-label="Daftar skrip rekaman">
        {recordings.map(r => (
          <li className="site script" data-recording={r.id} key={r.id}>
            <span className="cell__text meta"><b>{r.name}</b><small>{`${r.steps} langkah`}</small></span>
            <span className="site__tools">
              <button type="button" className="btn btn--sm" data-do="record-play" data-id={r.id} title="Putar di panel yang dipilih">Putar</button>
              <button type="button" className="ibtn ibtn--sm ibtn--flat" data-do="record-delete" data-id={r.id} aria-label={`Hapus rekaman: ${r.name}`} title="Hapus rekaman"><Icon name="trash" /></button>
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}

function Tasks({ state }) {
  const visible = ui.tab === 'tasks';
  const root = useReveal(visible);
  const tasks = state?.tasks ?? [];
  const schedules = state?.schedules ?? [];
  const label = id => state?.accounts.find(a => a.id === id)?.label ?? id;
  return (
    <section id="tab-tasks" className="sidetab" aria-label="Tugas" hidden={!visible} ref={root}>
      <RoomHead title="Tugas" />
      <p className="muted">Antrean pekerjaan untuk agent. Tulis tugasnya, agent yang tersambung mengambil yang paling lama menunggu (take_task) lalu melaporkan hasilnya (finish_task). Tugas yang gagal muncul di Perlu Anda.</p>
      <div className="actions"><button type="button" className="btn btn--sm btn--primary" data-do="task-add"><Icon name="plus" size="sm" />Tambah tugas</button></div>
      <h3 className="section-label"><span>Antrean</span><span>{tasks.length}</span></h3>
      <ul id="tasks" aria-label="Daftar tugas">
        {tasks.map(t => {
          const [text, tone] = TASK_STATUS[t.status] ?? [t.status, 'plain'];
          return (
            <li data-task={t.id} key={t.id}>
              <span className="cell__text meta">
                <b>{t.title}</b>
                <small>{[t.account && label(t.account), t.agent && `agent ${t.agent}`, time(t.updated)].filter(Boolean).join(' · ')}</small>
                {t.result && <small className="task__result">{t.result}</small>}
              </span>
              <span className={`pill pill--${tone}`}>{text}</span>
              <span className="site__tools">
                {t.status !== 'antre' && <button type="button" className="btn btn--sm" data-do="task-retry" data-id={t.id} title="Masukkan lagi ke antrean">Ulangi</button>}
                <button type="button" className="ibtn ibtn--sm ibtn--flat" data-do="task-delete" data-id={t.id} aria-label={`Hapus tugas: ${t.title}`} title="Hapus tugas"><Icon name="trash" /></button>
              </span>
            </li>
          );
        })}
        {!tasks.length && <li className="muted">Belum ada tugas.</li>}
      </ul>
      <h3 className="section-label"><span>Jadwal</span><span>{schedules.length}</span></h3>
      <p className="muted">Setiap hari pada jam PC ini: masukkan tugas ke antrean, atau putar skrip rekaman di akun yang dipilih. Jadwal hanya berjalan saat aplikasi terbuka; yang terlambat lebih dari 15 menit dilewati sampai besok. Skrip tempel tidak bisa dijadwalkan.</p>
      <div className="actions">
        <button type="button" className="btn btn--sm" data-do="schedule-task"><Icon name="plus" size="sm" />Jadwalkan tugas</button>
        <button type="button" className="btn btn--sm" data-do="schedule-recording" disabled={!state?.recordings?.length} title={state?.recordings?.length ? undefined : 'Belum ada skrip rekaman'}><Icon name="plus" size="sm" />Jadwalkan rekaman</button>
      </div>
      <ul id="schedules" aria-label="Daftar jadwal">
        {schedules.map(j => (
          <li data-schedule={j.id} key={j.id}>
            <span className="pill pill--info">{j.time}</span>
            <span className="cell__text meta">
              <b>{j.kind === 'tugas' ? j.target : `Putar "${state.recordings.find(r => r.id === j.target)?.name ?? j.target}"`}</b>
              <small>{j.kind === 'tugas' ? 'Tugas baru ke antrean' : j.accounts.map(label).join(', ')}{j.lastRun ? ` · terakhir ${j.lastRun}` : ''}</small>
            </span>
            <button type="button" className="ibtn ibtn--sm ibtn--flat" data-do="schedule-delete" data-id={j.id} aria-label={`Hapus jadwal ${j.time}`} title="Hapus jadwal"><Icon name="trash" /></button>
          </li>
        ))}
        {!schedules.length && <li className="muted">Belum ada jadwal.</li>}
      </ul>
    </section>
  );
}

function Materials({ state }) {
  const visible = ui.tab === 'materials';
  const root = useReveal(visible);
  const materials = state?.materials ?? [];
  return (
    <section id="tab-materials" className="sidetab" aria-label="Bahan" hidden={!visible} ref={root}>
      <RoomHead title="Bahan" />
      <p className="muted">Teks dan file siap pakai. Agent membacanya lewat list_materials dan get_material (file untuk upload_file), dan Anda bisa menyalinnya untuk ditempel di panel. Bahan tersimpan di PC ini tanpa enkripsi: jangan simpan kata sandi atau kode di sini.</p>
      <div className="actions">
        <button type="button" className="btn btn--sm btn--primary" data-do="material-text"><Icon name="plus" size="sm" />Tambah teks</button>
        <button type="button" className="btn btn--sm" data-do="material-file"><Icon name="plus" size="sm" />Tambah file</button>
      </div>
      <h3 className="section-label"><span>Bahan</span><span>{materials.length}</span></h3>
      <ul id="materials" aria-label="Daftar bahan">
        {materials.map(m => (
          <li data-material={m.id} key={m.id}>
            <span className="cell__text meta"><b>{m.name}</b><small>{m.detail}</small></span>
            <span className="pill pill--plain">{m.kind}</span>
            <span className="site__tools">
              <button type="button" className="btn btn--sm" data-do="material-copy" data-id={m.id} title={m.kind === 'file' ? 'Salin path file' : 'Salin teks'}>Salin</button>
              <button type="button" className="ibtn ibtn--sm ibtn--flat" data-do="material-delete" data-id={m.id} aria-label={`Hapus bahan: ${m.name}`} title="Hapus bahan"><Icon name="trash" /></button>
            </span>
          </li>
        ))}
        {!materials.length && <li className="muted">Belum ada bahan.</li>}
      </ul>
    </section>
  );
}

function Data({ state }) {
  const visible = ui.tab === 'data';
  const root = useReveal(visible);
  const files = (state?.downloads ?? []).filter(d => d.account === 'Data' && d.origin === 'tabel');
  return (
    <section id="tab-data" className="sidetab" aria-label="Data" hidden={!visible} ref={root}>
      <RoomHead title="Data" />
      <p className="muted">Ambil semua tabel di halaman panel yang dipilih (atau semua panel yang tampil) menjadi satu file CSV di folder unduhan. Kolom pertama nama akun, kolom kedua nomor tabel di halaman itu. Hanya teks yang terlihat di tabel yang diambil, paling banyak 20 tabel per halaman.</p>
      <div className="actions"><button type="button" className="btn btn--sm btn--primary" data-do="tables-export"><Icon name="download" size="sm" />Ambil tabel ke CSV</button></div>
      <h3 className="section-label"><span>File CSV</span><span>{files.length}</span></h3>
      <ul id="data-files" aria-label="File CSV">
        {files.map(d => (
          <li key={d.id}>
            <span className="cell__text meta"><b>{d.file.split('\\').pop()}</b><small>{time(d.started)}</small></span>
            <button type="button" className="btn btn--sm" data-do="reveal" data-id={d.id}>Tampilkan di folder</button>
          </li>
        ))}
        {!files.length && <li className="muted">Belum ada file.</li>}
      </ul>
    </section>
  );
}

/** The head of a room: the tool's name, as on its tab, and a line on what it holds. */
function RoomHead({ title, children }) {
  return <header className="room__head"><h2>{title}</h2>{children}</header>;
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
      <RoomHead title="Unduhan" />
      <p className="muted" id="download-dir">{state && `Disimpan di ${state.downloadDir}. File tidak dibuka otomatis.`}</p>      <ul id="downloads">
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
  const waiting = state?.accounts.filter(a => a.agent.needsUser) ?? [];
  const failed = state?.downloads.filter(d => d.status === 'failed') ?? [];
  const failedTasks = state?.tasks?.filter(t => t.status === 'gagal') ?? [];
  const [find, setFind] = useState('');
  const q = find.trim().toLowerCase();
  const log = (ui.log ?? []).filter(e => !q || `${e.agent} ${e.account} ${e.tool} ${e.domain ?? ''} ${e.result}`.toLowerCase().includes(q));
  return (
    <section id="tab-agents" className="sidetab" aria-label="Akses agent AI" hidden={!visible} ref={root}>
      <RoomHead title="Agent" />
      <h3 className="section-label"><span>Perlu Anda</span><span>{waiting.length + failed.length + failedTasks.length}</span></h3>
      <ul id="needs-user" aria-label="Perlu Anda">
        {waiting.map(a => (
          <li key={a.id}>
            <span className="cell__text meta"><b>{a.label}</b><small>{`${a.siteName} · agent menunggu Anda (misalnya CAPTCHA atau kode)`}</small></span>
            <button type="button" className="btn btn--sm btn--primary" data-do="goto" data-id={a.id}>Buka panel</button>
          </li>
        ))}
        {failed.map(d => (
          <li key={d.id}>
            <span className="cell__text meta"><b>{d.file.split('\\').pop()}</b><small>{`Unduhan gagal · ${d.account} · ${time(d.started)}`}</small></span>
            <button type="button" className="btn btn--sm" data-tab="downloads">Lihat Unduhan</button>
          </li>
        ))}
        {failedTasks.map(t => (
          <li key={t.id}>
            <span className="cell__text meta"><b>{t.title}</b><small>{`Tugas gagal${t.agent ? ` · agent ${t.agent}` : ''}${t.result ? ` · ${t.result}` : ''}`}</small></span>
            <button type="button" className="btn btn--sm" data-tab="tasks">Lihat Tugas</button>
          </li>
        ))}
        {!waiting.length && !failed.length && !failedTasks.length && <li className="muted">Tidak ada yang menunggu Anda.</li>}
      </ul>
      <p className="muted" id="agent-note">{state && (state.agentAccess ? WARNING : 'Akses agent mati di sesi ini: pipa lokal tidak terbuka.')}</p>
      <p className="muted">Perintah MCP (stdio). NAMA hanya label untuk log:<code id="agent-command">{state && `"${state.agentCommand}" --agent NAMA`}</code></p>
      <div className="actions"><button type="button" className="btn btn--sm" data-do="resume-all">Lanjutkan semua</button><button type="button" className="btn btn--sm" data-do="load-log">Muat ulang log</button></div>
      <p className="muted">Log agent, terbaru di atas. Tanpa isi ketikan; disimpan 30 hari.</p>
      <label className="inwrap"><Icon name="search" /><input className="input" type="search" placeholder="Cari di log agent" aria-label="Cari di log agent" value={find} onChange={e => setFind(e.target.value)} /></label>
      <div id="agent-log" role="table" aria-label="Log agent" aria-rowcount={log.length + 1}>
        <div className="log-row log-head" role="row">{['Waktu', 'Agent', 'Akun', 'Perintah', 'Domain', 'Hasil'].map(h => <span role="columnheader" key={h}>{h}</span>)}</div>
        {log.slice(0, 500).map((e, i) => (
          <div className="log-row" role="row" key={`${e.time}-${i}`}>
            <span role="cell">{time(e.time)}</span><span role="cell">{e.agent}</span><span role="cell">{e.account || '-'}</span><span role="cell">{e.tool}</span><span role="cell">{e.domain || '-'}</span><span role="cell" data-result={e.result}>{e.result}</span>
          </div>
        ))}
        {ui.log && !log.length && <p className="muted">{q ? 'Tidak ada baris yang cocok.' : 'Belum ada.'}</p>}
      </div>
    </section>
  );
}

function ToolButton({ a, act, icon, label, title, className = '', ...props }) {
  return <button type="button" className={`ibtn ibtn--sm ibtn--flat icon${className}`} data-do={act} data-id={a.id} title={title ?? label} aria-label={`${label}: ${a.label}`} {...props}><Icon name={icon} /></button>;
}

/** The theme's popover menu (Overlays.tsx: PopView and openMenu). It opens from `menu.anchor`, or at the
 *  pointer for a right click. */
function PopMenu({ menu, label, children }) {
  const node = useRef(null);
  const [place, setPlace] = useState(null);
  const isContext = menu.kind === 'context';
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
      const left = Math.max(10, Math.min(menu.kind === 'category' ? from.left : from.right - width, innerWidth - width - 10));
      const above = from.bottom + 8 + height > innerHeight - 10 && from.top - height - 8 > 10;
      const top = above ? from.top - height - 8 : Math.max(10, Math.min(from.bottom + 8, innerHeight - height - 10));
      setPlace({ left, top, origin: `${from.left + from.width / 2 - left}px ${above ? '100%' : '0%'}` });
    }
    connectMenu(() => gsap.to(node.current, { scale: 0.96, opacity: 0, duration: motionDur(0.15), ease: 'power2.in' }));
  }, [menu.key]);
  useLayoutEffect(() => {
    if (!place) return;
    gsap.fromTo(node.current, { scale: 0.92, opacity: 0, y: -6, transformOrigin: place.origin }, { scale: 1, opacity: 1, y: 0, duration: motionDur(0.4), ease: 'back.out(2)', clearProps: 'transform,opacity' });
    (node.current.querySelector('[aria-checked="true"]') ?? items()[0])?.focus({ preventScroll: true });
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

/** Palet perintah (Ctrl+K): every tool, command and account in one filtered list. Its rows are the same
 *  data-tab / data-do buttons as elsewhere, so the shell's click handler runs them. */
const COMMANDS = [['add', 'Tambah akun'], ['search', 'Cari akun'], ['mgr-open', 'Kelola akun'], ['site-add', 'Tambah platform'], ['script-add', 'Tambah skrip'], ['stop-all', 'Stop semua agent'], ['resume-all', 'Lanjutkan semua agent'], ['settings', 'Pengaturan']];
function Palette({ state }) {
  const node = useRef(null), input = useRef(null);
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const q = query.trim().toLowerCase();
  const rows = [
    ...TABS.map(([id, text]) => ({ key: `t${id}`, group: 'Alat', text, props: { 'data-tab': id } })),
    ...COMMANDS.map(([act, text]) => ({ key: `c${act}`, group: 'Perintah', text, props: { 'data-do': act } })),
    ...state.accounts.map(a => ({ key: `a${a.id}`, group: 'Akun', text: a.label, hint: a.siteName, props: { 'data-do': 'goto', 'data-id': a.id } })),
  ].filter(r => !q || `${r.text} ${r.hint ?? ''} ${r.group}`.toLowerCase().includes(q)).slice(0, 40);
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
      <label className="inwrap"><Icon name="search" /><input ref={input} className="input" type="search" placeholder="Cari alat, perintah, atau akun" aria-label="Cari alat, perintah, atau akun" aria-controls="palette-list" value={query} onChange={e => { setQuery(e.target.value); setActive(0); }} /></label>
      <div id="palette-list" role="listbox" aria-label="Hasil">
        {rows.map((r, i) => (
          <button type="button" className="menu__item" role="option" tabIndex={-1} aria-selected={i === pick} key={r.key} onPointerMove={() => i !== pick && setActive(i)} {...r.props}>
            <span>{r.text}</span><small>{r.hint ? `${r.group} · ${r.hint}` : r.group}</small>
          </button>
        ))}
        {!rows.length && <p className="muted">Tidak ada yang cocok.</p>}
      </div>
    </div>
  );
}

function Menus({ state }) {
  const menu = ui.menu;
  if (!menu || !state) return null;
  if (menu.kind === 'palette') return <Palette state={state} key={menu.key} />;
  if (menu.kind === 'category') {
    return (
      <PopMenu menu={menu} label="Filter kategori" key={menu.key}>
        {categoryChoices(state.categories, state.accounts).map(c => (
          <button type="button" className="menu__item" role="menuitemradio" tabIndex={-1} aria-checked={menu.value === c.id} data-do="filter" data-id={c.id} key={c.id}><Icon name="check" /><span>{c.name}</span><small>{c.count}</small></button>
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
  return a ? <PopMenu menu={menu} label={`Aksi lain: ${a.label}`} key={menu.key}><AccountActions a={a} state={state} props={menuProps} inCard={menu.kind === 'card'} /></PopMenu> : null;
}

function Card({ a, state }) {
  const view = ui.grid.view;
  // Agent status changes with every command; React patches the existing nodes, so Stop never moves from under the pointer.
  const [text, tone, key] = pill(a);
  const pillText = key === 'agent' ? `Dipakai: ${a.agent.busy}` : text;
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
            <b>{a.label}</b><span className="origin"><bdi dir="ltr">{a.origin}</bdi></span>
          </div>
          <span ref={pillNode} className={`pill pill--${tone}`} data-st={key} title={pillText} role="img" aria-label={`Status: ${pillText}`}><span className="pill-text">{pillText}</span></span>
        </div>
        <div className="tools">
          {/* "Stop all" is lifted only by "resume all", not card by card. */}
          <ToolButton a={a} act={stopAct} icon={stopIcon} label={stopLabel} className={a.agent.busy || a.agent.stopped ? ' is-alert' : ''} disabled={state.agentsStopped} title={state.agentsStopped ? 'Semua agent dihentikan. Lanjutkan semua di tab Agent.' : stopLabel} />
          <ToolButton a={a} act="reload" icon="refresh" label="Muat ulang" />
          <ToolButton a={a} act="home" icon="home" label="Halaman awal" />
          <ToolButton a={a} act="max" icon="expand" label="Perbesar" title={view.maximized === a.id ? 'Kecilkan' : 'Perbesar'} aria-pressed={view.maximized === a.id} />
          <ToolButton a={a} act="more" icon="more" label="Aksi lainnya" aria-haspopup="menu" aria-expanded={ui.menu?.kind === 'card' && ui.menu.id === a.id} />
          <ToolButton a={a} act="hide" icon="minus" label="Minimalkan" />
          <ToolButton a={a} act="close" icon="close" label="Tutup panel" />
        </div>
        {sync && (
          <div className="sync-row">
            <span className={`pill pill--${sync.tone} sync-pill`}>{sync.label}</span>
          </div>
        )}
        {a.popup && <div className="popup"><RowButton a={a} act="popup">{`Buka popup di sini (${a.popup})`}</RowButton><RowButton a={a} act="dismiss-popup">Abaikan</RowButton></div>}
      </header>
      <div className="body">
        {a.asleep
          ? <div className="note"><p>Panel tidur. Ditidurkan manual untuk menghemat memori.</p><RowButton a={a} act="wake" tone=" btn--primary">Bangunkan</RowButton></div>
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
  const used = state?.accounts.filter(a => a.agent.busy) ?? [];
  const busy = used[0];
  const stopped = state?.accounts.filter(a => a.agent.stopped).length;
  const agent = !state?.agentAccess ? '' : state.agentsStopped ? 'Semua agent dihentikan' : busy ? `Agent ${busy.agent.busy} memakai ${used.length > 1 ? `${used.length} akun` : busy.label}` : `Agent: akses penuh${stopped ? `, ${stopped} akun dihentikan` : ''}`;
  const notice = ui.error || state?.notices.at(-1) || '';
  const tools = ui.selected.size > 0 || Boolean(state?.sync?.enabled);
  useLayoutEffect(() => { if (notice) shake(alert.current); }, [notice]);
  const agentNode = useFlash(agent);
  const waiting = (state?.accounts.filter(a => a.agent.needsUser).length ?? 0) + (state?.downloads.filter(d => d.status === 'failed').length ?? 0) + (state?.tasks?.filter(t => t.status === 'gagal').length ?? 0);
  const waitingNode = useFlash(waiting);
  return (
    <div className={`msgbar${tools ? ' has-tools' : ''}`}>
      <span ref={agentNode} id="agent-state" role="status">{agent}</span>
      <button type="button" className="btn btn--sm btn--danger" data-do="stop-all" id="stop-all" hidden={!state?.agentAccess || state.agentsStopped}>Stop semua agent</button>
      {waiting > 0 && <button type="button" ref={waitingNode} className="pill pill--warn needs-chip" data-tab="agents" title="Buka daftar Perlu Anda di Agent">{`Perlu Anda · ${waiting}`}</button>}
      {state?.sync?.recording && (
        <span className="rec-chip" role="status">
          <span className="rec-dot" aria-hidden="true" />
          {`Merekam di ${state.accounts.find(a => a.id === state.sync.recording.account)?.label ?? 'panel'} · ${state.sync.recording.steps} langkah`}
          <button type="button" className="btn btn--sm btn--primary" data-do="record-save" disabled={!state.sync.recording.steps}>Selesai</button>
          <button type="button" className="btn btn--sm" data-do="record-cancel">Batal</button>
        </span>
      )}
      <Tray state={state} />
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

function DialogFields({ fields, categories }) {
  const [site, setSite] = useState(fields.find(f => f.name === 'site')?.options[0]?.value);
  const chosen = ui.state?.sites.find(s => s.id === site);
  return (
    <>
      {fields.map(f => f.type === 'cookies'
        ? <CookieBox name={f.name} label={f.label} key={f.name} />
        : f.type === 'password'
        ? <label className="field" key={f.name}><span>{f.label}</span><input className="input" type="password" name={f.name} maxLength={f.max ?? 256} autoComplete="new-password" placeholder={f.placeholder ?? ''} /></label>
        : f.type === 'check'
        ? <label className="field field--check" key={f.name}><input type="checkbox" name={f.name} /><span>{f.label}</span></label>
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

/** The demo's modal, on a native <dialog> so focus stays trapped and the page behind stays inert. */
function Dialog() {
  const node = useRef(null), d = ui.dialog;
  useLayoutEffect(() => {
    connectDialog(() => gsap.to(node.current, { scale: 0.94, opacity: 0, duration: motionDur(0.2), ease: 'power2.in' }).then(() => gsap.set(node.current, { clearProps: 'transform,opacity' })));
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
          <button type="button" className="btn" id="dialog-cancel" hidden={Boolean(d?.target)} disabled={ui.submitting} onClick={closeDialog}>Batal</button>
          <button type="submit" className={`btn magnetic ${d?.danger ? 'btn--primary is-danger' : 'btn--primary'}`} id="dialog-ok" disabled={ui.submitting}>{d?.ok}</button>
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
      {item('panel', railLabel, { id: 'rail', 'data-do': 'rail', 'aria-expanded': !ui.mini })}
      <span className="dock__sep" aria-hidden="true" />
      {item(darkNow ? 'sun' : 'moon', darkNow ? 'Mode terang' : 'Mode gelap', { id: 'theme', onClick: e => toggleTheme(e.currentTarget) })}
      {item('gear', 'Pengaturan', { id: 'settings', 'data-do': 'settings' })}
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
    <div className="shell" ref={root}>
      <header className="top">
        <span className="brand"><span className="brand__mark"><Icon name="logo" /></span><span className="brand__name">RJ Tools</span></span>
        <TopTabs tab={ui.tab} counts={{ accounts: state?.accounts.length ?? 0, sites: state?.sites.length ?? 0, scripts: state?.scripts?.length ?? 0, tasks: state?.tasks?.filter(t => t.status === 'antre').length ?? 0, downloads: state?.downloads.length ?? 0 }} />
        <Toolbar state={state} />
      </header>
      <Dock />
      <aside className="side card-surface" aria-label="Akun dan unduhan">
        <Accounts state={state} />
        <Sites state={state} />
        <Scripts state={state} />
        <Tasks state={state} />
        <Materials state={state} />
        <Data state={state} />
        <Downloads state={state} />
        <Agents state={state} />
      </aside>
      <main>
        {Boolean(state?.pendingDeletion) && <p id="pending" role="alert">{`Data sesi lama (${state.pendingDeletion} profil) belum terhapus seluruhnya dari PC ini. Dicoba lagi saat RJ Tools dibuka. Tutup program lain yang mungkin memakai filenya.`}</p>}
        {!state?.pendingDeletion && <p id="pending" role="alert" hidden />}
        <Grid state={state} />
        <MessageBar state={state} />
      </main>
      <Menus state={state} />
      <div id="marquee" className="marquee-box" hidden />
      <Dialog />
      <Manager />
    </div>
  );
}
