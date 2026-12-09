import { test } from 'node:test';
import assert from 'node:assert/strict';
import { canConnect, defaultConfig, fromFlow, newNodeId, runView, savedThen, toFlow, visibleFields } from '../../app/web/src/workflow.js';

// A slice of catalog_json() (core/src/workflow/catalog.rs), same shape.
const port = (name, kind, required = false) => ({ name, label: name, kind, required });
const CATALOG = [
  { kind: 'bahan', label: 'Bahan', group: 'Masukan', action: false, inputs: [], outputs: [port('teks', 'teks'), port('file', 'file')],
    fields: [{ name: 'bahan', label: 'Bahan', kind: 'bahan', default: '', required: true, options: [], min: null, max: null, showIf: null }] },
  { kind: 'akun', label: 'Akun', group: 'Masukan', action: false, inputs: [], outputs: [port('panel', 'panel')], fields: [] },
  { kind: 'unggah', label: 'Unggah file', group: 'Aksi', action: true, inputs: [port('panel', 'panel', true), port('file', 'file', true)], outputs: [port('panel', 'panel')], fields: [] },
  { kind: 'tunggu_hasil', label: 'Tunggu hasil', group: 'Aksi', action: true, inputs: [port('panel', 'panel', true)], outputs: [port('panel', 'panel')],
    fields: [
      { name: 'tunggu', label: 'Tunggu', kind: 'pilihan', default: 'media', required: false, options: ['teks', 'media'], min: null, max: null, showIf: null },
      { name: 'teks', label: 'Teks yang ditunggu', kind: 'teks', default: '', required: true, options: [], min: null, max: null, showIf: { field: 'tunggu', value: 'teks' } },
      { name: 'batas', label: 'Batas', kind: 'angka', default: 300, required: false, options: [], min: 10, max: 1800, showIf: null },
    ] },
];
const def = kind => CATALOG.find(d => d.kind === kind);

const graph = {
  id: 'w1', name: 'Uji', updated: 0,
  nodes: [
    { id: 'a', kind: 'akun', x: 0, y: 10, config: {} },
    { id: 'f', kind: 'bahan', x: 0, y: 200, config: { bahan: 'm1' } },
    { id: 'u', kind: 'unggah', x: 280, y: 10, config: {} },
  ],
  edges: [{ from: 'a', fromPort: 'panel', to: 'u', toPort: 'panel' }],
};

test('a saved graph becomes canvas nodes and edges and comes back unchanged', () => {
  const flow = toFlow(graph);
  assert.deepEqual(flow.nodes[0], { id: 'a', type: 'wf', position: { x: 0, y: 10 }, data: { kind: 'akun', config: {} } });
  assert.deepEqual(flow.edges[0], { id: 'a.panel>u.panel', source: 'a', sourceHandle: 'panel', target: 'u', targetHandle: 'panel' });
  flow.nodes[2].position = { x: 300.4, y: 12 };
  const back = fromFlow(flow.nodes, flow.edges);
  assert.deepEqual(back.nodes[2], { id: 'u', kind: 'unggah', x: 300.4, y: 12, config: {} });
  assert.deepEqual(back.edges, graph.edges);
  assert.deepEqual(fromFlow(toFlow(graph).nodes, toFlow(graph).edges), { nodes: graph.nodes, edges: graph.edges });
});

test('a wire joins an output to an input of the same kind, one wire per input, never into its own node', () => {
  const { nodes, edges } = toFlow(graph);
  const c = (source, sourceHandle, target, targetHandle) => canConnect(CATALOG, nodes, edges, { source, sourceHandle, target, targetHandle });
  assert.equal(c('f', 'file', 'u', 'file'), true);
  assert.equal(c('f', 'teks', 'u', 'file'), false, 'teks into file');
  assert.equal(c('a', 'panel', 'u', 'panel'), false, 'the panel input already has a wire');
  assert.equal(c('u', 'panel', 'u', 'panel'), false, 'into the same node');
  assert.equal(c('f', 'nope', 'u', 'file'), false, 'unknown output');
  assert.equal(c('f', 'file', 'u', 'nope'), false, 'unknown input');
  assert.equal(c('f', 'file', 'gone', 'file'), false, 'unknown node');
  assert.equal(canConnect(CATALOG, nodes, [], { source: 'a', sourceHandle: 'panel', target: 'u', targetHandle: 'panel' }), true);
});

