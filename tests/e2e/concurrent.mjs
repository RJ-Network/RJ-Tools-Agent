// Shared control through MCP in the real app: several clients, many panels, bulk commands, Stop, collisions.
// Fake accounts, local pages, temporary data dir (its own pipe name, so a running app is not touched).
// usage: node tests/e2e/concurrent.mjs <rj-tools.exe built with --features e2e> <rj-mcp.exe>
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import http from 'node:http'; import readline from 'node:readline';

const [exe, mcpExe] = process.argv.slice(2);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rj-conc-'));
const data = path.join(dir, 'data'), downloads = path.join(dir, 'dl'), chosen = path.join(dir, 'unduh');

const page = `<!doctype html><meta charset="utf-8"><title>uji</title><body>
<button id="send">Kirim</button> <input id="box" aria-label="Pesan"> <a id="get" href="/berkas" download="hasil.txt">Unduh hasil</a>
<input type="password" aria-label="Sandi" value="RAHASIA-PALSU-123"><input type="hidden" value="TOKEN-PALSU-999"><p>halo dari panel</p>
<script>window.clicks = []; document.addEventListener('click', e => e.target.tagName === 'BUTTON' && clicks.push(e.target.textContent)); window.ready = true;</script>`;
const server = http.createServer((q, r) => {
  if (q.url === '/berkas') { r.setHeader('content-type', 'application/octet-stream'); r.setHeader('content-disposition', 'attachment; filename="hasil.txt"'); return r.end('ISI-HASIL'); }
  r.setHeader('content-type', 'text/html');
  if (q.url === '/captcha') return r.end('<!doctype html><iframe src="/recaptcha-box" width="300" height="80"></iframe><script>window.ready=true</script>');
  if (q.url === '/dua') return r.end('<!doctype html><button>Kirim</button><button>Kirim</button><script>window.ready=true;window.clicks=[]</script>');
  r.end(page);
});
await new Promise(ok => server.listen(0, '127.0.0.1', ok));
const base = `http://127.0.0.1:${server.address().port}/`;

let ready, next = 1; const pending = new Map(); const started = new Promise(ok => ready = ok);
const app = spawn(exe, [], { env: { ...process.env, RJTOOLS_DATA_DIR: data, RJTOOLS_DOWNLOAD_DIR: downloads } });
app.stderr.on('data', () => {});
readline.createInterface({ input: app.stdout }).on('line', l => { if (!l.startsWith('E2E ')) return; const m = JSON.parse(l.slice(4)); if (m.ready) ready(); pending.get(m.id)?.(m); });
const rpc = (op, extra = {}) => new Promise((ok, no) => { const id = next++; const t = setTimeout(() => no(new Error('rpc timeout ' + op)), 60000); pending.set(id, m => { clearTimeout(t); 'error' in m ? no(new Error(m.error)) : ok(m.ok); }); app.stdin.write(JSON.stringify({ id, op, ...extra }) + '\n'); });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const ev = (target, expr) => rpc('eval', { target, expr });
const invoke = (c, a = {}) => ev('shell', `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)})`);
// A panel stays with the agent that used it last (gate KEEP, 30 s); each rj-mcp is its own agent, also with the same
// --agent. The user's Stop all ends that, so a check that hands a panel to another client does this first.
const release = async () => { await invoke('stop_agents', { account: null }); await invoke('resume_agents', { account: null }); };
const until = async (fn, what, ms = 30000) => { const t = Date.now(); while (Date.now() - t < ms) { try { if (await fn()) return; } catch {} await sleep(100); } throw new Error('timeout ' + what); };

