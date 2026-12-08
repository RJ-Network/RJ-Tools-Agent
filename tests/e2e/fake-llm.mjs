// An OpenAI-compatible provider on 127.0.0.1 for the built-in agent's tests: scripted answers, every request kept.
//   "lambat" in the latest user message: wait 2 s and ask for list_panels, again and again (until stopped).
//   a task prompt: answer at once. Anything else: list_panels first, then "Ada 1 panel.".
import http from 'node:http';

const reply = message => ({ choices: [{ index: 0, message: { role: 'assistant', ...message }, finish_reason: message.tool_calls ? 'tool_calls' : 'stop' }] });
const callTool = n => ({ content: null, tool_calls: [{ id: `call_${n}`, type: 'function', function: { name: 'list_panels', arguments: '{}' } }] });

export function startFake() {
  const seen = []; // { headers, body }
  let calls = 0;
  const server = http.createServer((q, r) => {
    let raw = '';
    q.on('data', c => { raw += c; });
    q.on('end', () => {
      const body = JSON.parse(raw || '{}');
      seen.push({ url: q.url, headers: q.headers, body });
      const messages = body.messages ?? [];
      const first = messages.findLast(m => m.role === 'user')?.content ?? '';
      const last = messages.at(-1);
      const send = answer => { r.writeHead(200, { 'content-type': 'application/json' }); r.end(JSON.stringify(reply(answer))); };
      if (q.url !== '/v1/chat/completions') { r.writeHead(404); return r.end('{}'); }
      if (first.includes('lambat')) return setTimeout(() => send(callTool(++calls)), 2000);
      if (first.startsWith('Tugas dari antrean Tugas:')) return send({ content: 'Panel dicek, semua baik.' });
      send(last?.role === 'tool' ? { content: 'Ada 1 panel.' } : callTool(++calls));
    });
  });
  return new Promise(ok => server.listen(0, '127.0.0.1', () => ok({ port: server.address().port, seen, close: () => server.close() })));
}
