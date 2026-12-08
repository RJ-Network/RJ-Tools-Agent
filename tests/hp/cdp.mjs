// Usage: node cdp.mjs <port> "<js body>" [page]  -> runs the body (async, may `return`) in a WebView on the phone
// and prints the result as JSON. Without [page] it is the app's own page; with it, the first page whose
// address contains that text (a panel). `node cdp.mjs <port> list` prints every page's address.
const [port, body, page] = process.argv.slice(2);
const list = await (await fetch(`http://localhost:${port}/json`)).json();
if (body === 'list') {
  console.log(JSON.stringify(list.map(t => t.url)));
  process.exit(0);
}
const target = list.find(t => (page ? t.url.includes(page) : t.url.includes('tauri.localhost')));
if (!target) {
  console.log(JSON.stringify({ error: `no page ${page || 'tauri.localhost'}` }));
  process.exit(0);
}
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise(r => ws.addEventListener('open', r));
ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: `(async () => { ${body} })()`, awaitPromise: true, returnByValue: true, userGesture: true } }));
ws.addEventListener('message', m => {
  const d = JSON.parse(m.data);
  if (d.id === 1) {
    console.log(JSON.stringify(d.result.result.value ?? d.result.exceptionDetails?.exception?.description ?? null));
    ws.close();
  }
});