const clients = [];
function client(agent) {
  const child = spawn(mcpExe, ['--agent', agent, '--data-dir', data]);
  const waiting = new Map(); let id = 1;
  readline.createInterface({ input: child.stdout }).on('line', l => { const m = JSON.parse(l); waiting.get(m.id)?.(m); });
  const ask = (method, params) => new Promise((ok, no) => { const n = id++; const t = setTimeout(() => no(new Error('mcp timeout ' + params?.name)), 90000); waiting.set(n, m => { clearTimeout(t); ok(m); }); child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: n, method, params }) + '\n'); });
  const call = async (name, args = {}) => { const m = await ask('tools/call', { name, arguments: args }); return { error: Boolean(m.result.isError), text: m.result.content.map(c => c.text ?? '').join('\n'), image: m.result.content.find(c => c.type === 'image') }; };
  const made = { child, ask, call, close: () => child.stdin.end() };
  clients.push(made);
  return made;
}
const ok = async (c, name, args) => { const r = await c.call(name, args); assert.ok(!r.error, `${name} ${r.text.slice(0, 300)}`); return r; };
const element = (text, name) => JSON.parse(text).elements.find(e => e.name === name)?.element;
const log = () => fs.readFileSync(path.join(data, 'agent-log.jsonl'), 'utf8').trim().split('\n').map(JSON.parse);
/** The report of a bulk command: counts and one entry per panel. */
function report(r) {
  const [head, ...lines] = r.text.split('\n');
  const m = /^batch \w+: (\d+) ok, (\d+) gagal, (\d+) dilewati, dari (\d+)/.exec(head);
  assert.ok(m, r.text.slice(0, 400));
  const panels = new Map(lines.map(l => /^(ok|gagal|dilewati) (\S+) "[^"]*"(?:: (.*))?$/.exec(l)).filter(Boolean).map(x => [x[2], { status: x[1], note: x[3] ?? '' }]));
  const retry = JSON.parse(/panels=(\[.*\])$/m.exec(r.text)?.[1] ?? '[]');
  assert.equal(panels.size, Number(m[4]), 'every requested panel has its own line');
  assert.deepEqual([...retry].sort(), [...panels].filter(([, p]) => p.status !== 'ok').map(([id]) => id).sort(), 'retry lists exactly what is not ok');
  return { ok: Number(m[1]), failed: Number(m[2]), skipped: Number(m[3]), total: Number(m[4]), panels, retry };
}

let passed = 0, failed = 0;
const check = async (name, fn) => {
  try { const note = await fn(); passed++; console.log('PASS  ' + name + (note ? ' -- ' + note : '')); }
  catch (e) { failed++; console.log('FAIL  ' + name + '\n      ' + String(e.message).split('\n').slice(0, 6).join(' ').slice(0, 700)); }
};

try {
  await started;
  await until(() => ev('shell', '!!window.__TAURI_INTERNALS__ && /tersimpan/.test(document.getElementById("counts").textContent)'), 'shell');
  const all = [];
  for (let i = 0; i < 14; i++) all.push(await invoke('add_account', { site: 'generic', label: `uji${String(i + 1).padStart(2, '0')}`, address: base, domains: '' }));
  const a = client('openbot'), b = client('openbot'), c = client('lain');
  for (const m of clients) await m.ask('initialize', { protocolVersion: '2025-06-18' });
  const grid = all.slice(0, 11), [p1, p2, p3, p4, p5] = grid, outside = all[12];

  await check('set_view opens every listed panel, also those below the visible rows', async () => {
    const r = await ok(a, 'set_view', { preset: '3', panels: grid, widths: [1, 1, 1] });
    assert.ok(!r.text.includes('not_opened'), r.text);
    for (const id of grid) await until(() => ev(id, 'window.ready === true'), 'page ' + id, 60000);
    await sleep(1500);
  });

  await check('three clients (two with the same name) use many panels at once without "sibuk"', async () => {
    const results = await Promise.all(grid.flatMap((panel, i) => { const m = [a, b, c][i % 3]; return [m.call('snapshot', { panel }), m.call('wait_for', { panel, text: 'halo' })]; }));
    assert.deepEqual(results.filter(r => r.error).map(r => r.text), []);
  });

  await check('a panel stays with its last agent: another session, also with the same name, is refused at once', async () => {
    for (const other of [b, c]) assert.match((await other.call('snapshot', { panel: p1 })).text, /^ditolak: sibuk/);
    await ok(a, 'snapshot', { panel: p1 });
    await release();
    await ok(b, 'snapshot', { panel: p1 }); // after Stop all the panel is free for anyone
    await release();
  });

  await check('commands of one agent on the same panel take turns, none is lost', async () => {
    const id = element((await ok(a, 'snapshot', { panel: p1 })).text, 'Kirim');
    await ev(p1, '(window.clicks = [], true)');
    const count = () => log().filter(e => e.tool === 'click' && e.account.startsWith('uji01 · ') && e.result === 'ok').length;
    const before = log().length ? count() : 0;
    const results = await Promise.all(Array.from({ length: 15 }, () => a.call('click', { panel: p1, element: id })));
    assert.deepEqual(results.filter(r => r.error).map(r => r.text), []);
    assert.equal(await ev(p1, 'window.clicks.length'), 15);
    assert.equal(count() - before, 15);
  });

  await check('calls of one client about one panel run in the order they were sent', async () => {
    const box = element((await ok(a, 'snapshot', { panel: p2 })).text, 'Pesan');
    for (let round = 0; round < 3; round++) {
      await Promise.all(['satu', 'dua', 'tiga', 'empat', `akhir${round}`].map(text => ok(a, 'type', { panel: p2, element: box, text })));
      assert.equal(await ev(p2, 'document.getElementById("box").value'), `akhir${round}`);
    }
  });

  await check('another client\'s snapshot does not make an element id point somewhere else', async () => {
    const mine = element((await ok(a, 'snapshot', { panel: p3 })).text, 'Kirim');
    await ev(p3, '(window.clicks = [], document.body.insertAdjacentHTML("afterbegin", "<button>Hapus semua</button>"), true)');
    await release();
    const theirs = (await ok(b, 'snapshot', { panel: p3 })).text;
    assert.equal(element(theirs, 'Kirim'), mine);
    assert.notEqual(element(theirs, 'Hapus semua'), mine);
    await release();
    await ok(a, 'click', { panel: p3, element: mine });
    assert.deepEqual(await ev(p3, 'window.clicks'), ['Kirim']);
    await release();
    await ok(b, 'navigate', { panel: p3, url: base + 'baru' });
    const fresh = element((await ok(b, 'snapshot', { panel: p3 })).text, 'Kirim');
    assert.notEqual(fresh, mine, 'a number is never used twice for one panel');
    await release();
    assert.match((await a.call('click', { panel: p3, element: mine })).text, /sudah tidak berlaku/);
  });

  await check('bulk click, type, press and navigate reach all 11 panels, also those off screen', async () => {
    for (const id of grid) await ev(id, '(window.clicks = [], window.keys = 0, document.addEventListener("keydown", () => keys++), true)');
    const click = report(await a.call('batch', { tool: 'click', panels: grid, target: 'Kirim' }));
    const type = report(await a.call('batch', { tool: 'type', panels: grid, target: 'Pesan', text: 'massal' }));
    const press = report(await a.call('batch', { tool: 'press', panels: grid, key: 'End' }));
    assert.deepEqual([click.ok, type.ok, press.ok], [11, 11, 11]);
    await sleep(300);
    for (const id of grid) assert.deepEqual(await ev(id, '[clicks.filter(t => t === "Kirim").length, document.getElementById("box").value, keys > 0]'), [1, 'massal', true], id);
    const nav = report(await a.call('batch', { tool: 'navigate', panels: grid, url: base + 'lagi', snapshot: true, find: 'halo' }));
    assert.equal(nav.ok, 11);
    assert.ok([...nav.panels.values()].every(p => p.note.includes('halo dari panel')));
  });

  await check('screenshot of a panel off screen works and does not move it into view', async () => {
    const shots = await Promise.all(grid.slice(8).map(panel => a.call('screenshot', { panel })));
    assert.deepEqual(shots.filter(s => s.error || !s.image).map(s => s.text), []);
    const info = await rpc('info', { target: grid[10] });
    assert.ok(info.rect[0] < -10000, JSON.stringify(info.rect));
  });

  await check('bulk reading never carries secret values, with or without find', async () => {
    for (const args of [{ tool: 'snapshot', all: true }, { tool: 'snapshot', all: true, find: 'Sandi' }, { tool: 'snapshot', all: true, find: 'PALSU' }, { tool: 'media_info', all: true }]) {
      const r = await a.call('batch', args);
      assert.ok(!/RAHASIA-PALSU|TOKEN-PALSU/.test(r.text), JSON.stringify(args));
      assert.equal(report(r).total, 14);
    }
  });

  await check('selection by category and by all; closed accounts are named as not done', async () => {
    const category = JSON.parse((await ok(a, 'add_category', { name: 'Kerja' })).text).category;
    for (const panel of [p1, p2, outside]) await ok(a, 'set_category', { panel, category });
    const r = report(await a.call('batch', { tool: 'wait_for', in_category: 'Kerja', text: 'halo', timeout_ms: 3000 }));
    assert.deepEqual([r.total, r.ok, r.skipped], [3, 2, 1]);
    assert.equal(r.panels.get(outside).note, 'panel_tertutup');
    const every = report(await a.call('batch', { tool: 'panel_action', all: true, action: 'reload' }));
    assert.deepEqual([every.total, every.ok, every.skipped], [14, 11, 3]);
    await sleep(1500);
  });

  await check('a partly failing bulk command names each cause, and only those can be repeated', async () => {
    await ok(a, 'navigate', { panel: p2, url: base + 'captcha' });
    await ok(a, 'navigate', { panel: p3, url: base + 'dua' });
    await ok(a, 'sleep_panel', { panel: p4 });
    await invoke('stop_agents', { account: p5 });
    const panels = [p1, p2, p3, p4, p5, outside, 'tidak-ada'];
    const r = report(await a.call('batch', { tool: 'click', panels, target: 'Kirim' }));
    // A sleeping panel is woken for the agent's command, so p4 is clicked too.
    assert.deepEqual([r.ok, r.failed, r.skipped, r.total], [2, 1, 4, 7]);
    assert.equal(r.panels.get(p2).note, 'perlu_user');
    assert.match(r.panels.get(p3).note, /2 elemen/);
    assert.equal(r.panels.get(p4).status, 'ok', r.panels.get(p4).note);
    assert.equal(r.panels.get(p5).note, 'dihentikan');
    assert.equal(r.panels.get(outside).note, 'panel_tertutup');
    assert.equal(r.panels.get('tidak-ada').note, 'panel_tak_dikenal');
    assert.deepEqual(await ev(p3, 'window.clicks'), []);
    await invoke('resume_agents', { account: p5 });
    // The verification is the user's: no agent command gets the panel out of it.
    assert.match((await a.call('navigate', { panel: p2, url: base })).text, /^ditolak: perlu_user/);
    await ev(p2, `(location.href = ${JSON.stringify(base)}, true)`);
    await sleep(800);
    const again = report(await a.call('batch', { tool: 'click', panels: [p2, p4, p5], target: 'Kirim' }));
    assert.deepEqual([again.ok, again.total], [3, 3], JSON.stringify([...again.panels]));
    await ok(a, 'navigate', { panel: p3, url: base });
  });

  await check('what must stay one at a time is not available in bulk, and nothing runs', async () => {
    const before = log().length;
    for (const tool of ['delete_account', 'logout_account', 'delete_category', 'add_account', 'upload_file', 'close_panel']) {
      const r = await a.call('batch', { tool, all: true });
      assert.ok(r.error && r.text.startsWith('tidak ada yang dijalankan'), tool + ' ' + r.text);
    }
    assert.equal(log().length, before);
  });

  await check('every panel of a bulk action has its own log entries', async () => {
    const before = log().length;
    report(await a.call('batch', { tool: 'press', panels: grid, key: 'Tab' }));
    const added = log().slice(before).filter(e => e.tool === 'press');
    assert.equal(added.filter(e => e.result === 'mulai').length, 11);
    assert.equal(added.filter(e => e.result === 'ok').length, 11);
    assert.equal(new Set(added.map(e => e.account)).size, 11);
  });

  await check('Stop all in the middle of a bulk command ends every panel of it', async () => {
    await release();
    const t0 = Date.now();
    const running = [a.call('batch', { tool: 'wait_for', panels: grid, text: 'tidak akan ada', timeout_ms: 30000 }), b.call('batch', { tool: 'wait_for', panels: grid, text: 'juga tidak', timeout_ms: 30000 })];
    await sleep(1200);
    await invoke('stop_agents', { account: null });
    await invoke('resume_agents', { account: null }); // resumed at once: what waited must not run after all
    const results = await Promise.all(running);
    for (const r of results) assert.deepEqual([report(r).skipped, report(r).ok], [11, 0], r.text);
    assert.ok(Date.now() - t0 < 6000, 'took ' + (Date.now() - t0));
    return `${Date.now() - t0} ms`;
  });

  await check('Stop of one panel in the middle of a bulk command ends only that panel', async () => {
    await release(); // the commands Stop all ended keep their panels for a and b
    const running = a.call('batch', { tool: 'wait_for', panels: [p1, p2, p3], text: 'tidak akan ada', timeout_ms: 4000 });
    await sleep(1000);
    await invoke('stop_agents', { account: p2 });
    const r = report(await running);
    assert.ok(r.panels.get(p2).note.startsWith('dihentikan'), r.panels.get(p2).note);
    assert.deepEqual([r.panels.get(p1).status, r.panels.get(p3).status], ['gagal', 'gagal']);
    assert.match(r.panels.get(p1).note, /waktu habis/);
    await invoke('resume_agents', { account: p2 });
  });

  await check('a bulk download saves one file per panel, each under its own name', async () => {
    fs.mkdirSync(chosen, { recursive: true });
    const r = report(await a.call('batch', { tool: 'download', panels: [p1, p4, p5], target: 'Unduh hasil', folder: chosen }));
    assert.equal(r.ok, 3, JSON.stringify([...r.panels]));
    const files = fs.readdirSync(chosen);
    assert.equal(files.length, 3, files.join());
    assert.ok(files.every(f => fs.readFileSync(path.join(chosen, f), 'utf8') === 'ISI-HASIL'));
  });

  await check('closing and deleting stay refused while the panel is in use; its agent\'s own read waits its turn', async () => {
    const waiting = a.call('wait_for', { panel: p1, text: 'tidak akan ada', timeout_ms: 3000 });
    await sleep(500);
    assert.match((await b.call('close_panel', { panel: p1 })).text, /^ditolak: sibuk/);
    // Logout and delete are never an agent's: refused whether or not the panel is in use.
    for (const tool of ['delete_account', 'logout_account']) assert.match((await b.call(tool, { panel: p1 })).text, /hanya_user|hanya oleh user/, tool);
    const t0 = Date.now();
    await ok(a, 'snapshot', { panel: p1 });
    assert.ok(Date.now() - t0 > 1500, 'waited ' + (Date.now() - t0));
    await waiting;
  });

  await check('calls still in progress are answered after the client closes its input', async () => {
    await release();
    const d = client('tutup');
    await d.ask('initialize', { protocolVersion: '2025-06-18' });
    const running = d.call('wait_for', { panel: p1, text: 'tidak akan ada', timeout_ms: 1500 });
    d.close();
    assert.match((await running).text, /"found":false/);
  });
} catch (e) { failed++; console.log('ERR ' + e.stack); }
finally {
  console.log(`passed=${passed} failed=${failed}`);
  clients.forEach(m => m.child.kill());
  try { await rpc('quit'); } catch {}
  await sleep(1500); app.kill(); server.close();
  process.exit(failed ? 1 : 0);
}
