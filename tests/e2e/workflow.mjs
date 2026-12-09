// Workflow in the real app: a graph runs in a panel against a local page and a scripted provider (Teks AI and
// Agent), every page action goes through the gate as "workflow", a failed run resumes without repeating
// finished nodes, and Stop semua ends a long wait at once.
// usage: node tests/e2e/workflow.mjs <rj-tools.exe built with --features e2e> <rj-mcp.exe>
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import http from 'node:http'; import readline from 'node:readline';

const [exe, mcpExe] = process.argv.slice(2);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rj-wf-'));
const data = path.join(dir, 'data');
const downloads = path.join(dir, 'dl');
const upload = path.join(dir, 'kaos.txt');
fs.writeFileSync(upload, 'gambar kaos');

// The page: one file field, a Buat button that shows the result and a download link a moment later.
const page = `<!doctype html><meta charset="utf-8"><title>uji workflow</title><body style="margin:20px">
<input type="file" id="f" aria-label="Gambar"> <button id="buat" style="width:120px;height:30px">Buat</button><div id="out"></div>
<script>document.getElementById('buat').onclick = () => setTimeout(() => { document.getElementById('out').innerHTML = '<p>Hasil siap</p><a href="/hasil.txt" download="hasil.txt">Unduh hasil</a>'; }, 300); window.ready = true;</script>`;
// A busy page: 350 buttons and 120 pictures before the one file field; picking a file adds a picture and a
// fresh download link at the bottom, below an old one at the top.
const busy = `<!doctype html><meta charset="utf-8"><title>sibuk</title><body>
<a href="/lama.txt" download="lama.txt">Unduh lama</a>${'<button>x</button>'.repeat(350)}${'<img alt="g">'.repeat(120)}
<input type="file" id="f" aria-label="Gambar"><div id="out"></div>
<script>document.getElementById('f').onchange = () => setTimeout(() => { document.getElementById('out').innerHTML = '<img alt="baru"><a href="/hasil.txt" download="hasil.txt">Unduh hasil</a>'; }, 500); window.ready = true;</script>`;
const site = http.createServer((q, r) => {
  if (q.url === '/lama.txt') { r.writeHead(200, { 'content-type': 'text/plain', 'content-disposition': 'attachment; filename="lama.txt"' }); return r.end('isi lama'); }
  if (q.url === '/sibuk') { r.setHeader('content-type', 'text/html'); return r.end(busy); }
  if (q.url === '/hasil.txt') { r.writeHead(200, { 'content-type': 'text/plain', 'content-disposition': 'attachment; filename="hasil.txt"' }); return r.end('isi hasil'); }
  r.setHeader('content-type', 'text/html'); r.end(page);
});
await new Promise(ok => site.listen(0, '127.0.0.1', ok));
const base = `http://127.0.0.1:${site.address().port}/`;

// The provider: plain text when no tools are offered (Teks AI); with tools (Agent): snapshot, click Buat, answer.
const seen = [];
const llm = http.createServer((q, r) => {
  let raw = '';
  q.on('data', c => { raw += c; });
  q.on('end', () => {
    const body = JSON.parse(raw || '{}');
    seen.push(body);
    const send = message => { r.writeHead(200, { 'content-type': 'application/json' }); r.end(JSON.stringify({ choices: [{ index: 0, message: { role: 'assistant', ...message } }] })); };
    const call = (name, args) => send({ content: null, tool_calls: [{ id: 'c' + seen.length, type: 'function', function: { name, arguments: JSON.stringify(args) } }] });
    // "lambat": the reply comes after 20 s, longer than any Stop may take.
    if (JSON.stringify(body.messages).includes('lambat')) return setTimeout(() => send({ content: 'terlambat' }), 20000);
    if (!body.tools) return send({ content: 'Buat gambar kaos merah.' });
    const messages = body.messages;
    const panel = messages.find(m => m.role === 'user').content.match(/panel "([^"]+)"/)[1];
    const tools = messages.filter(m => m.role === 'tool');
    if (tools.length === 0) return call('snapshot', { panel });
    if (tools.length === 1) {
      const snapshot = JSON.parse(tools[0].content.split('\n').slice(1, -1).join('\n'));
      const button = snapshot.elements.find(e => e.tag === 'button' && e.name === 'Buat');
      return button ? call('click', { panel, element: button.element }) : send({ content: 'Tombol Buat tidak terlihat.' });
    }
    send({ content: 'Sudah diklik.' });
  });
});
await new Promise(ok => llm.listen(0, '127.0.0.1', ok));

