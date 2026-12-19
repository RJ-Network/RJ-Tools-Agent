// The full-screen account manager: a table that stays fast with hundreds of accounts (only the rows in view
// are drawn), bulk actions on the ticked rows, bulk create, and import/export of the account list.
// Passwords are never in `ui.state`: a revealed one lives in `ui.mgr.shown` for 30 seconds, then is dropped.
import { useState } from 'react';
import { Icon } from './demo/Icons';
import { DiscordLogo, FacebookLogo, GithubLogo, GoogleLogo, InstagramLogo, LinkedinLogo, OpenAiLogo, PinterestLogo, RedditLogo, SpotifyLogo, TelegramLogo, ThreadsLogo, TiktokLogo, TwitchLogo, WhatsappLogo, XLogo, YoutubeLogo } from '@phosphor-icons/react';
import * as A from '../../ui/accounts.js';
import { MGR_ROW, cancelManager, pill, categoryName, closeManager, invoke, managerClosed, mgrRows, refresh, ui, update } from './controller';

const MASK = '••••••••';
const MAX_BULK = 200;
const set = patch => update({ mgr: { ...ui.mgr, ...patch } });
const message = error => String(error?.message ?? error);

/** A platform's picture: its bundled brand logo, else one white letter on its own colour (no picture is fetched from the web). */
/** Known platforms by id or name: Phosphor brand logo (bundled, MIT) on the brand colour, white kept at 4.5:1. */
const BRANDS = [
  [/tiktok/, TiktokLogo, '#111111'], [/instagram/, InstagramLogo, '#c13584', 'bold'], [/youtube/, YoutubeLogo, '#dc2626'],
  [/facebook/, FacebookLogo, '#1565d8'], [/twitter|^x$|x\.com/, XLogo, '#111111'], [/threads/, ThreadsLogo, '#111111', 'bold'],
  [/telegram/, TelegramLogo, '#1d7fb8'], [/whatsapp/, WhatsappLogo, '#15803d'], [/discord/, DiscordLogo, '#5865f2'],
  [/linkedin/, LinkedinLogo, '#0a66c2'], [/pinterest/, PinterestLogo, '#bd081c'], [/reddit/, RedditLogo, '#d93a00'],
  [/gmail|google/, GoogleLogo, '#d93025', 'bold'], [/spotify/, SpotifyLogo, '#15803d'], [/twitch/, TwitchLogo, '#7c3aed'],
  [/github/, GithubLogo, '#111111'], [/openai|chatgpt/, OpenAiLogo, '#111111'],
];
const brandOf = t => { const id = String(t.site ?? '').toLowerCase(), name = String(t.siteName ?? '').toLowerCase(); return BRANDS.find(([re]) => re.test(id) || re.test(name)); };
export const PlatformIcon = ({ t }) => {
  const brand = brandOf(t);
  if (!brand) return <span className="picon" style={{ '--c': A.colorOf(t.site) }} aria-hidden="true">{A.initial(t.siteName)}</span>;
  const [, Logo, color, weight = 'fill'] = brand;
  return <span className="picon picon--logo" style={{ '--c': color }} aria-hidden="true"><Logo weight={weight} /></span>;
};

/** Overlapping platform icons, three slots at most (past three the third is "+N"). With `act` it is one button. */
export function PlatformStack({ tabs, shown = new Set(), act, id, open, label }) {
  const { icons, more } = A.stackOf(tabs, shown);
  const names = tabs.map(t => t.siteName).join(', ');
  const body = <>{icons.map(t => <PlatformIcon t={t} key={t.id} />)}{more > 0 && <span className="picon picon--more" aria-hidden="true">{`+${more}`}</span>}</>;
  if (!act) return <span className="pstack" role="img" aria-label={names} title={names}>{body}</span>;
  return <button type="button" className="pstack" data-do={act} data-id={id} aria-expanded={open} aria-label={`Platform ${label}: ${names}`} title={names}>{body}</button>;
}

