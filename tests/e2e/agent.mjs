// The built-in agent in the real app, against a scripted OpenAI-compatible provider on 127.0.0.1 (fake-llm.mjs):
// the key stays out of the shell and the log, a chat runs a tool and answers, Stop semua stops it, the Tugas queue
// is worked by "bawaan" only while a key is set, and a plain-http address off this PC is refused.
// usage: node tests/e2e/agent.mjs <rj-tools.exe built with --features e2e> [rj-mcp.exe, unused]
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import readline from 'node:readline';
import { startFake } from './fake-llm.mjs';

const [exe] = process.argv.slice(2);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rj-agent-'));
const KEY = 'sk-uji-123';
const fake = await startFake();

let ready, next = 1; const pending = new Map(); const started = new Promise(ok => ready = ok);
const app = spawn(exe, [], { env: { ...process.env, RJTOOLS_DATA_DIR: path.join(dir, 'data'), RJTOOLS_DOWNLOAD_DIR: path.join(dir, 'dl') } });
app.stderr.on('data', () => {});
readline.createInterface({ input: app.stdout }).on('line', l => { if (!l.startsWith('E2E ')) return; const m = JSON.parse(l.slice(4)); if (m.ready) ready(); pending.get(m.id)?.(m); });
const rpc = (op, extra = {}) => new Promise((ok, no) => { const id = next++; const t = setTimeout(() => no(new Error('rpc timeout ' + op)), 60000); pending.set(id, m => { clearTimeout(t); 'error' in m ? no(new Error(m.error)) : ok(m.ok); }); app.stdin.write(JSON.stringify({ id, op, ...extra }) + '\n'); });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const ev = expr => rpc('eval', { target: 'shell', expr });
// Errors come back as text, so a refusal can be asserted on.
const invoke = (c, a = {}) => ev(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)}).then(v => ({ ok: v ?? null }), e => ({ error: String(e) }))`);
const must = async (c, a) => { const r = await invoke(c, a); if ('error' in r) throw new Error(`${c}: ${r.error}`); return r.ok; };
const state = () => must('get_state');
const until = async (fn, what, ms = 30000) => { const t = Date.now(); while (Date.now() - t < ms) { try { if (await fn()) return; } catch {} await sleep(150); } throw new Error('timeout ' + what); };
const settings = over => ({ provider: 'openai', baseUrl: `http://127.0.0.1:${fake.port}/v1`, model: 'model-uji', maxSteps: 40, apiKey: null, clearKey: false, ...over });
const idle = () => until(async () => !(await state()).builtin.running, 'agent idle');

let passed = 0, failed = 0;
const check = async (name, fn) => {
  try { await fn(); passed++; console.log('PASS  ' + name); }
  catch (e) { failed++; console.log('FAIL  ' + name + '\n      ' + String(e.message).slice(0, 700)); }
};

