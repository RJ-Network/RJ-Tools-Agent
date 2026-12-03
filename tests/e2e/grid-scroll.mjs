// Fixed panel size + vertical scroll of the grid, in the real app (e2e build). Fake accounts, local red pages, temp data dir.
// Needs the test build: cargo build --release --features e2e -p rj-tools
// usage: node tests/e2e/grid-scroll.mjs <path to that rj-tools.exe> [label] [ONLY=regex env]
// Pictures and numbers go to tests/e2e/.run/ (ignored by git). Windows only: it takes real screenshots and sends a real mouse wheel.
import { spawn, execFileSync } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import http from 'node:http'; import readline from 'node:readline'; import url from 'node:url';
const here = path.dirname(url.fileURLToPath(import.meta.url));
const exe = process.argv[2], label = process.argv[3] ?? 'run';
const shots = path.join(here, '.run', 'grid-shots'); fs.mkdirSync(shots, { recursive: true });
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rj-gs-'));

const page = n => `<!doctype html><meta charset="utf-8"><title>p${n}</title><body style="margin:0;background:#e00000;height:6000px"><div style="position:fixed;left:12px;top:8px;font:bold 56px sans-serif;color:#fff">${n}</div><script>window.ready=true</script>`;
const server = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end(page(q.url.split('/').pop())); });
await new Promise(ok => server.listen(0, '127.0.0.1', ok));
const base = `http://127.0.0.1:${server.address().port}/p/`;