function Row({ a, index, selected }) {
  const shown = ui.mgr.shown[a.id];
  return (
    <div className={`mgr-row${selected ? ' is-selected' : ''}`} role="row" aria-rowindex={index + 2} aria-selected={selected} data-account={a.id} style={{ top: index * MGR_ROW, height: MGR_ROW }}>
      <span role="cell"><input type="checkbox" checked={selected} onChange={() => {}} data-do="mgr-toggle" data-id={a.id} aria-label={`Pilih ${a.label}`} /></span>
      <span role="cell" className="mgr-cell mgr-name" title={a.label}><b>{a.label}</b>{a.live && <small>terbuka</small>}</span>
      <span role="cell" className="mgr-cell" title={a.username ?? ''}>{a.username ?? '—'}</span>
      <span role="cell" className="mgr-cell mgr-pw">
        {a.hasPassword ? <>
          <code>{shown ?? MASK}</code>
          <button type="button" className="btn btn--sm btn--flat" data-do="mgr-pw-show" data-id={a.id} aria-label={`${shown === undefined ? 'Tampilkan' : 'Sembunyikan'} password ${a.label}`}>{shown === undefined ? 'Tampilkan' : 'Sembunyikan'}</button>
          <button type="button" className="btn btn--sm btn--flat" data-do="mgr-pw-copy" data-id={a.id} aria-label={`Salin password ${a.label}`}>Salin</button>
        </> : '—'}
      </span>
      <span role="cell" className="mgr-cell">{(([text, tone]) => <span className={`pill pill--${tone}`}>{text}</span>)(a.live || a.asleep || a.agent.stopped ? pill(a) : ['Tersimpan', 'plain'])}</span>
      <span role="cell" className="mgr-cell"><PlatformStack tabs={a.tabList} /></span>
      <span role="cell" className="mgr-cell">{categoryName(a.category) || '—'}</span>
      <span role="cell"><button type="button" className="ibtn ibtn--sm ibtn--flat" data-do="mgr-edit" data-id={a.id} aria-label={`Ubah data akun ${a.label}`} title="Ubah nama, username, password"><Icon name="edit" /></button></span>
    </div>
  );
}

function Table() {
  const [top, setTop] = useState(0);
  const rows = mgrRows(), m = ui.mgr;
  const first = Math.max(0, Math.floor(top / MGR_ROW) - 6), last = Math.min(rows.length, first + 48);
  const everyone = rows.length > 0 && rows.every(a => m.sel.has(a.id));
  return (
    <div className="mgr-table" role="table" aria-label="Daftar akun" aria-rowcount={rows.length + 1}>
      <div className="mgr-row mgr-head" role="row" aria-rowindex={1}>
        <span role="columnheader"><input type="checkbox" checked={everyone} onChange={() => {}} data-do="mgr-all" aria-label="Pilih semua akun yang tampil" /></span>
        <span role="columnheader">Nama</span><span role="columnheader">Username</span><span role="columnheader">Password</span><span role="columnheader">Status</span><span role="columnheader">Platform</span><span role="columnheader">Kategori</span><span role="columnheader"><span className="sr-only">Ubah</span></span>
      </div>
      <div id="mgr-scroll" className="mgr-scroll" onScroll={event => setTop(event.currentTarget.scrollTop)} tabIndex={0} aria-label="Isi tabel akun">
        <div style={{ height: rows.length * MGR_ROW, position: 'relative' }}>
          {rows.slice(first, last).map((a, i) => <Row a={a} index={first + i} selected={m.sel.has(a.id)} key={a.id} />)}
        </div>
        {!rows.length && <p className="muted mgr-empty">{ui.state.accounts.length ? 'Tidak ada akun yang cocok dengan pencarian atau filter.' : 'Belum ada akun. Buat dari tombol "Buat banyak akun" atau "Impor".'}</p>}
      </div>
    </div>
  );
}

