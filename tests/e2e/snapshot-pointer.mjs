// Snapshot and click of controls built from plain divs (TikTok Studio style): a "Show more" text, a time field,
// items of a scrolling hour list, a switch around an invisible checkbox, a checkbox named by a generated id, and
// text inside a file-picker area (must stay refused). Temporary data dir, its own pipe: a running app is not touched.
// usage: node tests/e2e/snapshot-pointer.mjs <rj-tools.exe built with --features e2e> <rj-mcp.exe>
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import http from 'node:http'; import readline from 'node:readline';
import { fileURLToPath } from 'node:url';

const [exe, mcpExe] = process.argv.slice(2);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rj-pointer-'));
const data = path.join(dir, 'data'), downloads = path.join(dir, 'dl');
const page = fs.readFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), '../pages/agent.html'));
const server = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end(page); });
await new Promise(ok => server.listen(0, '127.0.0.1', ok));
const base = `http://127.0.0.1:${server.address().port}/agent.html`;

let ready, next = 1; const pending = new Map(); const started = new Promise(ok => ready = ok);
const app = spawn(exe, [], { env: { ...process.env, RJTOOLS_DATA_DIR: data, RJTOOLS_DOWNLOAD_DIR: downloads } });
app.stderr.on('data', () => {});
readline.createInterface({ input: app.stdout }).on('line', l => { if (!l.startsWith('E2E ')) return; const m = JSON.parse(l.slice(4)); if (m.ready) ready(); pending.get(m.id)?.(m); });
const rpc = (op, extra = {}) => new Promise((ok, no) => { const id = next++; const t = setTimeout(() => no(new Error('rpc timeout ' + op)), 60000); pending.set(id, m => { clearTimeout(t); 'error' in m ? no(new Error(m.error)) : ok(m.ok); }); app.stdin.write(JSON.stringify({ id, op, ...extra }) + '\n'); });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const ev = (target, expr) => rpc('eval', { target, expr });
const invoke = (c, a = {}) => ev('shell', `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)})`);
const until = async (fn, what, ms = 30000) => { const t = Date.now(); while (Date.now() - t < ms) { try { if (await fn()) return; } catch {} await sleep(100); } throw new Error('timeout ' + what); };

const child = spawn(mcpExe, ['--agent', 'uji', '--data-dir', data]);
const waiting = new Map(); let mid = 1;
readline.createInterface({ input: child.stdout }).on('line', l => { const m = JSON.parse(l); waiting.get(m.id)?.(m); });
const ask = (method, params) => new Promise((ok, no) => { const n = mid++; const t = setTimeout(() => no(new Error('mcp timeout ' + params?.name)), 90000); waiting.set(n, m => { clearTimeout(t); ok(m); }); child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: n, method, params }) + '\n'); });
const call = async (name, args = {}) => { const m = await ask('tools/call', { name, arguments: args }); return { error: Boolean(m.result.isError), text: m.result.content.map(c => c.text ?? '').join('\n') }; };

let passed = 0, failed = 0;
const check = async (name, fn) => {
  try { await fn(); passed++; console.log('PASS  ' + name); }
  catch (e) { failed++; console.log('FAIL  ' + name + '\n      ' + String(e.message).split('\n').slice(0, 6).join(' ').slice(0, 900)); }
};

try {
  await started;
  await until(() => ev('shell', '!!window.__TAURI_INTERNALS__ && /tersimpan/.test(document.getElementById("counts").textContent)'), 'shell');
  const panel = await invoke('add_account', { site: 'generic', label: 'uji-pointer', address: base, domains: '' });
  await ask('initialize', { protocolVersion: '2025-06-18' });
  const setView = await call('set_view', { preset: '1', panels: [panel] });
  assert.ok(!setView.error, setView.text);
  await until(() => ev(panel, 'window.ready === true'), 'test page', 60000);
  const snap = async () => { const r = await call('snapshot', { panel, full: true }); assert.ok(!r.error, r.text); return JSON.parse(r.text); };
  const find = (s, name) => { const e = s.elements.find(x => x.name === name); assert.ok(e, `no element "${name}" in ${JSON.stringify(s.elements.map(x => x.name))}`); return e; };
  const click = async (s, name) => call('click', { panel, element: find(s, name).element });
  const text = id => ev(panel, `document.getElementById(${JSON.stringify(id)}).textContent`);

  await check('pointer div ("Show more") is listed and a click reaches it', async () => {
    const r = await click(await snap(), 'Tampilkan lagi');
    assert.ok(!r.error, r.text);
    await until(async () => (await text('hasillagi')) === 'lagi-terbuka', 'pointer div clicked', 5000);
  });

  await check('switch around an invisible checkbox: named by its text, on/off state, click toggles it', async () => {
    let s = await snap();
    assert.equal(find(s, 'Ungkap konten').checked, false);
    const r = await click(s, 'Ungkap konten');
    assert.ok(!r.error, r.text);
    s = await snap();
    assert.equal(find(s, 'Ungkap konten').checked, true);
  });

  await check('checkbox whose id is generated (":r78:") is named by the text next to it', async () => {
    const s = await snap();
    assert.equal(find(s, 'Izinkan komentar').checked, true);
    assert.ok(!s.elements.some(e => e.name === ':r78:'), 'generated id is not the name');
  });

  await check('time field opens, an hour outside the visible part of a scrolling list is clicked', async () => {
    let r = await click(await snap(), '03:55');
    assert.ok(!r.error, r.text);
    await until(async () => (await ev(panel, 'document.getElementById("daftarjam").style.display')) === 'block', 'list open', 5000);
    r = await click(await snap(), 'jam 16');
    assert.ok(!r.error, r.text);
    await until(async () => (await text('jamteks')) === '16:00', 'hour chosen', 5000);
  });

  await check('text inside a file-picker area is listed but its click is refused (use upload_file)', async () => {
    const r = await click(await snap(), 'Pilih video');
    assert.ok(r.error && /upload_file/.test(r.text), r.text);
  });

  await check('existing guards: real file input refused, covered button refused, secret value not read', async () => {
    const s = await snap();
    assert.match((await click(s, 'Berkas')).text, /upload_file/);
    assert.match((await click(s, 'tombol tertutup')).text, /tertutup elemen lain/);
    const raw = JSON.stringify(s);
    for (const hidden of ['CSRF-RAHASIA', 'TOKEN-DI-TAUTAN']) assert.ok(!raw.includes(hidden), `snapshot leaks ${hidden}`);
    assert.ok(s.elements.length < 300, `elements ${s.elements.length}`);
  });
} catch (e) {
  failed++; console.log('FAIL  setup\n      ' + String(e.stack ?? e).slice(0, 900));
} finally {
  child.stdin.end();
  await sleep(500); app.kill(); server.close();
  console.log(`${passed} passed, ${failed} failed`);
  process.exitCode = failed ? 1 : 0;
}
