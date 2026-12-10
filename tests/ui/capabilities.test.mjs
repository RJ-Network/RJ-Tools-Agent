import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const file = path => readFileSync(new URL(`../../${path}`, import.meta.url), 'utf8');

test('every app command in build.rs is allowed for the shell, or the UI gets "not allowed by ACL"', () => {
  const commands = [...file('app/build.rs').match(/const COMMANDS[^=]*= &\[([\s\S]*?)\];/)[1].matchAll(/"([a-z_]+)"/g)].map(m => m[1]);
  const allowed = new Set(JSON.parse(file('app/capabilities/shell.json')).permissions);
  assert.ok(commands.length > 50);
  for (const c of commands) assert.ok(allowed.has(`allow-${c.replaceAll('_', '-')}`), `${c}: tambahkan "allow-${c.replaceAll('_', '-')}" ke app/capabilities/shell.json`);
});