function ListView() {
  const m = ui.mgr, rows = mgrRows(), picked = m.sel.size;
  const act = (id, label, icon) => <button type="button" className="btn btn--sm" data-do={id} disabled={!picked}><Icon name={icon} size="sm" /><span>{label}</span></button>;
  return (
    <>
      <div className="mgr-tools">
        <input id="mgr-search" className="input" type="search" placeholder="Cari nama, username, platform" aria-label="Cari akun" value={m.search} onChange={e => set({ search: e.target.value })} />
        <select id="mgr-platform" className="select" aria-label="Filter platform" value={m.platform} onChange={e => set({ platform: e.target.value })}>
          <option value="">Semua platform</option>{ui.state.sites.map(s => <option value={s.id} key={s.id}>{s.name}</option>)}
        </select>
        <select id="mgr-category" className="select" aria-label="Filter kategori" value={m.category} onChange={e => set({ category: e.target.value })}>
          <option value="">Semua kategori</option><option value="-">Tanpa kategori</option>{ui.state.categories.map(c => <option value={c.id} key={c.id}>{c.name}</option>)}
        </select>
        <select id="mgr-sort" className="select" aria-label="Urutkan" value={m.sort} onChange={e => set({ sort: e.target.value })}>
          <option value="name">Urut: nama</option><option value="platform">Urut: platform</option><option value="category">Urut: kategori</option>
        </select>
      </div>
      <p className="muted">Salin password: Riwayat Clipboard Windows (Win+V) atau sinkron clipboard bisa menyimpannya, dan pembersihan otomatis tidak menghapus salinan di sana.</p>
      <div className="mgr-bar" role="toolbar" aria-label="Aksi untuk akun terpilih">
        <span id="mgr-count" className="muted" aria-live="polite">{`${rows.length} dari ${ui.state.accounts.length} akun · ${picked} dipilih`}</span>
        {act('mgr-open-panels', 'Buka sebagai panel', 'panel')}{act('mgr-rename', 'Ubah nama', 'edit')}{act('mgr-category', 'Ubah kategori', 'tag')}
        <button type="button" className="btn btn--sm is-danger" data-do="mgr-delete" disabled={!picked}><Icon name="trash" size="sm" /><span>Hapus</span></button>
        {Boolean(picked) && <button type="button" className="btn btn--sm btn--flat" data-do="mgr-clear">Batal pilih</button>}
      </div>
      <Table />
    </>
  );
}

