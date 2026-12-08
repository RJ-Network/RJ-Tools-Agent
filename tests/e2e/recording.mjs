// Skrip rekaman in the real app: record real input in one panel, save it sealed, replay it in another panel.
// Fake accounts, a local page, temporary data dir (its own pipe name, so a running app is not touched).
// usage: node tests/e2e/recording.mjs <rj-tools.exe built with --features e2e> <rj-mcp.exe>
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import http from 'node:http'; import readline from 'node:readline';

const [exe, mcpExe] = process.argv.slice(2);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rj-rec-'));
const data = path.join(dir, 'data');
const TYPED = 'halo rekaman 42';

const page = `<!doctype html><meta charset="utf-8"><title>uji</title><body style="margin:20px">
<input id="box" aria-label="Pesan" style="width:200px;height:30px"> <button id="send" style="width:120px;height:30px">Kirim</button>
<script>window.clicks = []; document.addEventListener('click', e => e.target.tagName === 'BUTTON' && clicks.push(e.target.textContent)); window.ready = true;</script>`;
const server = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end(page); });
await new Promise(ok => server.listen(0, '127.0.0.1', ok));
const base = `http://127.0.0.1:${server.address().port}/`;

let ready, next = 1; const pending = new Map(); const started = new Promise(ok => ready = ok);
const app = spawn(exe, [], { env: { ...process.env, RJTOOLS_DATA_DIR: data, RJTOOLS_DOWNLOAD_DIR: path.join(dir, 'dl') } });
app.stderr.on('data', () => {});
readline.createInterface({ input: app.stdout }).on('line', l => { if (!l.startsWith('E2E ')) return; const m = JSON.parse(l.slice(4)); if (m.ready) ready(); pending.get(m.id)?.(m); });
const rpc = (op, extra = {}) => new Promise((ok, no) => { const id = next++; const t = setTimeout(() => no(new Error('rpc timeout ' + op)), 60000); pending.set(id, m => { clearTimeout(t); 'error' in m ? no(new Error(m.error)) : ok(m.ok); }); app.stdin.write(JSON.stringify({ id, op, ...extra }) + '\n'); });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const ev = (target, expr) => rpc('eval', { target, expr });
const invoke = (c, a = {}) => ev('shell', `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)})`);
const state = () => invoke('get_state');
const until = async (fn, what, ms = 30000) => { const t = Date.now(); while (Date.now() - t < ms) { try { if (await fn()) return; } catch {} await sleep(100); } throw new Error('timeout ' + what); };
const mouse = (target, type, x, y) => rpc('cdp', { target, method: 'Input.dispatchMouseEvent', params: { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', buttons: type === 'mousePressed' ? 1 : 0, clickCount: 1 } });
async function click(target, selector) {
  const [x, y] = await ev(target, `(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await mouse(target, type, x, y);
}

let passed = 0, failed = 0;
const check = async (name, fn) => {
  try { await fn(); passed++; console.log('PASS  ' + name); }
  catch (e) { failed++; console.log('FAIL  ' + name + '\n      ' + String(e.message).slice(0, 700)); }
};

const mcp = spawn(mcpExe, ['--agent', 'uji', '--data-dir', data]);
const waiting = new Map(); let mid = 1;
readline.createInterface({ input: mcp.stdout }).on('line', l => { const m = JSON.parse(l); waiting.get(m.id)?.(m); });
const ask = (method, params) => new Promise(ok => { const n = mid++; waiting.set(n, ok); mcp.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: n, method, params }) + '\n'); });

try {
  await started;
  await until(() => ev('shell', '!!window.__TAURI_INTERNALS__ && /tersimpan/.test(document.getElementById("counts").textContent)'), 'shell');
  const p1 = await invoke('add_account', { site: 'generic', label: 'rekam', address: base, domains: '' });
  const p2 = await invoke('add_account', { site: 'generic', label: 'putar', address: base, domains: '' });
  await ask('initialize', { protocolVersion: '2025-06-18' });
  await ask('tools/call', { name: 'set_view', arguments: { preset: '2', panels: [p1, p2], widths: [1, 1] } });
  for (const id of [p1, p2]) await until(() => ev(id, 'window.ready === true'), 'page ' + id, 60000);
  await sleep(1000);
  let id;

  await check('real clicks and typing in one panel are recorded as steps, hover is not', async () => {
    await invoke('record_start', { account: p1 });
    await sleep(1500); // the capture joins the page
    await click(p1, '#box');
    await rpc('cdp', { target: p1, method: 'Input.insertText', params: { text: TYPED } });
    await sleep(300);
    await click(p1, '#send');
    await until(async () => (await state()).sync.recording?.steps >= 3, 'three steps');
    assert.equal((await state()).sync.recording.account, p1);
  });

  await check('shared control cannot start while recording', async () => {
    await assert.rejects(invoke('set_sync_control', { accounts: [p1, p2], enabled: true, paused: false }));
  });

  await check('a saved recording keeps its steps sealed: the typed text is not in the state file', async () => {
    await invoke('record_stop', { name: 'Isi pesan' });
    const s = await state();
    assert.equal(s.sync.recording, null);
    assert.equal(s.recordings.length, 1);
    id = s.recordings[0].id;
    await sleep(500);
    const file = fs.readdirSync(data).filter(f => f.endsWith('.json')).map(f => fs.readFileSync(path.join(data, f), 'utf8')).join('');
    assert.ok(file.includes('Isi pesan'), 'the name is saved');
    assert.ok(!file.includes(TYPED), 'typed text must not be in plain text');
  });

  await check('playing it in another panel types the same text and clicks the same button', async () => {
    await invoke('play_recording', { id, accounts: [p2] });
    await until(() => ev(p2, `document.getElementById('box').value === ${JSON.stringify(TYPED)} && clicks.includes('Kirim')`), 'replayed in p2');
    await until(async () => (await state()).notices.some(n => n.includes('selesai') && n.includes('putar')), 'done notice');
    assert.equal(await ev(p1, 'clicks.length'), 1, 'the recorded panel is not driven again');
  });

  await check('a cancelled recording is not saved', async () => {
    await invoke('record_start', { account: p1 });
    await sleep(800);
    await click(p1, '#send');
    await invoke('record_stop', { name: null });
    assert.equal((await state()).recordings.length, 1);
  });

  await check('a recording is deleted', async () => {
    await invoke('delete_recording', { id });
    assert.equal((await state()).recordings.length, 0);
  });
} finally {
  console.log(`passed=${passed} failed=${failed}`);
  mcp.stdin.end();
  await rpc('quit').catch(() => {});
  await sleep(1500);
  app.kill();
  server.close();
  process.exitCode = failed ? 1 : 0;
}