let ready, next = 1; const pending = new Map(); const started = new Promise(ok => ready = ok);
const app = spawn(exe, [], { env: { ...process.env, RJTOOLS_DATA_DIR: data, RJTOOLS_DOWNLOAD_DIR: downloads } });
app.stderr.on('data', () => {});
readline.createInterface({ input: app.stdout }).on('line', l => { if (!l.startsWith('E2E ')) return; const m = JSON.parse(l.slice(4)); if (m.ready) ready(); pending.get(m.id)?.(m); });
const rpc = (op, extra = {}) => new Promise((ok, no) => { const id = next++; const t = setTimeout(() => no(new Error('rpc timeout ' + op)), 60000); pending.set(id, m => { clearTimeout(t); 'error' in m ? no(new Error(m.error)) : ok(m.ok); }); app.stdin.write(JSON.stringify({ id, op, ...extra }) + '\n'); });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const ev = (target, expr) => rpc('eval', { target, expr });
const invoke = async (c, a = {}) => {
  const r = await ev('shell', `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)}).then(v => ({ ok: v ?? null }), e => ({ error: String(e) }))`);
  if ('error' in r) throw new Error(`${c}: ${r.error}`);
  return r.ok;
};
const state = () => invoke('get_state');
const until = async (fn, what, ms = 30000) => { const t = Date.now(); while (Date.now() - t < ms) { try { if (await fn()) return; } catch {} await sleep(150); } throw new Error('timeout ' + what); };
const task = async id => (await state()).tasks.find(t => t.id === id);
const ended = id => until(async () => ['selesai', 'gagal'].includes((await task(id))?.status), 'task ' + id + ' ends', 60000);

let passed = 0, failed = 0;
const check = async (name, fn) => {
  try { await fn(); passed++; console.log('PASS  ' + name); }
  catch (e) { failed++; console.log('FAIL  ' + name + '\n      ' + String(e.message).slice(0, 700)); }
};

const mcp = spawn(mcpExe, ['--agent', 'uji', '--data-dir', data]);
const waiting = new Map(); let mid = 1;
readline.createInterface({ input: mcp.stdout }).on('line', l => { const m = JSON.parse(l); waiting.get(m.id)?.(m); });
const ask = (method, params) => new Promise(ok => { const n = mid++; waiting.set(n, ok); mcp.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: n, method, params }) + '\n'); });

const node = (id, kind, config = {}, y = 0) => ({ id, kind, x: 0, y, config });
const wire = (from, fromPort, to, toPort) => ({ from, fromPort, to, toPort });

