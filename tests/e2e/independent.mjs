// Agents work whatever is on screen: Agent A maximizes a panel or changes the grid, Agent B keeps clicking and
// typing in other panels, now off screen. Also measures whether a parked page runs at full speed.
// Fake accounts, local pages, temporary data dir (its own pipe name, so a running app is not touched).
// usage: node tests/e2e/independent.mjs <rj-tools.exe built with --features e2e> <rj-mcp.exe>
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import http from 'node:http'; import readline from 'node:readline';

const [exe, mcpExe] = process.argv.slice(2);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rj-mandiri-'));
const data = path.join(dir, 'data'), downloads = path.join(dir, 'dl');

const page = `<!doctype html><meta charset="utf-8"><title>uji</title><body>
<button id="send">Kirim</button> <input id="box" aria-label="Pesan"><p>halo dari panel</p>
<script>window.clicks = []; document.addEventListener('click', e => e.target.tagName === 'BUTTON' && clicks.push(e.target.textContent)); window.ready = true;</script>`;
const server = http.createServer((_, r) => { r.setHeader('content-type', 'text/html'); r.end(page); });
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
const until = async (fn, what, ms = 30000) => { const t = Date.now(); while (Date.now() - t < ms) { try { if (await fn()) return; } catch {} await sleep(100); } throw new Error('timeout ' + what); };

const clients = [];
function client(agent) {
  const child = spawn(mcpExe, ['--agent', agent, '--data-dir', data]);
  const waiting = new Map(); let id = 1;
  readline.createInterface({ input: child.stdout }).on('line', l => { const m = JSON.parse(l); waiting.get(m.id)?.(m); });
  const ask = (method, params) => new Promise((ok, no) => { const n = id++; const t = setTimeout(() => no(new Error('mcp timeout ' + params?.name)), 90000); waiting.set(n, m => { clearTimeout(t); ok(m); }); child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: n, method, params }) + '\n'); });
  const call = async (name, args = {}) => { const m = await ask('tools/call', { name, arguments: args }); return { error: Boolean(m.result.isError), text: m.result.content.map(c => c.text ?? '').join('\n') }; };
  const made = { child, ask, call };
  clients.push(made);
  return made;
}
const ok = async (c, name, args) => { const r = await c.call(name, args); assert.ok(!r.error, `${name} ${r.text.slice(0, 300)}`); return r; };
const element = (text, name) => JSON.parse(text).elements.find(e => e.name === name)?.element;
// visibilityState, setInterval(10 ms) ticks and animation frames in one second.
const SPEED = `new Promise(r => { let t = 0, f = 0; const i = setInterval(() => t++, 10); const raf = () => { f++; requestAnimationFrame(raf); }; requestAnimationFrame(raf);
  setTimeout(() => { clearInterval(i); r({ visibility: document.visibilityState, ticks: t, frames: f }); }, 1000); })`;

/** B snapshots, clicks Kirim and types into Pesan in `panel`; the page must show both. */
async function work(b, panel, text) {
  await ev(panel, '(window.clicks = [], true)');
  const shot = (await ok(b, 'snapshot', { panel })).text;
  await ok(b, 'click', { panel, element: element(shot, 'Kirim') });
  await ok(b, 'type', { panel, element: element(shot, 'Pesan'), text });
  assert.deepEqual(await ev(panel, '[window.clicks, document.getElementById("box").value]'), [['Kirim'], text]);
}

let passed = 0, failed = 0;
const check = async (name, fn) => {
  try { const note = await fn(); passed++; console.log('PASS  ' + name + (note ? ' -- ' + note : '')); }
  catch (e) { failed++; console.log('FAIL  ' + name + '\n      ' + String(e.message).split('\n').slice(0, 6).join(' ').slice(0, 700)); }
};

try {
  await started;
  await until(() => ev('shell', '!!window.__TAURI_INTERNALS__ && /tersimpan/.test(document.getElementById("counts").textContent)'), 'shell');
  const [x, y, z] = [await invoke('add_account', { site: 'generic', label: 'ujiX', address: base, domains: '' }),
    await invoke('add_account', { site: 'generic', label: 'ujiY', address: base, domains: '' }),
    await invoke('add_account', { site: 'generic', label: 'ujiZ', address: base, domains: '' })];
  const a = client('agen-a'), b = client('agen-b');
  for (const m of clients) await m.ask('initialize', { protocolVersion: '2025-06-18' });
  await ok(a, 'set_view', { preset: '3', panels: [x, y, z], widths: [1, 1, 1] });
  for (const id of [x, y, z]) await until(async () => (await ev(id, 'window.ready === true')) && (await rpc('info', { target: id })).rect[0] >= 0, 'on screen ' + id, 60000);
  const onScreen = (await rpc('info', { target: y })).rect;

  await check('B works in Y after A maximizes X: Y is off screen, parked at its own size', async () => {
    await ok(b, 'snapshot', { panel: y });
    await ok(a, 'set_view', { preset: '3', panels: [x, y, z], widths: [1, 1, 1], maximized: x });
    await until(async () => (await rpc('info', { target: y })).rect[0] < -10000, 'Y leaves the screen');
    await work(b, y, 'dari B');
    const rect = (await rpc('info', { target: y })).rect;
    assert.deepEqual(rect.slice(2).map(Math.round), [1366, 900], JSON.stringify(rect));
    return `di layar ${onScreen.map(Math.round)}, di luar ${rect.map(Math.round)}`;
  });

  await check('B keeps working in Y after A takes it out of the grid', async () => {
    await ok(b, 'snapshot', { panel: y });
    await ok(a, 'set_view', { preset: '1', panels: [x], widths: [1] });
    await sleep(1500); // the shell places what is left
    const info = await rpc('info', { target: y });
    assert.ok(info.visible !== false && info.rect[0] < -10000, 'held by B, so parked, not hidden: ' + JSON.stringify(info));
    await work(b, y, 'masih B');
  });

  let hidden;
  await check('a panel out of the grid that no agent used is hidden, and parked as soon as B uses it', async () => {
    const before = await rpc('info', { target: z });
    assert.equal(before.visible, false, JSON.stringify(before));
    hidden = await ev(z, SPEED);
    await work(b, z, 'Z juga');
    const after = await rpc('info', { target: z });
    assert.ok(after.rect[0] < -10000 && Math.round(after.rect[2]) === 1366, JSON.stringify(after.rect));
    assert.notEqual(Math.round(after.rect[0]), Math.round((await rpc('info', { target: y })).rect[0]), 'Y and Z do not share a spot');
  });

  await check('a parked page is visible to itself and runs at full speed', async () => {
    const parked = await ev(z, SPEED), shown = await ev(x, SPEED);
    const note = `tersembunyi ${JSON.stringify(hidden)}; parkir ${JSON.stringify(parked)}; di layar ${JSON.stringify(shown)}`;
    assert.equal(parked.visibility, 'visible', note);
    assert.ok(parked.ticks >= shown.ticks * 0.8 && parked.frames >= shown.frames * 0.8, note);
    return note;
  });
} catch (e) { failed++; console.log('ERR ' + e.stack); }
finally {
  console.log(`passed=${passed} failed=${failed}`);
  clients.forEach(m => m.child.kill());
  try { await rpc('quit'); } catch {}
  await sleep(1500); app.kill(); server.close();
  process.exit(failed ? 1 : 0);
}
