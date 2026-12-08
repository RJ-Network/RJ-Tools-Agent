// Tugas (Antrean) and Bahan in the real app: the user queues tasks, two MCP agents take them in order and report back;
// the user keeps texts and files ready, an agent reads them; a schedule queues a task by the clock.
// Temporary data dir (its own pipe name, so a running app is not touched).
// usage: node tests/e2e/tasks.mjs <rj-tools.exe built with --features e2e> <rj-mcp.exe>
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import readline from 'node:readline';

const [exe, mcpExe] = process.argv.slice(2);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rj-task-'));
const data = path.join(dir, 'data');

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

let passed = 0, failed = 0;
const check = async (name, fn) => {
  try { await fn(); passed++; console.log('PASS  ' + name); }
  catch (e) { failed++; console.log('FAIL  ' + name + '\n      ' + String(e.message).slice(0, 700)); }
};

/** One MCP adapter per agent name, as two separate agent programs would run it. */
function agent(name) {
  const mcp = spawn(mcpExe, ['--agent', name, '--data-dir', data]);
  const waiting = new Map(); let mid = 1;
  readline.createInterface({ input: mcp.stdout }).on('line', l => { const m = JSON.parse(l); waiting.get(m.id)?.(m); });
  const ask = (method, params) => new Promise(ok => { const n = mid++; waiting.set(n, ok); mcp.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: n, method, params }) + '\n'); });
  const call = async (tool, args = {}) => { const m = await ask('tools/call', { name: tool, arguments: args }); return { error: Boolean(m.result.isError), text: m.result.content.map(c => c.text ?? '').join('\n') }; };
  return { ask, call, end: () => mcp.stdin.end() };
}
const one = agent('satu'), two = agent('dua');

try {
  await started;
  await until(() => ev('shell', '!!window.__TAURI_INTERNALS__ && /tersimpan/.test(document.getElementById("counts").textContent)'), 'shell');
  await one.ask('initialize', { protocolVersion: '2025-06-18' });
  await two.ask('initialize', { protocolVersion: '2025-06-18' });
  let first, second;

  await check('the user queues tasks; an empty title is refused', async () => {
    await invoke('add_task', { title: 'Cek pesan baru', account: null, run: null });
    await invoke('add_task', { title: 'Rangkum komentar', account: null, run: null });
    await assert.rejects(invoke('add_task', { title: '   ', account: null }));
    const tasks = (await state()).tasks;
    assert.deepEqual(tasks.map(t => [t.title, t.status]), [['Cek pesan baru', 'antre'], ['Rangkum komentar', 'antre']]);
    [first, second] = tasks.map(t => t.id);
  });

  await check('two agents take the oldest tasks in turn, then the queue is empty', async () => {
    assert.ok((await one.call('take_task')).text.includes('Cek pesan baru'));
    assert.ok((await two.call('take_task')).text.includes('Rangkum komentar'));
    assert.ok(/"task":\s*null/.test((await one.call('take_task')).text));
    const tasks = (await state()).tasks;
    assert.deepEqual(tasks.map(t => [t.status, t.agent]), [['dikerjakan', 'satu'], ['dikerjakan', 'dua']]);
  });

  await check('an agent cannot report on a task another agent took', async () => {
    assert.ok((await two.call('finish_task', { task: first, ok: true })).error);
    assert.equal((await state()).tasks[0].status, 'dikerjakan');
  });

  await check('reports land in the queue; a failed task is shown in Perlu Anda', async () => {
    assert.ok(!(await one.call('finish_task', { task: first, ok: true, result: '3 pesan baru' })).error);
    assert.ok(!(await two.call('finish_task', { task: second, ok: false, result: 'Halaman tidak terbuka' })).error);
    const tasks = (await state()).tasks;
    assert.deepEqual(tasks.map(t => [t.status, t.result]), [['selesai', '3 pesan baru'], ['gagal', 'Halaman tidak terbuka']]);
    await ev('shell', 'document.querySelector(\'[data-do="needs"]\').click()');
    await until(() => ev('shell', '/Rangkum komentar/.test(document.getElementById("needs-user").textContent)'), 'failed task in Perlu Anda');
  });

  await check('the user retries a failed task and deletes a finished one', async () => {
    await invoke('retry_task', { id: second });
    await invoke('delete_task', { id: first });
    const tasks = (await state()).tasks;
    assert.deepEqual(tasks.map(t => [t.id, t.status, t.agent]), [[second, 'antre', null]]);
  });

  await check('Bahan: a text and a file are kept; an agent lists them and reads one', async () => {
    const file = path.join(dir, 'logo.png'); fs.writeFileSync(file, 'x');
    await invoke('add_material', { name: 'Salam', kind: 'teks', value: 'Halo, terima kasih.' });
    await invoke('add_material', { name: 'Logo', kind: 'file', value: file });
    await assert.rejects(invoke('add_material', { name: 'Hilang', kind: 'file', value: path.join(dir, 'tidak-ada.png') }));
    const [text, logo] = (await state()).materials;
    assert.equal(text.detail, '19 karakter', 'the state carries the size, not the text');
    assert.equal(logo.detail, file);
    const list = await one.call('list_materials');
    assert.ok(list.text.includes('Salam') && !list.text.includes('terima kasih'), 'the list has names only');
    assert.ok((await one.call('get_material', { material: text.id })).text.includes('Halo, terima kasih.'));
    assert.ok((await one.call('get_material', { material: logo.id })).text.includes('logo.png'));
    await invoke('delete_material', { id: text.id });
    assert.equal((await state()).materials.length, 1);
  });

  await check('Jadwal: a task scheduled for this minute is queued once by the app clock', async () => {
    const now = new Date(), time = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
    await assert.rejects(invoke('add_schedule', { kind: 'tugas', target: 'x', accounts: [], time: 'pagi', repeat: 'harian', day: 0, every: 0 }));
    await invoke('add_schedule', { kind: 'tugas', target: 'Laporan harian', accounts: [], time, repeat: 'harian', day: 0, every: 0 });
    await until(async () => (await state()).tasks.some(t => t.title === 'Laporan harian'), 'scheduled task queued', 45000);
    const s = await state();
    assert.ok(s.schedules[0].lastRun, 'marked as run today');
    await sleep(25000); // one more tick of the clock thread
    assert.equal((await state()).tasks.filter(t => t.title === 'Laporan harian').length, 1, 'once a day');
    await invoke('delete_schedule', { id: s.schedules[0].id });
  });
} finally {
  console.log(`passed=${passed} failed=${failed}`);
  one.end(); two.end();
  await rpc('quit').catch(() => {});
  await sleep(1500);
  app.kill();
  process.exitCode = failed ? 1 : 0;
}