try {
  await started;
  await until(() => ev('shell', '!!window.__TAURI_INTERNALS__ && !!document.querySelector(".pagehead")'), 'shell');
  await invoke('set_agent_settings', { provider: 'openai', baseUrl: `http://127.0.0.1:${llm.address().port}/v1`, model: 'model-uji', maxSteps: 10, apiKey: 'sk-uji', clearKey: false });
  const p = await invoke('add_account', { site: 'generic', label: 'pabrik', address: base, domains: '' });
  await ask('initialize', { protocolVersion: '2025-06-18' });
  await ask('tools/call', { name: 'set_view', arguments: { preset: '1', panels: [p], widths: [1] } });
  await until(() => ev(p, 'window.ready === true'), 'page', 60000);
  await invoke('add_material', { name: 'Kaos', kind: 'file', value: upload });
  await invoke('add_material', { name: 'Arah', kind: 'teks', value: 'Tulis prompt untuk kaos.' });
  const materials = (await state()).materials;
  const file = materials.find(m => m.name === 'Kaos').id, brief = materials.find(m => m.name === 'Arah').id;

  const graph = waitText => ({
    nodes: [
      node('a', 'akun', {}, 0), node('f', 'bahan', { bahan: file }, 1), node('u', 'unggah', {}, 2), node('b', 'bahan', { bahan: brief }, 3),
      node('t', 'teks_ai', {}, 4), node('g', 'agent', {}, 5), node('h', 'tunggu_hasil', { tunggu: 'teks', teks: waitText, batas: 10 }, 6), node('d', 'unduh', {}, 7),
    ],
    edges: [
      wire('a', 'panel', 'u', 'panel'), wire('f', 'file', 'u', 'file'), wire('u', 'panel', 'g', 'panel'), wire('b', 'teks', 't', 'instruksi'),
      wire('t', 'teks', 'g', 'instruksi'), wire('g', 'panel', 'h', 'panel'), wire('h', 'panel', 'd', 'panel'),
    ],
  });
  const wf = await invoke('add_workflow', { name: 'Video kaos' });

  await check('a draft saves with its problems per node, and a broken one cannot run', async () => {
    const issues = await invoke('save_workflow', { id: wf, name: 'Video kaos', nodes: [node('u', 'unggah')], edges: [] });
    assert.ok(issues.u?.some(i => i.code === 'port_wajib'), JSON.stringify(issues));
    const before = (await state()).tasks.length;
    await assert.rejects(invoke('run_workflow', { id: wf, accounts: [p] }), /Workflow belum siap/);
    assert.equal((await state()).tasks.length, before, 'no task is recorded for a graph that cannot run');
  });

  await check('the graph runs in the panel: upload, Teks AI, agent, wait, download', async () => {
    assert.deepEqual(await invoke('save_workflow', { id: wf, name: 'Video kaos', ...graph('Hasil siap') }), {});
    const id = await invoke('run_workflow', { id: wf, accounts: [p] });
    await ended(id);
    const t = await task(id);
    assert.equal(t.status, 'selesai', t.result);
    assert.equal(t.title, 'Workflow: Video kaos');
    assert.equal(await ev(p, `document.getElementById('f').files[0]?.name`), 'kaos.txt');
    const log = t.progress.accounts[p];
    assert.equal(log.finished, true);
    assert.equal(log.outputs.t.teks, 'Buat gambar kaos merah.');
    assert.ok(fs.existsSync(log.outputs.d.file), log.outputs.d.file);
    assert.equal(fs.readFileSync(log.outputs.d.file, 'utf8'), 'isi hasil');
    const plain = seen.filter(b => !b.tools);
    assert.equal(plain.length, 1, 'Teks AI asked once, with no tools');
    assert.ok(plain[0].messages.some(m => String(m.content).includes('Tulis prompt untuk kaos.')));
    const tooled = seen.filter(b => b.tools);
    assert.ok(tooled[0].messages.some(m => String(m.content).includes('Buat gambar kaos merah.')), 'the agent got the Teks AI text');
    const entries = await invoke('get_agent_log');
    for (const tool of ['upload_file', 'click', 'wait_for', 'download']) assert.ok(entries.some(e => e.agent === 'workflow' && e.tool === tool), tool);
  });

  await check('a failed run resumes at the failed node without repeating paid or done nodes', async () => {
    await invoke('save_workflow', { id: wf, name: 'Video kaos', ...graph('Kata yang tidak pernah ada') });
    await ev(p, `location.reload()`);
    await until(() => ev(p, 'window.ready === true'), 'page again', 60000);
    const id = await invoke('run_workflow', { id: wf, accounts: [p] });
    await ended(id);
    let t = await task(id);
    assert.equal(t.status, 'gagal');
    assert.match(t.result, /Tunggu hasil/);
    assert.equal(t.progress.accounts[p].failed.node, 'h');
    const asked = seen.length;
    const uploads = (await invoke('get_agent_log')).filter(e => e.tool === 'upload_file' && e.result === 'ok').length;
    await invoke('save_workflow', { id: wf, name: 'Video kaos', ...graph('Hasil siap') });
    await invoke('retry_task', { id });
    await ended(id);
    t = await task(id);
    assert.equal(t.status, 'selesai', t.result);
    assert.equal(seen.length, asked, 'neither Teks AI nor the agent asked again');
    assert.equal((await invoke('get_agent_log')).filter(e => e.tool === 'upload_file' && e.result === 'ok').length, uploads, 'no second upload');
  });

  await check('Stop semua ends a long wait at once, and the panel is free again', async () => {
    const slow = await invoke('add_workflow', { name: 'Lambat' });
    await invoke('save_workflow', { id: slow, name: 'Lambat', nodes: [node('a', 'akun'), node('w', 'tunggu', { detik: 600 }, 1)], edges: [wire('a', 'panel', 'w', 'panel')] });
    const id = await invoke('run_workflow', { id: slow, accounts: [p] });
    await until(async () => (await task(id))?.progress?.accounts[p]?.current === 'w', 'waiting');
    assert.equal((await state()).accounts.find(a => a.id === p).agent.busy, 'workflow', 'the panel shows who holds it');
    const at = Date.now();
    await invoke('stop_agents', {});
    await ended(id);
    assert.ok(Date.now() - at < 5000, 'stopped in seconds');
    assert.match((await task(id)).result, /Dihentikan/);
    await invoke('resume_agents', {});
    assert.equal((await state()).accounts.find(a => a.id === p).agent.busy, null);
  });

  await check('deleting a running task ends its run once, with one notice', async () => {
    const gone = await invoke('add_workflow', { name: 'Dihapus' });
    await invoke('save_workflow', { id: gone, name: 'Dihapus', nodes: [node('a', 'akun'), node('w', 'tunggu', { detik: 600 }, 1), node('x', 'tunggu', { detik: 600 }, 2)],
      edges: [wire('a', 'panel', 'w', 'panel'), wire('w', 'panel', 'x', 'panel')] });
    const id = await invoke('run_workflow', { id: gone, accounts: [p] });
    await until(async () => (await task(id))?.progress?.accounts[p]?.current === 'w', 'waiting');
    await invoke('delete_task', { id });
    await until(async () => (await state()).accounts.find(a => a.id === p).agent.busy === null, 'the panel is free again', 5000);
    await sleep(500);
    const notices = (await state()).notices;
    assert.equal(notices.filter(n => n.includes('Dihapus')).length, 1, JSON.stringify(notices));
    assert.ok(!notices.some(n => n.includes('tidak tersimpan')), JSON.stringify(notices));
    await invoke('delete_workflow', { id: gone });
  });

  await check('Stop on the panel ends a model call that is still waiting for the provider', async () => {
    await invoke('add_material', { name: 'Lambat', kind: 'teks', value: 'Jawab lambat.' });
    const late = (await state()).materials.find(m => m.name === 'Lambat').id;
    const ai = await invoke('add_workflow', { name: 'AI lambat' });
    await invoke('save_workflow', { id: ai, name: 'AI lambat', nodes: [node('a', 'akun'), node('b', 'bahan', { bahan: late }, 1), node('t', 'teks_ai', {}, 2), node('g', 'agent', {}, 3)],
      edges: [wire('b', 'teks', 't', 'instruksi'), wire('a', 'panel', 'g', 'panel'), wire('t', 'teks', 'g', 'instruksi')] });
    const id = await invoke('run_workflow', { id: ai, accounts: [p] });
    await until(async () => (await task(id))?.progress?.accounts[p]?.current === 't', 'asking the model');
    await sleep(500);
    const at = Date.now();
    await invoke('stop_agents', { account: p });
    await ended(id);
    assert.ok(Date.now() - at < 5000, 'stopped in seconds, not after the reply');
    assert.match((await task(id)).result, /Dihentikan/);
    await invoke('resume_agents', { account: p });
    await invoke('delete_workflow', { id: ai });
  });

  await check('on a busy page the file field, new media and the newest download past the snapshot limits are found', async () => {
    await ev(p, `location.href = ${JSON.stringify(base + 'sibuk')}`);
    await sleep(500);
    await until(() => ev(p, 'window.ready === true && location.pathname === "/sibuk"'), 'busy page', 60000);
    const big = await invoke('add_workflow', { name: 'Sibuk' });
    await invoke('save_workflow', { id: big, name: 'Sibuk', nodes: [node('a', 'akun'), node('f', 'bahan', { bahan: file }, 1), node('u', 'unggah', {}, 2), node('h', 'tunggu_hasil', { tunggu: 'media', batas: 15 }, 3), node('d', 'unduh', {}, 4)],
      edges: [wire('a', 'panel', 'u', 'panel'), wire('f', 'file', 'u', 'file'), wire('u', 'panel', 'h', 'panel'), wire('h', 'panel', 'd', 'panel')] });
    const id = await invoke('run_workflow', { id: big, accounts: [p] });
    await ended(id);
    const t = await task(id);
    assert.equal(t.status, 'selesai', t.result);
    assert.equal(fs.readFileSync(t.progress.accounts[p].outputs.d.file, 'utf8'), 'isi hasil');
  });

  await check('a workflow in use keeps its Bahan; deleting it frees the Bahan', async () => {
    await assert.rejects(invoke('delete_material', { id: brief }), /workflow/);
    await invoke('delete_workflow', { id: wf });
    await invoke('delete_material', { id: brief });
  });
} finally {
  console.log(`\n${passed} lulus, ${failed} gagal`);
  mcp.kill(); app.kill(); site.close(); llm.close();
  process.exitCode = failed ? 1 : 0;
}
