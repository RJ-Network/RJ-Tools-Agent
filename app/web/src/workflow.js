// Workflow canvas logic without React: the saved graph (core/src/workflow) and the canvas's nodes and edges,
// the wiring rules, and what a run says about each node. Tested in tests/ui/workflow.test.mjs.

/** The saved graph as canvas nodes and edges. Handle ids are the port names. */
export function toFlow(w) {
  return {
    nodes: w.nodes.map(n => ({ id: n.id, type: 'wf', position: { x: n.x, y: n.y }, data: { kind: n.kind, config: n.config ?? {} } })),
    edges: w.edges.map(e => ({ id: `${e.from}.${e.fromPort}>${e.to}.${e.toPort}`, source: e.from, sourceHandle: e.fromPort, target: e.to, targetHandle: e.toPort })),
  };
}

/** Back to the saved shape, for save_workflow. */
export function fromFlow(nodes, edges) {
  return {
    nodes: nodes.map(n => ({ id: n.id, kind: n.data.kind, x: n.position.x, y: n.position.y, config: n.data.config })),
    edges: edges.map(e => ({ from: e.source, fromPort: e.sourceHandle, to: e.target, toPort: e.targetHandle })),
  };
}

const defOf = (catalog, nodes, id) => catalog.find(d => d.kind === nodes.find(n => n.id === id)?.data.kind);

/** A wire joins an output to an input of the same kind, an input takes one wire, and never into its own node. */
export function canConnect(catalog, nodes, edges, c) {
  if (c.source === c.target) return false;
  const from = defOf(catalog, nodes, c.source)?.outputs.find(p => p.name === c.sourceHandle);
  const to = defOf(catalog, nodes, c.target)?.inputs.find(p => p.name === c.targetHandle);
  if (!from || !to || from.kind !== to.kind) return false;
  return !edges.some(e => e.target === c.target && e.targetHandle === c.targetHandle);
}

/** The fields that apply now: a showIf field only while the other field has that value. */
export function visibleFields(def, config) {
  const value = name => config?.[name] ?? def.fields.find(f => f.name === name)?.default;
  return (def?.fields ?? []).filter(f => !f.showIf || value(f.showIf.field) === f.showIf.value);
}

export const defaultConfig = def => Object.fromEntries(def.fields.map(f => [f.name, f.default]));

/** Never the id of a node deleted before: a run's log names finished nodes by id, and Lanjutkan would skip a
 *  new node that took an old one's id. */
export function newNodeId(nodes) {
  for (;;) {
    const id = `n${crypto.randomUUID().slice(0, 8)}`;
    if (!nodes.some(n => n.id === id)) return id;
  }
}

/** What the latest run of workflow `id` says per node: running, done or failed, with the failure messages
 *  (every account's run counts). Null when it never ran. */
export function runView(tasks, id) {
  const runs = tasks.filter(t => t.run?.kind === 'workflow' && t.run.target === id);
  if (!runs.length) return null;
  const task = runs.reduce((a, b) => (b.created >= a.created ? b : a));
  const nodes = {}, messages = {};
  for (const log of Object.values(task.progress?.accounts ?? {})) {
    for (const [node] of log.done ?? []) nodes[node] ??= 'done';
    if (log.current && task.status === 'dikerjakan' && nodes[log.current] !== 'failed') nodes[log.current] = 'running';
    if (log.failed) {
      nodes[log.failed.node] = 'failed';
      messages[log.failed.node] = log.failed.item == null ? log.failed.message : `${log.failed.message} (butir ${log.failed.item + 1})`;
    }
  }
  return { task, nodes, messages };
}

/** Jalankan and Lanjutkan both run the saved graph: unsaved edits are saved first (`save` answers how many
 *  problems are left), and a graph that still has problems does not run. Answers whether `go` ran. */
export async function savedThen(dirty, save, go) {
  if (dirty && await save()) return false;
  await go();
  return true;
}
