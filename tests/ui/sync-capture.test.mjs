import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

// The capture script in a minimal page: dialogs can be opened and closed, events are fired by hand.
const source = fs.readFileSync(new URL('../../app/src/sync_capture.js', import.meta.url), 'utf8');

function page() {
  const handlers = {};
  const sent = [];
  const msgs = [];
  let now = 1000;
  const scroller = { scrollLeft: 0, scrollTop: 0 };
  const open = new Set();
  const dialog = name => ({ name, getAttribute: () => null, checkVisibility: () => open.has(name), contains: n => n.inside === name });
  const dialogs = { side: dialog('side'), other: dialog('other') };
  const ctx = {
    rjShared: { captcha: () => false, textual: () => false, secret: () => false, CLICKABLE: 'button' },
    rjMirrorSend: m => { const msg = JSON.parse(m); sent.push(msg.kind); msgs.push(msg); },
    addEventListener: (type, fn) => { (handlers[type] ||= []).push(fn); },
    document: { querySelectorAll: () => Object.values(dialogs), scrollingElement: scroller },
    innerWidth: 1000,
    innerHeight: 500,
    location: { origin: 'http://a.test', pathname: '/' },
    performance: { now: () => now },
    Element: class {},
    setTimeout: (fn, ms) => setTimeout(fn, ms),
  };
  ctx.window = ctx;
  ctx.top = ctx;
  ctx.globalThis = ctx;
  vm.runInNewContext(source, ctx);
  const fire = (type, target, over = {}) => {
    const e = { isTrusted: true, ctrlKey: false, altKey: false, metaKey: false, shiftKey: false, button: 0, target, composedPath: () => [target], ...over };
    for (const fn of handlers[type] || []) fn(e);
  };
  // One press; `during` runs between mousedown and mouseup, as the page's own handler would.
  const press = (target, during = () => {}, over = {}) => { fire('mousedown', target, over); during(); fire('mouseup', target, over); };
  return { sent, msgs, open, press, fire, scroller, doc: ctx.document, advance: (t, ms) => { for (let i = 0; i < ms; i += 10) { now += 10; t.mock.timers.tick(10); } } };
}

// Mock timers run a timer set inside a tick only on a later tick: advance in small steps.
const wait = (t, ms) => { for (let i = 0; i < ms; i += 10) t.mock.timers.tick(10); };

test('a press beside an open dialog that closes it is sent as Escape', () => {
  const p = page();
  p.open.add('side');
  p.press({ inside: null }, () => p.open.delete('side'));
  assert.deepEqual(p.sent, ['down', 'escape']);
});

test('a dialog that closes a moment after the press (as on muse.ai) is sent as Escape too', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const p = page();
  p.open.add('side');
  p.press({ inside: null });
  wait(t, 150);
  p.open.delete('side');
  wait(t, 50);
  assert.deepEqual(p.sent, ['down', 'escape']);
  wait(t, 1000);
  assert.deepEqual(p.sent, ['down', 'escape']); // once only
});

test('no Escape when nothing closed in time, the press was inside the dialog, or no dialog was open', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const p = page();
  p.open.add('side');
  p.press({ inside: null }); // a dialog that stays open on an outside press
  wait(t, 1000);
  p.open.delete('side'); // closed much later, by something else
  wait(t, 1000);
  p.open.add('side');
  p.press({ inside: 'side' }, () => p.open.delete('side')); // closed from inside, e.g. its own button
  p.press({ inside: null }); // nothing open
  wait(t, 1000);
  assert.deepEqual(p.sent, ['down', 'down', 'down']);
});

test('only plain, trusted left presses count', () => {
  const p = page();
  p.open.add('side');
  p.press({ inside: null }, () => p.open.delete('side'), { isTrusted: false });
  p.open.add('side');
  p.press({ inside: null }, () => p.open.delete('side'), { button: 2 });
  p.open.add('side');
  p.press({ inside: null }, () => p.open.delete('side'), { ctrlKey: true });
  assert.deepEqual(p.sent, []);
});

// A fast wheel stream (touchpad, smooth wheel): the page is handed only some of its wheel events, but every scroll it makes is reported.
const dy = p => p.msgs.filter(m => m.kind === 'wheel').reduce((sum, m) => sum + m.dy, 0);

test('a wheel the page saw only in part is brought up to what the page really scrolled', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const p = page();
  p.fire('wheel', p.doc, { deltaY: 5, deltaX: 0, deltaMode: 0, clientX: 100, clientY: 250, composedPath: () => [] }); // the only one the page saw
  for (let y = 20; y <= 200; y += 20) { p.advance(t, 20); p.scroller.scrollTop = y; p.fire('scroll', p.doc); } // but it scrolled 200
  p.advance(t, 1000);
  assert.equal(dy(p), 200);
  assert.deepEqual([p.msgs[0].fx, p.msgs[0].fy], [0.1, 0.5]);
});

test('a wheel that scrolls nothing is still sent as the page saw it, and a scroll with no wheel is not', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const p = page();
  p.fire('wheel', p.doc, { deltaY: 120, deltaX: 0, deltaMode: 0, clientX: 10, clientY: 10, composedPath: () => [] });
  p.advance(t, 1000);
  assert.equal(dy(p), 120);
  p.scroller.scrollTop = 500; p.fire('scroll', p.doc); // the page's own scroll, long after the wheel
  p.fire('scroll', p.doc, { isTrusted: false });
  p.advance(t, 1000);
  assert.equal(dy(p), 120);
});

test('a page that keeps scrolling by itself after a wheel (a reply being written) does not keep the gesture alive', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const p = page();
  p.fire('wheel', p.doc, { deltaY: 100, deltaX: 0, deltaMode: 0, clientX: 10, clientY: 10, composedPath: () => [] });
  for (let y = 100; y <= 5000; y += 100) { p.advance(t, 100); p.scroller.scrollTop = y; p.fire('scroll', p.doc); } // 5 s of the page's own scrolling
  const until = p.msgs.filter(m => m.kind === 'wheel').length;
  assert.ok(dy(p) <= 900, `sent ${dy(p)}`);
  p.advance(t, 1000);
  assert.equal(p.msgs.filter(m => m.kind === 'wheel').length, until);
});

test('Space on a native button is sent once, as the click it makes, and elsewhere as the key', () => {
  const p = page();
  const space = { key: ' ', code: 'Space', keyCode: 32 };
  p.fire('keydown', { matches: () => true }, space);
  assert.deepEqual(p.sent, []);
  p.fire('keydown', { matches: () => false }, space);
  assert.deepEqual(p.sent, ['key']);
});

test('a second wheel gesture after a pause is sent again from zero', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const p = page();
  const go = y => { p.fire('wheel', p.doc, { deltaY: 50, deltaX: 0, deltaMode: 0, clientX: 10, clientY: 10, composedPath: () => [] }); p.advance(t, 20); p.scroller.scrollTop = y; p.fire('scroll', p.doc); p.advance(t, 1000); };
  go(50);
  go(100);
  assert.equal(dy(p), 100);
});