test('a field with showIf shows only while the other field has that value (or its default does)', () => {
  const names = config => visibleFields(def('tunggu_hasil'), config).map(f => f.name);
  assert.deepEqual(names({}), ['tunggu', 'batas']);
  assert.deepEqual(names({ tunggu: 'teks' }), ['tunggu', 'teks', 'batas']);
  assert.deepEqual(names({ tunggu: 'media' }), ['tunggu', 'batas']);
  assert.deepEqual(visibleFields(undefined, {}), []);
});

test('a new node starts from the catalog defaults and a fresh id', () => {
  assert.deepEqual(defaultConfig(def('tunggu_hasil')), { tunggu: 'media', teks: '', batas: 300 });
  assert.deepEqual(defaultConfig(def('akun')), {});
  assert.match(newNodeId([]), /^n[0-9a-f]{8}$/);
  assert.ok(!['n1', 'n3', 'akun'].includes(newNodeId([{ id: 'n1' }, { id: 'n3' }, { id: 'akun' }])));
});

test('the latest run of this workflow marks running, done and failed nodes', () => {
  const run = (id, target, created, accounts, status = 'dikerjakan') => ({ id, created, status, run: { kind: 'workflow', target, accounts: Object.keys(accounts) }, progress: { accounts } });
  const log = (done, current = null, failed = null) => ({ done, outputs: {}, items: null, current, failed, finished: false });
  const tasks = [
    run('t1', 'w1', 1, { p: log([['a', null]], null, { node: 'u', item: null, message: 'lama' }) }, 'gagal'),
    run('t9', 'w2', 9, { p: log([], 'x') }),
    { id: 't5', created: 5, status: 'antre', title: 'agent' },
    run('t3', 'w1', 3, { p: log([['a', null], ['f', null]], 'u'), q: log([['a', null]], null, { node: 'f', item: 2, message: 'File hilang' }) }),
  ];
  const v = runView(tasks, 'w1');
  assert.equal(v.task.id, 't3');
  assert.deepEqual(v.nodes, { a: 'done', f: 'failed', u: 'running' });
  assert.equal(v.messages.f, 'File hilang (butir 3)');
  assert.equal(runView(tasks, 'w3'), null);
  assert.equal(runView([], 'w1'), null);
});

test('a new node never takes the id of a deleted one, so a resumed run cannot count it as done', () => {
  const nodes = [{ id: 'n1' }, { id: 'n2' }];
  const first = newNodeId(nodes);
  const afterDelete = newNodeId([{ id: 'n1' }]);
  assert.notEqual(afterDelete, 'n2');
  assert.notEqual(first, afterDelete);
  assert.ok(!['n1', 'n2'].includes(first));
});

test('Jalankan and Lanjutkan save unsaved edits first and run only a graph without problems', async () => {
  const calls = [];
  const save = problems => async () => { calls.push('save'); return problems; };
  const go = async () => { calls.push('go'); };
  assert.equal(await savedThen(false, save(0), go), true);
  assert.deepEqual(calls.splice(0), ['go'], 'nothing to save');
  assert.equal(await savedThen(true, save(0), go), true);
  assert.deepEqual(calls.splice(0), ['save', 'go'], 'saved before it runs');
  assert.equal(await savedThen(true, save(2), go), false);
  assert.deepEqual(calls.splice(0), ['save'], 'a graph with problems does not run');
});