/** One account per line: `nama[,username[,password]]`; or a number and a name pattern. Shows what will be made first. */
function CreateView() {
  const [site, setSite] = useState(ui.mgr.platform || ui.state.sites[0]?.id || '');
  const [category, setCategory] = useState('');
  const [text, setText] = useState('');
  const [count, setCount] = useState('');
  const [pattern, setPattern] = useState('akun-{n}');
  const [report, setReport] = useState(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const lines = text.split(/\r?\n/).map(l => l.trim()).filter(Boolean);
  const total = Number(count) > 0 ? Number(count) : 0;
  const rows = lines.length
    ? lines.map(line => { const [label = '', username = '', ...rest] = line.split(','); return { label: label.trim(), username: username.trim() || null, password: rest.length ? rest.join(',') : null }; })
    : Array.from({ length: Math.min(total, 1000) }, (_, i) => ({ label: pattern.replace(/\{n\}/g, i + 1), username: null, password: null }));
  const bad = rows.filter(r => !r.label || [...r.label].length > 60).length;
  const problem = !ui.state.sites.length ? 'Belum ada platform. Buat dulu di tab Platform.' : !lines.length && total && !pattern.includes('{n}') ? 'Pola nama harus memuat {n}.' : rows.length > MAX_BULK ? `Terlalu banyak: paling banyak ${MAX_BULK} akun sekali buat.` : '';
  const go = async () => {
    setBusy(true); setError(''); setReport(null);
    try {
      const made = await invoke('create_accounts', { site, category: category || null, rows });
      setReport(made);
      if (made.every(r => r.ok)) { setText(''); setCount(''); }
      await refresh(true);
    } catch (e) { setError(message(e)); } finally { setBusy(false); }
  };
  return (
    <section id="mgr-create" className="mgr-page" aria-label="Buat banyak akun">
      <p className="muted">Pilih platform dan kategori, lalu tempel daftar (satu akun per baris: <code>nama[,username[,password]]</code>) atau isi jumlah dan pola nama. Alamat dan domain diambil dari platform. Password disimpan terenkripsi di PC ini (Windows DPAPI); program lain yang berjalan sebagai pengguna Windows yang sama masih bisa membukanya. Jangan tempel password dari sumber yang tidak Anda percaya.</p>
      <div className="mgr-form">
        <label className="field"><span>Platform</span><select id="cr-site" className="select" value={site} onChange={e => setSite(e.target.value)}>{ui.state.sites.map(s => <option value={s.id} key={s.id}>{s.name}</option>)}</select></label>
        <label className="field"><span>Kategori</span><select id="cr-category" className="select" value={category} onChange={e => setCategory(e.target.value)}><option value="">Tanpa kategori</option>{ui.state.categories.map(c => <option value={c.id} key={c.id}>{c.name}</option>)}</select></label>
        <label className="field mgr-wide"><span>Daftar akun (opsional)</span><textarea id="cr-list" className="textarea" rows={6} spellCheck={false} autoComplete="off" value={text} onChange={e => setText(e.target.value)} placeholder={'toko-1,budi@contoh.com,sandi\ntoko-2'} /></label>
        <label className="field"><span>Atau jumlah akun</span><input id="cr-count" className="input" type="number" min="0" max={MAX_BULK} value={count} onChange={e => setCount(e.target.value)} disabled={lines.length > 0} /></label>
        <label className="field"><span>Pola nama</span><input id="cr-pattern" className="input" value={pattern} onChange={e => setPattern(e.target.value)} disabled={lines.length > 0} /></label>
      </div>
      <div id="cr-preview" className="mgr-preview" aria-live="polite">
        <b>{rows.length ? `Pratinjau: ${rows.length} akun akan dibuat` : 'Belum ada akun untuk dibuat.'}</b>
        {bad > 0 && <span className="is-bad">{` · ${bad} baris tanpa nama atau terlalu panjang akan gagal`}</span>}
        <ul>{rows.slice(0, 8).map((r, i) => <li key={i}>{r.label || '(tanpa nama)'}{r.username ? ` · ${r.username}` : ''}{r.password ? ` · ${MASK}` : ''}</li>)}{rows.length > 8 && <li>{`… dan ${rows.length - 8} lainnya`}</li>}</ul>
      </div>
      {(problem || error) && <p className="is-bad" role="alert">{problem || error}</p>}
      <div className="actions"><button type="button" id="cr-go" className="btn btn--primary" disabled={busy || !rows.length || Boolean(problem)} onClick={go}>{busy ? 'Membuat…' : `Buat ${rows.length} akun`}</button></div>
      {report && <div id="cr-report" className="mgr-report"><b>{`${report.filter(r => r.ok).length} berhasil, ${report.filter(r => !r.ok).length} gagal`}</b><ul>{report.map((r, i) => <li className={r.ok ? '' : 'is-bad'} key={i}>{r.ok ? '✓' : '✗'} {r.label || '(tanpa nama)'}{r.ok ? '' : ` — ${r.error}`}</li>)}</ul></div>}
    </section>
  );
}

function ImportView() {
  const [text, setText] = useState('');
  const [pass, setPass] = useState('');
  const [preview, setPreview] = useState(null);
  const [duplicate, setDuplicate] = useState('skip');
  const [make, setMake] = useState(false);
  const [report, setReport] = useState(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const run = async job => { setBusy(true); setError(''); try { await job(); } catch (e) { setError(message(e)); } finally { setBusy(false); } };
  const pick = async event => {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) return;
    if (file.size > 2_000_000) return setError('Berkas terlalu besar (paling banyak 2 MB).');
    if (!/\.json$/i.test(file.name)) return setError('Pilih berkas .json hasil ekspor RJ Tools.');
    setPreview(null); setReport(null); setError('');
    setText(await file.text());
  };
  const check = () => run(async () => { setReport(null); setPreview(await invoke('preview_import', { text, passphrase: pass || null })); });
  const apply = () => run(async () => {
    const done = await invoke('apply_import', { text, passphrase: pass || null, duplicate, createPlatforms: make });
    setReport(done); setPreview(null); setText(''); setPass('');
    await refresh(true);
  });
  const rows = preview?.rows ?? [], usable = rows.filter(r => r.status !== 'invalid').length;
  return (
    <section id="mgr-import" className="mgr-page" aria-label="Impor akun">
      <p className="muted">Impor hanya membaca data (nama, platform, kategori, username, dan password bila berkasnya terenkripsi). Isi berkas tidak pernah dijalankan atau dibuka. Cookie dan sesi tidak termasuk. Paling banyak 500 akun dan 2 MB per berkas.</p>
      <div className="mgr-form">
        <label className="field"><span>Berkas ekspor (.json)</span><input id="imp-file" className="input" type="file" accept=".json,application/json" onChange={pick} /></label>
        <label className="field"><span>Passphrase (hanya untuk berkas terenkripsi)</span><input id="imp-pass" className="input" type="password" autoComplete="off" value={pass} onChange={e => setPass(e.target.value)} /></label>
        <label className="field mgr-wide"><span>Atau tempel isi berkas</span><textarea id="imp-text" className="textarea" rows={4} spellCheck={false} autoComplete="off" value={text} onChange={e => { setText(e.target.value); setPreview(null); }} /></label>
      </div>
      <div className="actions"><button type="button" id="imp-check" className="btn" disabled={busy || !text.trim()} onClick={check}>Pratinjau</button></div>
      {error && <p className="is-bad" role="alert">{error}</p>}
      {preview && <div id="imp-preview" className="mgr-preview">
        <b>{`${rows.length} baris: ${rows.filter(r => r.status === 'new').length} baru, ${rows.filter(r => r.status === 'duplicate').length} sudah ada, ${rows.filter(r => r.status === 'invalid').length} tidak valid`}</b>
        {preview.missingPlatforms.length > 0 && <label className="field field--check"><input id="imp-make" type="checkbox" checked={make} onChange={e => setMake(e.target.checked)} /><span>{`Buat ${preview.missingPlatforms.length} platform yang belum ada (${preview.missingPlatforms.map(p => `${p.name}: ${p.startUrl}`).join('; ')})`}</span></label>}
        <fieldset className="mgr-radio"><legend>Akun yang sudah ada (nama dan platform sama)</legend>
          <label><input type="radio" name="dup" value="skip" checked={duplicate === 'skip'} onChange={() => setDuplicate('skip')} /> Lewati</label>
          <label><input type="radio" name="dup" value="overwrite" checked={duplicate === 'overwrite'} onChange={() => setDuplicate('overwrite')} /> Timpa kategori, username, dan password-nya</label>
        </fieldset>
        <ul className="mgr-list">{rows.slice(0, 40).map((r, i) => <li className={r.status === 'invalid' ? 'is-bad' : ''} key={i}>{`${r.label} · ${r.platform || '?'} · ${{ new: 'baru', duplicate: 'sudah ada', invalid: 'tidak valid' }[r.status]}${r.reason ? ` (${r.reason})` : ''}${r.hasPassword ? ' · ada password' : ''}`}</li>)}{rows.length > 40 && <li>{`… dan ${rows.length - 40} baris lain`}</li>}</ul>
        <div className="actions"><button type="button" id="imp-go" className="btn btn--primary" disabled={busy || !usable} onClick={apply}>{`Impor ${usable} akun`}</button></div>
      </div>}
      {report && <div id="imp-report" className="mgr-report"><b>{`${report.created} dibuat, ${report.updated} ditimpa, ${report.skipped} dilewati, ${report.failed} gagal`}</b>
        <ul>{report.rows.filter(r => r.status === 'failed').map((r, i) => <li className="is-bad" key={i}>{`✗ ${r.label} — ${r.reason}`}</li>)}</ul></div>}
    </section>
  );
}

function ExportView() {
  const picked = ui.mgr.sel.size;
  const [scope, setScope] = useState(picked ? 'picked' : 'all');
  const [withPass, setWithPass] = useState(false);
  const [pass, setPass] = useState('');
  const [again, setAgain] = useState('');
  const [done, setDone] = useState(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const mismatch = withPass && ([...pass].length < 12 || pass !== again);
  const go = async () => {
    setBusy(true); setError(''); setDone(null);
    try { setDone(await invoke('export_accounts', { ids: scope === 'picked' ? [...ui.mgr.sel] : null, withPasswords: withPass, passphrase: withPass ? pass : null })); setPass(''); setAgain(''); }
    catch (e) { setError(message(e)); } finally { setBusy(false); }
  };
  return (
    <section id="mgr-export" className="mgr-page" aria-label="Ekspor akun">
      <p className="muted">Format JSON (teks biasa yang bisa dibaca dan dicek, dan dapat diimpor lagi). Isinya nama akun (label), platform, kategori, dan username atau email akun. <b>Berkas ini berisi data akun; simpan di tempat aman. Nama akun dan username/email tetap terbaca polos di berkas, bahkan tanpa password.</b> Cookie dan sesi login tidak pernah ikut. Password tidak ikut kecuali Anda mencentangnya di bawah; bila ikut, seluruh berkas dienkripsi dengan passphrase Anda (lupa passphrase = berkas tidak bisa dibuka).</p>
      <fieldset className="mgr-radio"><legend>Akun yang diekspor</legend>
        <label><input type="radio" name="scope" checked={scope === 'all'} onChange={() => setScope('all')} /> {`Semua akun (${ui.state.accounts.length})`}</label>
        <label><input type="radio" name="scope" disabled={!picked} checked={scope === 'picked'} onChange={() => setScope('picked')} /> {`Hanya yang dipilih (${picked})`}</label>
      </fieldset>
      <label className="field field--check"><input id="exp-pw" type="checkbox" checked={withPass} onChange={e => setWithPass(e.target.checked)} /><span>Sertakan password (berkas dienkripsi dengan passphrase)</span></label>
      {withPass && <div className="mgr-form">
        <label className="field"><span>Passphrase (minimal 12 karakter; makin panjang makin aman, mis. beberapa kata)</span><input id="exp-pass" className="input" type="password" autoComplete="new-password" value={pass} onChange={e => setPass(e.target.value)} /></label>
        <label className="field"><span>Ulangi passphrase</span><input id="exp-pass2" className="input" type="password" autoComplete="new-password" value={again} onChange={e => setAgain(e.target.value)} /></label>
      </div>}
      {error && <p className="is-bad" role="alert">{error}</p>}
      <div className="actions"><button type="button" id="exp-go" className="btn btn--primary" disabled={busy || mismatch} onClick={go}>Ekspor</button></div>
      {done && <p id="exp-done" className="mgr-report">{`${done.count} akun diekspor${done.withPasswords ? ' (terenkripsi, dengan password)' : ' (tanpa password)'}${done.skipped ? `; ${done.skipped} akun tanpa platform dilewati` : ''}${done.passwordsFailed ? `; PERHATIAN: ${done.passwordsFailed} password tidak bisa dibuka di PC ini dan TIDAK ikut` : ''}. Berkas: ${done.path}`}</p>}
    </section>
  );
}

export function Manager() {
  const m = ui.mgr;
  const tab = (id, text) => <button type="button" className="btn btn--sm" data-do="mgr-view" data-id={id} aria-pressed={m.view === id} id={`mgr-tab-${id}`}>{text}</button>;
  return (
    <dialog id="manager" className="modal manager" aria-labelledby="mgr-title" onCancel={cancelManager} onClose={managerClosed}>
      {m.open && <div className="mgr">
        <div className="modal__head mgr-head-bar">
          <h2 id="mgr-title">Kelola akun</h2>
          <div className="mgr-tabs" role="group" aria-label="Bagian">{tab('list', 'Daftar')}{tab('create', 'Buat banyak akun')}{tab('import', 'Impor')}{tab('export', 'Ekspor')}</div>
          <button type="button" className="ibtn ibtn--flat ibtn--sm" data-do="mgr-close" aria-label="Tutup" onClick={closeManager}><Icon name="close" /></button>
        </div>
        <div className="mgr-body">
          {m.view === 'list' && <ListView />}{m.view === 'create' && <CreateView />}{m.view === 'import' && <ImportView />}{m.view === 'export' && <ExportView />}
        </div>
      </div>}
    </dialog>
  );
}
