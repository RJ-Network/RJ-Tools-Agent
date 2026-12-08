// Test page server: separate process on 127.0.0.1, so the app under test owns no listener.
const http = require('http'), fs = require('fs'), path = require('path');
const dir = path.join(__dirname, 'pages');
const slowHits = {};
let brokenHits = 0, onceHits = 0, abandoned = 0;
const flakyHits = {};
const cookieSeen = {}; // the Cookie header each /lampiran name last arrived with
http.createServer((q, r) => {
  const url = new URL(q.url, 'http://x');
  if (url.pathname === '/lambat') {
    // Same URL, different speed per request: the 1st download finishes long before the 2nd.
    const key = url.search, hit = (slowHits[key] = (slowHits[key] || 0) + 1);
    r.writeHead(200, { 'content-type': 'application/octet-stream', 'content-disposition': 'attachment; filename="lambat.bin"', 'cache-control': 'no-store' });
    r.write('awal-'.repeat(2000));
    return setTimeout(() => r.end('akhir-' + hit), hit === 1 ? 2000 : 9000);
  }
  if (url.pathname === '/putus') {
    // The connection breaks halfway: every time (the engine retries on its own, then gives up), or with
    // ?sekali only the first time (the engine's retry gets the whole file).
    const hit = url.search ? ++onceHits : ++brokenHits;
    r.writeHead(200, { 'content-type': 'application/octet-stream', 'content-disposition': 'attachment; filename="putus.bin"', 'content-length': '100000', 'cache-control': 'no-store' });
    r.write(Buffer.alloc(50000, 'a'));
    return url.search && hit > 1 ? r.end(Buffer.alloc(50000, 'b')) : setTimeout(() => q.socket.destroy(), 1000);
  }
  if (url.pathname === '/putus-hits') return r.end(String(brokenHits));
  if (url.pathname === '/goyah') {
    // A flaky link with one plan per key k. p lists what each request does in turn: b<ms> breaks after ms,
    // f<ms> sends the rest after ms (later requests: f1500). Each request fills with its own letter (a, b, ...).
    const key = url.searchParams.get('k'), hit = (flakyHits[key] = (flakyHits[key] || 0) + 1);
    const step = (url.searchParams.get('p') || '').split(',')[hit - 1] || 'f1500', letter = String.fromCharCode(96 + hit);
    r.writeHead(200, { 'content-type': 'application/octet-stream', 'content-disposition': 'attachment; filename="goyah.bin"', 'content-length': '100000', 'cache-control': 'no-store' });
    r.write(Buffer.alloc(50000, letter));
    return setTimeout(() => (step[0] === 'b' ? q.socket.destroy() : r.end(Buffer.alloc(50000, letter))), Number(step.slice(1)));
  }
  if (url.pathname === '/lama') {
    // Healthy but slow (12 s). Counts transfers the client broke off before the end.
    r.writeHead(200, { 'content-type': 'application/octet-stream', 'content-disposition': 'attachment; filename="lama.bin"', 'content-length': '100000', 'cache-control': 'no-store' });
    r.write(Buffer.alloc(50000, 'y'));
    const timer = setTimeout(() => r.end(Buffer.alloc(50000, 'z')), 12000);
    return q.socket.once('close', () => { if (!r.writableEnded) { clearTimeout(timer); abandoned++; } });
  }
  if (url.pathname === '/lama-putus') return r.end(String(abandoned));
  if (url.pathname === '/pindah') {
    // An open redirect: wherever ?ke says. A download through it must not carry this site's cookies there.
    r.writeHead(302, { location: url.searchParams.get('ke'), 'cache-control': 'no-store' });
    return r.end();
  }
  if (url.pathname === '/cookie-lampiran') return r.end(cookieSeen[url.searchParams.get('n')] ?? 'tidak pernah diminta');
  if (url.pathname === '/lampiran') {
    cookieSeen[url.searchParams.get('n')] = q.headers.cookie || '';
    // A small attachment under the name in ?n, as sent: the phone test checks how the app cleans it.
    r.writeHead(200, { 'content-type': 'application/octet-stream', 'content-disposition': `attachment; filename="${url.searchParams.get('n')}"`, 'cache-control': 'no-store' });
    return r.end('isi lampiran');
  }
  const name = path.basename(new URL(q.url, 'http://x').pathname) || 'panel.html';
  fs.readFile(path.join(dir, name), (e, d) => {
    if (e) { r.writeHead(404); return r.end(); }
    r.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' });
    r.end(d);
  });
}).listen(Number(process.argv[2] || 8791), '127.0.0.1');