let ready, next = 1; const pending = new Map(); const started = new Promise(ok => ready = ok);
const child = spawn(exe, [], { env: { ...process.env, RJTOOLS_DATA_DIR: path.join(dir, 'data'), RJTOOLS_DOWNLOAD_DIR: path.join(dir, 'dl') } });
const exited = new Promise(ok => child.on('exit', ok));
child.stderr.on('data', () => {});
readline.createInterface({ input: child.stdout }).on('line', l => { if (!l.startsWith('E2E ')) return; const m = JSON.parse(l.slice(4)); if (m.ready) ready(); pending.get(m.id)?.(m); });
const rpc = (op, extra = {}) => new Promise((ok, no) => { const id = next++; const t = setTimeout(() => no(new Error('rpc timeout ' + op)), 60000); pending.set(id, m => { clearTimeout(t); 'error' in m ? no(new Error(m.error)) : ok(m.ok); }); child.stdin.write(JSON.stringify({ id, op, ...extra }) + '\n'); });
const sleep = ms => new Promise(r => setTimeout(r, ms));
const ev = (target, expr) => rpc('eval', { target, expr });
const shell = expr => ev('shell', expr);
const invoke = (c, a = {}) => shell(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)})`);
const until = async (fn, what, ms = 15000) => { const t = Date.now(); let last; while (Date.now() - t < ms) { try { const v = await fn(); if (v) return v; } catch (e) { last = e.message; } await sleep(120); } throw new Error('timeout: ' + what + ' ' + (last ?? '')); };
const ps = (...args) => JSON.parse(execFileSync('powershell', ['-NoProfile', '-File', path.join(here, 'grid-win.ps1'), '-ProcessId', String(child.pid), ...args.map(String)], { encoding: 'utf8' }).trim().split('\n').at(-1));

const rows = [], NL = String.fromCharCode(10);
let passed = 0, failed = 0;
const check = async (name, fn) => {
  if (process.env.ONLY && !new RegExp(process.env.ONLY).test(name)) return;
  try { const note = await fn(); passed++; console.log('PASS  ' + name + (note ? ' -- ' + note : '')); }
  catch (e) { failed++; console.log('FAIL  ' + name + NL + '      ' + String(e.message).split(NL).slice(0, 4).join(' ').slice(0, 700)); }
};
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, `${msg}: ${a} vs ${b} (±${tol})`);

const COLS = { '1': 1, '2': 2, '2x2': 2, '3': 3, 'custom:4': 4 };
const PER = { '2x2': 2 };
let pool = [];
async function layout(preset, n, size) {
  await rpc('resize', { w: size[0], h: size[1] });
  await sleep(500);
  await invoke('set_view', { view: { preset, panels: pool.slice(0, n), widths: Array(COLS[preset]).fill(1), maximized: null } });
  await shell('window.rjChanged && window.rjChanged(), true');
  await until(async () => (await shell('document.querySelectorAll("#grid .card").length')) > 0 || n === 0, 'cards');
  await shell('(document.getElementById("grid").scrollTop=0,true)');
  await sleep(300);
  await stable();
}
/** The entrance animation moves cards for a while and a panel takes about two seconds to open: wait for both. */
async function stable() {
  let last = -1, same = 0;
  await until(async () => { const sh = await shell('document.getElementById("grid").scrollHeight'); same = sh === last ? same + 1 : 0; last = sh; return same >= 4; }, 'scroll height stable', 20000);
}
/** Re-read the page until every in-view panel is open at the right place and every other one is off the window (hidden, or parked far left of it). */
async function aligned(what) {
  let bad = [], d;
  try { await until(async () => { d = await dom(); bad = await alignment(d); return bad.length === 0; }, what, 25000); }
  catch { throw new Error(what + ': ' + bad.join(' | ')); }
  return d;
}
const dom = () => shell(`(()=>{const g=document.getElementById('grid'),b=g.getBoundingClientRect(),gap=parseFloat(getComputedStyle(g).rowGap)||0;
  const cards=[...g.querySelectorAll('.card')].map(c=>{const r=c.getBoundingClientRect(),d=c.querySelector('.body').getBoundingClientRect();return{id:c.dataset.account,x:r.x,y:r.y,w:r.width,h:r.height,body:[d.x,d.y,d.width,d.height],
    inView:d.bottom>b.top+1&&d.top<b.bottom-1&&d.right>b.left+1&&d.left<b.right-1}});
  return{dpr:devicePixelRatio,gap,grid:{x:b.x,y:b.y,w:b.width,h:b.height,cw:g.clientWidth,ch:g.clientHeight,sw:g.scrollWidth,sh:g.scrollHeight,top:g.scrollTop},cards,win:[innerWidth,innerHeight]}})()`);
async function alignment(d) {
  const live = await rpc('live');
  const bad = [];
  for (const c of d.cards) {
    if (!c.inView) { if (live.includes(c.id)) { const off = await rpc('info', { target: c.id }); if (off.visible && off.rect[0] > -10000) bad.push('scrolled-out panel still on the window ' + c.id); } continue; }
    if (!live.includes(c.id)) { bad.push('in-view panel not live ' + c.id); continue; }
    const info = await rpc('info', { target: c.id });
    if (!info.visible || c.body.some((v, i) => Math.abs(v - info.rect[i]) > 2)) bad.push(`misplaced ${c.id} body=${c.body.map(Math.round)} native=${info.rect.map(Math.round)} visible=${info.visible}`);
  }
  return bad;
}
/** Red pixels of a panel page must not leak above or below the grid (toolbar/tabs, message bar). */
async function leak(d, name) {
  const s = d.dpr, g = d.grid;
  const top = `top:0,0,${Math.round(d.win[0] * s)},${Math.max(4, Math.round((g.y - 3) * s))}`;
  const bottom = `bottom:0,${Math.round((g.y + g.ch + 3) * s)},${Math.round(d.win[0] * s)},${Math.max(4, Math.round((d.win[1] - g.y - g.ch - 3) * s))}`;
  const inside = `inside:${Math.round(g.x * s)},${Math.round(g.y * s)},${Math.round(g.cw * s)},${Math.round(g.ch * s)}`;
  const r = ps('-Mode', 'shot', '-Out', path.join(shots, `${label}-${name}.png`), '-Probes', `${top};${bottom};${inside}`);
  return { top: r.counts.top[0], bottom: r.counts.bottom[0], inside: r.counts.inside[0], insideTotal: r.counts.inside[1], origin: r.origin };
}

try {
  await started;
  await until(() => shell('!!window.__TAURI_INTERNALS__ && /tersimpan/.test(document.getElementById("counts").textContent)'), 'shell');
  ps('-Mode', 'front');
  for (let i = 0; i < 30; i++) pool.push(await invoke('add_account', { site: 'generic', label: 'Akun ' + (i + 1), address: base + (i + 1), domains: '' }));
  console.log('label=' + label + ' dpr=' + (await shell('devicePixelRatio')));

  const heights = new Map(); // preset|size -> [{n,h,w}]
  const SIZES = [[1280, 820], [900, 560]];
  for (const size of SIZES) {
    for (const [preset, counts] of [['custom:4', [1, 4, 11, 30]], ['1', [11]], ['2', [11]], ['2x2', [11]], ['3', [11]]]) {
      for (const n of counts) {
        await check(`${preset} n=${n} @${size.join('x')}: card size, scroll extent, native panels placed`, async () => {
          await layout(preset, n, size);
          let d = await dom();
          // Cards are still dealt in for a moment: read again until the extent is the final one.
          const rowsWanted = Math.ceil(n / COLS[preset]), per0 = PER[preset] ?? 1;
          if (rowsWanted > per0) await until(async () => { d = await dom(); return Math.abs(d.grid.sh - (rowsWanted * d.cards[0].h + (rowsWanted - 1) * d.gap)) <= 3; }, 'scroll extent settles', 8000).catch(() => {});
          const shown = d.cards.length, first = d.cards[0];
          const per = PER[preset] ?? 1;
          const key = `${preset}|${size}`;
          heights.set(key, [...(heights.get(key) ?? []), { n, shown, h: first.h, w: first.w, ch: d.grid.ch }]);
          const rowsN = Math.ceil(shown / COLS[preset]);
          const info = { shown, cardW: Math.round(first.w), cardH: Math.round(first.h), gridClient: [d.grid.cw, d.grid.ch], scrollH: d.grid.sh, rows: rowsN };
          rows.push({ preset, n, size: size.join('x'), ...info });
          {
            assert.equal(shown, n, 'every panel is in the grid');
            near(first.h, (d.grid.ch - d.gap * (per - 1)) / per, 1.5, 'card height = one screen share');
            if (rowsN > per) near(d.grid.sh, rowsN * first.h + (rowsN - 1) * d.gap, 3, 'scroll extent');
            else assert.ok(d.grid.sh <= d.grid.ch + 1, 'nothing to scroll: ' + d.grid.sh + ' vs ' + d.grid.ch);
          }
          await sleep(1500); // let the panels open before the picture
          ps('-Mode', 'shot', '-Out', path.join(shots, `${label}-${preset.replace(':', '')}-n${n}-${size.join('x')}.png`));
          await aligned('native panels');
          return JSON.stringify(info);
        });
      }
      const list = heights.get(`${preset}|${size}`);
      if (list?.length > 1 && !process.env.ONLY) await check(`${preset} @${size.join('x')}: card size identical for ${list.map(x => x.n).join(', ')} panels`, async () => {
        const [a, ...rest] = list;
        for (const x of rest) { near(x.h - x.ch, a.h - a.ch, 1.5, `height minus grid height, n=${x.n}`); near(x.w, a.w, 1, `width n=${x.n}`); }
        return list.map(x => `${x.n}:${Math.round(x.w)}x${Math.round(x.h)}`).join(' ');
      });
      if (list?.length > 1 && label !== 'after') console.log('INFO  ' + `${preset} @${size.join('x')} sizes by panel count: ` + list.map(x => `${x.n}->${x.shown} shown ${Math.round(x.w)}x${Math.round(x.h)}`).join(' | '));
    }
  }

  {
    for (const size of SIZES) {
      await check(`scroll @${size.join('x')}: panels follow, are cut at the grid edge, toolbar and message bar stay clean`, async () => {
        await layout('custom:4', 11, size);
        let d = await dom();
        const out = {};
        out.top0 = await leak(d, `custom4-11-${size.join('x')}-scroll0`);
        assert.equal(out.top0.top + out.top0.bottom, 0, 'leak at scroll 0 ' + JSON.stringify(out.top0));
        const h = d.cards[0].h + d.gap;
        const before = await Promise.all(d.cards.filter(c => c.inView).map(async c => [c.id, (await rpc('info', { target: c.id })).rect[1]]));
        for (const frac of [0.5, 1, 1.4]) {
          await shell(`(document.getElementById('grid').scrollTop=${Math.round(h * frac)},true)`);
          await sleep(700);
          d = await dom();
          assert.ok(d.grid.top > 0, 'scrolled ' + d.grid.top);
          d = await aligned(`after scrollTop=${d.grid.top}`);
          const l = await leak(d, `custom4-11-${size.join('x')}-scroll${String(frac).replace('.', '')}`);
          assert.equal(l.top + l.bottom, 0, `panel pixels leaked outside the grid: ${JSON.stringify(l)}`);
          assert.ok(l.inside > 200, 'panel pixels visible inside the grid: ' + JSON.stringify(l));
          out['f' + frac] = { scrollTop: d.grid.top, visible: d.cards.filter(c => c.inView).length, leak: [l.top, l.bottom], inside: l.inside };
          if (frac === 0.5) {
            const moved = await Promise.all(before.map(async ([id, y0]) => [id, (await rpc('info', { target: id })).rect[1] - y0]));
            for (const [, dy] of moved) near(dy, -d.grid.top, 2, 'native panel moved with the scroll');
          }
        }
        await shell(`(document.getElementById('grid').scrollTop=999999,true)`); await sleep(700);
        d = await dom();
        near(d.grid.top, d.grid.sh - d.grid.ch, 2, 'scrolled to the end');
        d = await aligned('at the end');
        const l = await leak(d, `custom4-11-${size.join('x')}-scrollEnd`);
        assert.equal(l.top + l.bottom, 0, 'leak at the end ' + JSON.stringify(l));
        return JSON.stringify(out);
      });
    }

    for (const size of SIZES) {
      await check(`wheel @${size.join('x')}: real mouse wheel over a card header scrolls the grid; over a panel it scrolls the page`, async () => {
        await layout('custom:4', 11, size);
        await shell('(document.getElementById("grid").scrollTop=0,true)'); await sleep(400);
        let d = await dom();
        const origin = (await leak(d, 'wheel-origin')).origin, s = d.dpr;
        const head = await shell(`(()=>{const t=document.querySelector('#grid .card .title').getBoundingClientRect();return[t.x+t.width/2,t.y+t.height/2]})()`);
        const screen = ([x, y]) => [Math.round(origin[0] + x * s), Math.round(origin[1] + y * s)];
        const [hx, hy] = screen(head);
        const w1 = ps('-Mode', 'wheel', '-X', hx, '-Y', hy, '-Delta', -360);
        assert.equal(w1.ok, true, JSON.stringify(w1));
        await sleep(700);
        d = await dom();
        assert.ok(d.grid.top > 20, 'grid scrolled by the wheel over a header: top=' + d.grid.top);
        d = await aligned('panels follow the wheel');
        const page0 = await ev(d.cards.find(c => c.inView).id, 'window.scrollY');
        const gridTop = d.grid.top;
        const v = d.cards.find(c => c.inView);
        const [px, py] = screen([v.body[0] + v.body[2] / 2, Math.max(v.body[1], d.grid.y) + 30]);
        const w2 = ps('-Mode', 'wheel', '-X', px, '-Y', py, '-Delta', -360);
        assert.equal(w2.ok, true, JSON.stringify(w2));
        await sleep(700);
        const page1 = await ev(v.id, 'window.scrollY');
        d = await dom();
        assert.ok(page1 > page0, `panel page scrolled by the wheel over it: ${page0} -> ${page1}`);
        near(d.grid.top, gridTop, 1, 'grid did not move while the wheel was over a panel');
        return `grid ${0}->${gridTop}, page ${page0}->${page1}`;
      });
    }

    await check('maximize and restore keep a one-screen card; leaving a scrolled grid does not strand panels', async () => {
      const size = [1280, 820];
      await layout('custom:4', 11, size);
      await shell(`(document.getElementById('grid').scrollTop=400,true)`); await sleep(500);
      const view = (await invoke('get_state')).view;
      await invoke('set_view', { view: { ...view, maximized: pool[5] } });
      await shell('window.rjChanged && window.rjChanged(), true'); await sleep(500); await stable();
      let d = await dom();
      assert.equal(d.cards.length, 1);
      near(d.cards[0].h, d.grid.ch, 1.5, 'maximized height');
      d = await aligned('maximized');
      await invoke('set_view', { view: { ...view, maximized: null } });
      await shell('window.rjChanged && window.rjChanged(), true'); await sleep(500); await stable();
      d = await dom();
      assert.equal(d.cards.length, 11);
      d = await aligned('restored');
      return `scrollTop after restore ${d.grid.top}`;
    });

    await check('a panel added at the bottom is scrolled into view', async () => {
      await layout('custom:4', 8, [1280, 820]);
      const view = (await invoke('get_state')).view;
      await invoke('set_view', { view: { ...view, panels: pool.slice(0, 9) } });
      await shell('window.rjChanged && window.rjChanged(), true'); await sleep(500); await stable();
      const d = await dom();
      const last = d.cards.at(-1);
      assert.equal(last.id, pool[8]);
      assert.ok(last.inView, 'new card in view; scrollTop=' + d.grid.top);
      await aligned('aligned');
      return 'scrollTop=' + d.grid.top;
    });
  }

  fs.writeFileSync(path.join(here, '.run', `grid-scroll-${label}.rows.json`), JSON.stringify(rows, null, 1));
} catch (e) {
  failed++; console.log('FAIL  setup' + NL + '      ' + String(e.stack ?? e).slice(0, 800));
} finally {
  try { await rpc('quit'); } catch {}
  await Promise.race([exited, sleep(5000)]); child.kill(); server.close();
  console.log(`passed=${passed} failed=${failed}`);
  process.exit(failed ? 1 : 0);
}