try {
  await started;
  await until(() => ev('!!window.__TAURI_INTERNALS__ && !!document.querySelector(".pagehead")'), 'shell');

  await check('key tidak pernah muncul di get_state', async () => {
    await must('set_agent_settings', settings({ apiKey: KEY }));
    const s = await state();
    assert.equal(JSON.stringify(s).includes(KEY), false);
    assert.equal(s.agentSettings.keySet, true);
    assert.equal(s.agentSettings.provider, 'openai');
  });

  await check('obrolan menjalankan list_panels lalu menjawab', async () => {
    const before = fake.seen.length;
    await must('chat_send', { text: 'Daftar panel' });
    await until(async () => (await state()).builtin.chat.at(-1)?.text === 'Ada 1 panel.', 'jawaban agent');
    await idle();
    const chat = (await state()).builtin.chat;
    assert.deepEqual(chat.map(l => l.kind), ['user', 'step', 'agent']);
    assert.equal(chat[1].text, 'list_panels');
    const log = await must('get_agent_log');
    assert.ok(log.some(e => e.agent === 'bawaan' && e.tool === 'list_panels'), JSON.stringify(log.slice(-3)));
    const second = fake.seen[before + 1].body;
    assert.ok(second.messages.some(m => m.role === 'tool' && m.content.includes('<data_halaman tak_tepercaya>')), JSON.stringify(second.messages.at(-1)));
  });

  await check('Bearer dikirim ke penyedia, tidak ke log', async () => {
    assert.ok(fake.seen.length && fake.seen.every(r => r.headers.authorization === `Bearer ${KEY}`));
    assert.equal(JSON.stringify(await must('get_agent_log')).includes('sk-uji'), false);
  });

  await check('Stop semua agent menghentikan jalan', async () => {
    await must('chat_clear');
    await must('chat_send', { text: 'Kerjakan lambat' });
    await until(async () => (await state()).builtin.chat.some(l => l.kind === 'step'), 'langkah pertama', 15000);
    await must('stop_agents', { account: null });
    const logged = (await must('get_agent_log')).length;
    await until(async () => (await state()).builtin.chat.at(-1)?.kind === 'end', 'baris akhir', 15000);
    await idle();
    assert.equal((await state()).builtin.chat.at(-1).text, 'Dihentikan.');
    assert.equal((await must('get_agent_log')).length, logged);
    await must('resume_agents', { account: null });
  });

  await check('tugas antre dikerjakan bawaan', async () => {
    await must('add_task', { title: 'Cek panel', account: null, run: null });
    await until(async () => (await state()).tasks.some(t => t.title === 'Cek panel' && t.status === 'selesai'), 'tugas selesai', 15000);
    const task = (await state()).tasks.find(t => t.title === 'Cek panel');
    assert.equal(task.agent, 'bawaan');
    assert.match(task.result, /Panel dicek/);
    await idle();
  });

  await check('Stop semua saat tugas berjalan: tugas gagal "Dihentikan.", tidak macet', async () => {
    await must('add_task', { title: 'Cek lambat', account: null, run: null });
    await until(async () => (await state()).tasks.some(t => t.title === 'Cek lambat' && t.status === 'dikerjakan'), 'tugas diambil', 15000);
    await until(async () => (await state()).builtin.chat.at(-1)?.kind === 'step', 'langkah tugas', 15000);
    await must('stop_agents', { account: null });
    await until(async () => (await state()).tasks.find(t => t.title === 'Cek lambat').status !== 'dikerjakan', 'tugas dilepas', 15000);
    const task = (await state()).tasks.find(t => t.title === 'Cek lambat');
    assert.deepEqual([task.status, task.result], ['gagal', 'Dihentikan.']);
    await idle();
    await must('resume_agents', { account: null });
  });

  await check('key lama tidak dibawa ke penyedia atau alamat baru', async () => {
    const r = await invoke('set_agent_settings', settings({ baseUrl: `http://localhost:${fake.port}/v1` }));
    assert.match(r.error ?? '', /isi API key/);
    assert.equal((await state()).agentSettings.baseUrl, `http://127.0.0.1:${fake.port}/v1`);
  });

  await check('tugas tidak diambil tanpa key', async () => {
    await must('set_agent_settings', settings({ clearKey: true }));
    assert.equal((await state()).agentSettings.keySet, false);
    await must('add_task', { title: 'Tanpa key', account: null, run: null });
    await sleep(8000);
    assert.equal((await state()).tasks.find(t => t.title === 'Tanpa key').status, 'antre');
  });

  await check('alamat http ke luar ditolak', async () => {
    const r = await invoke('set_agent_settings', settings({ baseUrl: 'http://contoh.com/v1' }));
    assert.match(r.error ?? '', /https:\/\//);
  });
} catch (e) { failed++; console.log('FAIL  setup\n      ' + e.message); }
finally {
  await rpc('quit').catch(() => {});
  fake.close();
  console.log(`${passed} passed, ${failed} failed`);
  setTimeout(() => process.exit(failed ? 1 : 0), 1500);
}
