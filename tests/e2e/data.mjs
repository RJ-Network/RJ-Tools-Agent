// Data in the real app: a table on a panel's page is kept by name, read again, and exported as CSV.
// Fake accounts, a local page, temporary data dir (its own pipe name, so a running app is not touched).
// usage: node tests/e2e/data.mjs <rj-tools.exe built with --features e2e> <rj-mcp.exe>
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import http from 'node:http'; import readline from 'node:readline';

const [exe, mcpExe] = process.argv.slice(2);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rj-data-'));
const data = path.join(dir, 'data'), downloads = path.join(dir, 'dl');

const pages = {
  '/a': `<table><tr><th>Produk</th><th>Harga</th></tr><tr><td>Kopi, susu</td><td>=1+1</td></tr></table>
<table><tr><td>kedua</td></tr></table><script>window.ready = true</script>`,
  '/b': `<p>tanpa tabel</p><script>window.ready = true</script>`,
};
const server = http.createServer((q, r) => { r.setHeader('content-type', 'text/html; charset=utf-8'); r.end(`<!doctype html><meta charset="utf-8"><body>${pages[q.url] ?? ''}`); });
await new Promise(ok => server.listen(0, '127.0.0.1', ok));
const base = `http://127.0.0.1:${server.address().port}`;

let ready, next = 1; const pending = new Map(); const started = new Promise(ok => ready = ok);
const app = spawn(exe, [], { env: { ...process.env, RJTOOLS_DATA_DIR: data, RJTOOLS_DOWNLOAD_DIR: downloads } });
app.stderr.on('data', () => {});
readline.createInterface({ input: app.stdout }).on('line', l => { if (!l.startsWith('E2E ')) return; const m = JSON.parse(l.slice(4)); if (m.ready) ready(); pending.get(m.id)?.(m); });
const rpc = (op, extra = {}) => new Promise((ok, no) => { const id = next++; const t = setTimeout(() => no(new Error('rpc timeout ' + op)), 60000); pending.set(id, m => { clearTimeout(t); 'error' in m ? no(new Error(m.error)) : ok(m.ok); }); app.stdin.write(JSON.stringify({ id, op, ...extra }) + '\n'); });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const ev = (target, expr) => rpc('eval', { target, expr });
const invoke = (c, a = {}) => ev('shell', `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)})`);
const state = () => invoke('get_state');
const until = async (fn, what, ms = 30000) => { const t = Date.now(); while (Date.now() - t < ms) { try { if (await fn()) return; } catch {} await sleep(100); } throw new Error('timeout ' + what); };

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
  const a = await invoke('add_account', { site: 'generic', label: 'Toko A', address: `${base}/a`, domains: '' });
  const b = await invoke('add_account', { site: 'generic', label: 'Toko B', address: `${base}/b`, domains: '' });
  await ask('initialize', { protocolVersion: '2025-06-18' });
  await ask('tools/call', { name: 'set_view', arguments: { preset: '2', panels: [a, b], widths: [1, 1] } });
  for (const id of [a, b]) await until(() => ev(id, 'window.ready === true'), 'page ' + id, 60000);

  await check('a kept table is read from its page, viewed, and exported as CSV with formulas disarmed', async () => {
    assert.equal(await invoke('add_table', { name: 'Harga', account: a, index: 1 }), 2);
    const [table] = (await state()).tables;
    assert.deepEqual([table.name, table.account, table.index, table.rows], ['Harga', a, 1, 2]);
    assert.deepEqual(await invoke('get_table', { id: table.id }), [['Produk', 'Harga'], ['Kopi, susu', '=1+1']]);
    const file = await invoke('export_table', { id: table.id });
    assert.equal(path.dirname(file), downloads);
    assert.equal(fs.readFileSync(file, 'utf8'), '﻿Produk,Harga\r\n"Kopi, susu",\'=1+1\r\n');
    const listed = (await state()).downloads.find(d => d.file === file);
    assert.deepEqual([listed.account, listed.origin, listed.status], ['Data', 'Harga', 'done']);
    assert.equal(await invoke('fetch_table', { id: table.id }), 2, 'Ambil ulang reads it again');
  });

  await check('a table the page does not have gives a clear refusal and no file', async () => {
    await assert.rejects(invoke('add_table', { name: 'Kosong', account: b, index: 1 }), /Tidak ada tabel/);
    await assert.rejects(invoke('add_table', { name: 'Ketiga', account: a, index: 3 }), /hanya punya 2 tabel/);
    const kept = (await state()).tables.find(t => t.name === 'Kosong');
    await assert.rejects(invoke('export_table', { id: kept.id }), /belum pernah diambil/);
    assert.equal((await state()).downloads.filter(d => d.account === 'Data').length, 1);
    await invoke('delete_table', { id: kept.id });
    assert.ok(!(await state()).tables.some(t => t.id === kept.id));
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
