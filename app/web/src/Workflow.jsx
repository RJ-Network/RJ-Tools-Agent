// Workflow: the list of workflows and the canvas editor. Nodes, ports and forms are drawn from the catalog
// (state.workflowCatalog), so there is one node component for every kind. Names and texts are untrusted:
// React only renders them as text.
import { createContext, useContext, useLayoutEffect, useRef, useState } from 'react';
import { Background, Controls, Handle, Position, ReactFlow, ReactFlowProvider, addEdge, useEdgesState, useNodesState, useReactFlow } from '@xyflow/react';
import '@xyflow/react/dist/style.css';
import { Icon } from './demo/Icons';
import { flash, revealList, shake } from './demo/motion';
import { PHONE, closeWorkflow, invoke, refresh, runWorkflowDialog, say, ui, update } from './controller';
import { canConnect, defaultConfig, fromFlow, newNodeId, runView, savedThen, toFlow, visibleFields } from './workflow.js';

const GROUPS = [['Masukan', 'inbox'], ['Olah', 'sparkle'], ['Aksi', 'bolt']];
const GROUP_ICON = Object.fromEntries(GROUPS);
const RUN = { running: ['berjalan', 'info'], done: ['selesai', 'good'], failed: ['gagal', 'bad'] };
const TASK = { antre: ['antre', 'plain'], dikerjakan: ['berjalan', 'info'], selesai: ['selesai', 'good'], gagal: ['gagal', 'warn'] };
const fail = problem => update({ error: String(problem?.message ?? problem) });
const when = s => (s ? new Date(s * 1000).toLocaleString('id-ID', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }) : '-');

/** What the canvas nodes read: the catalog, the last save's issues and the latest run. */
const Canvas = createContext(null);

/** A field's value as text on the node: names for Bahan and rekaman. */
function shown(f, value, state) {
  if (f.kind === 'bahan') return state.materials.find(m => m.id === value)?.name ?? '';
  if (f.kind === 'rekaman') return state.recordings.find(r => r.id === value)?.name ?? '';
  return value === undefined || value === null ? '' : String(value);
}

/** The one node component: label, ports as handles, a line of config, and its problems. */
function WfNode({ id, data, selected }) {
  const { catalog, issues, run, state } = useContext(Canvas);
  const def = catalog.find(d => d.kind === data.kind);
  const node = useRef(null), pill = useRef(null);
  const status = run?.nodes[id];
  const problems = [...(issues[id] ?? []).map(i => i.message), ...(run?.messages[id] ? [run.messages[id]] : [])];
  const first = visibleFields(def, data.config).find(f => shown(f, data.config[f.name], state));
  // Only the head and notes move: a moving handle would put the wire ends in the wrong place.
  useLayoutEffect(() => { revealList([...node.current.querySelectorAll('.wfnode__head, .wfnode__note')], { y: 6, stagger: 0.03 }); }, []);
  useLayoutEffect(() => { if (status) flash(pill.current); }, [status]);
  useLayoutEffect(() => { if (problems.length) shake(node.current.querySelector('.wfnode__err')); }, [problems.join()]);
  const ports = (list, type) => list.map(p => (
    <li className={`wfport wfport--${type}`} key={p.name} title={`${p.label} (${p.kind})${p.required ? ', wajib' : ''}`}>
      <Handle type={type === 'in' ? 'target' : 'source'} position={type === 'in' ? Position.Left : Position.Right} id={p.name} className={`wfh wfh--${p.kind}`} />
      <span>{p.label}{p.required && <b aria-label="wajib">*</b>}</span>
    </li>
  ));
  return (
    <div ref={node} className={`wfnode${selected ? ' is-selected' : ''}${status ? ` is-${status}` : ''}${problems.length ? ' is-bad' : ''}`} data-node={id}>
      <header className="wfnode__head">
        <span className="wfnode__icon"><Icon name={GROUP_ICON[def?.group] ?? 'alert'} size="sm" /></span>
        <b>{def?.label ?? data.kind}</b>
        {status && <span ref={pill} className={`pill pill--${RUN[status][1]}`}>{RUN[status][0]}</span>}
      </header>
      {def && (
        <div className="wfnode__ports">
          <ul>{ports(def.inputs, 'in')}</ul>
          <ul>{ports(def.outputs, 'out')}</ul>
        </div>
      )}
      {first && <p className="wfnode__note muted">{`${first.label}: ${shown(first, data.config[first.name], state)}`}</p>}
      {!def && <p className="wfnode__note wfnode__err">Jenis node tidak dikenal.</p>}
      {problems.length > 0 && <p className="wfnode__note wfnode__err">{problems.join(' ')}</p>}
    </div>
  );
}
const NODE_TYPES = { wf: WfNode };

/** The selected node's form, built from its catalog fields. */
function Config({ node, def, state, set, remove }) {
  const root = useRef(null);
  useLayoutEffect(() => { if (root.current) revealList([...root.current.children], { y: 8, stagger: 0.03 }); }, [node?.id]);
  if (!node) return <aside className="wfconf"><p className="muted">Klik node untuk mengubah isiannya. Tarik dari titik kanan ke titik kiri node lain untuk menyambung.</p></aside>;
  const config = node.data.config;
  const input = f => {
    const value = config[f.name] ?? f.default ?? '';
    const props = { className: f.kind === 'teks_panjang' ? 'textarea' : f.kind === 'teks' || f.kind === 'angka' ? 'input' : 'select', 'aria-label': f.label, value };
    const pick = list => (
      <select {...props} onChange={e => set(f.name, e.target.value)}>
        <option value="">{`Pilih ${f.label.toLowerCase()}`}</option>
        {list.map(x => <option value={x.id} key={x.id}>{x.name}</option>)}
      </select>
    );
    switch (f.kind) {
      case 'teks_panjang': return <textarea {...props} rows={5} onChange={e => set(f.name, e.target.value)} />;
      case 'angka': return <input {...props} type="number" min={f.min ?? undefined} max={f.max ?? undefined} onChange={e => set(f.name, e.target.value === '' ? '' : Number(e.target.value))} />;
      case 'pilihan': return <select {...props} onChange={e => set(f.name, e.target.value)}>{f.options.map(o => <option value={o} key={o}>{o}</option>)}</select>;
      case 'bahan': return pick(state.materials);
      case 'rekaman': return pick(state.recordings);
      default: return <input {...props} autoComplete="off" onChange={e => set(f.name, e.target.value)} />;
    }
  };
  return (
    <aside className="wfconf" ref={root} key={node.id}>
      <header className="wfconf__head"><b>{def?.label ?? node.data.kind}</b><small className="muted">{node.id}</small></header>
      {visibleFields(def, config).map(f => <label className="field" key={f.name}><span>{f.label}{f.required && ' *'}</span>{input(f)}</label>)}
      {def && !def.fields.length && <p className="muted">Node ini tidak punya isian.</p>}
      <button type="button" className="btn btn--sm btn--danger" onClick={remove}><Icon name="trash" size="sm" />Hapus node</button>
    </aside>
  );
}

function Editor({ state, w }) {
  const catalog = state.workflowCatalog ?? [];
  const [start] = useState(() => toFlow(w));
  const [nodes, setNodes, onNodesChange] = useNodesState(start.nodes);
  const [edges, setEdges, onEdgesChange] = useEdgesState(start.edges);
  const [name, setName] = useState(w.name);
  const [issues, setIssues] = useState({});
  const [busy, setBusy] = useState(false);
  const flow = useReactFlow();
  const root = useRef(null), general = useRef(null);
  const now = JSON.stringify([name, fromFlow(nodes, edges)]);
  const saved = useRef(now);
  const dirty = now !== saved.current;
  const run = runView(state.tasks ?? [], w.id);
  const running = run?.task.status === 'dikerjakan' || run?.task.status === 'antre';
  const picked = nodes.find(n => n.selected);
  useLayoutEffect(() => { revealList([...root.current.querySelectorAll('.wfbar > *, .wfpal, .wfconf')], { y: 10, stagger: 0.03 }); }, []);
  useLayoutEffect(() => { if (issues['']?.length) shake(general.current); }, [issues]);

  const add = (kind, position) => {
    const def = catalog.find(d => d.kind === kind);
    if (!def) return;
    const box = root.current.querySelector('.wfcanvas').getBoundingClientRect();
    const at = position ?? flow.screenToFlowPosition({ x: box.left + box.width / 2 - 90, y: box.top + box.height / 3 });
    setNodes(list => [...list.map(n => (n.selected ? { ...n, selected: false } : n)), { id: newNodeId(list), type: 'wf', position: at, data: { kind, config: defaultConfig(def) }, selected: true }]);
  };
  const set = (field, value) => setNodes(list => list.map(n => (n.id === picked.id ? { ...n, data: { ...n.data, config: { ...n.data.config, [field]: value } } } : n)));
  const remove = () => {
    setNodes(list => list.filter(n => n.id !== picked.id));
    setEdges(list => list.filter(e => e.source !== picked.id && e.target !== picked.id));
  };
  const save = async () => {
    const graph = fromFlow(nodes, edges), snapshot = now;
    const found = await invoke('save_workflow', { id: w.id, name, ...graph });
    saved.current = snapshot;
    setIssues(found);
    await refresh();
    const count = Object.values(found).reduce((sum, list) => sum + list.length, 0);
    say(count ? `Disimpan. ${count} hal perlu dibenahi sebelum dijalankan.` : 'Disimpan. Workflow siap dijalankan.');
    return count;
  };
  const act = fn => async () => {
    if (busy) return;
    setBusy(true);
    try { await fn(); } catch (problem) { fail(problem); } finally { setBusy(false); }
  };
  const onRun = act(() => savedThen(dirty, save, () => runWorkflowDialog(w.id)));
  const onResume = act(() => savedThen(dirty, save, async () => {
    await invoke('retry_task', { id: run.task.id });
    say('Tugas dijalankan lagi.');
    await refresh();
  }));
  const onDrop = event => {
    const kind = event.dataTransfer.getData('application/rj-node');
    if (!kind) return;
    event.preventDefault();
    add(kind, flow.screenToFlowPosition({ x: event.clientX, y: event.clientY }));
  };
  const [taskText, taskTone] = run ? TASK[run.task.status] ?? [run.task.status, 'plain'] : [];
  return (
    <div className="wfed" ref={root}>
      <header className="wfbar">
        <button type="button" className="ibtn ibtn--sm ibtn--ring" aria-label="Kembali ke daftar workflow" title="Kembali ke daftar workflow" onClick={() => closeWorkflow(dirty)?.catch?.(fail)}><Icon name="chevL" /></button>
        <input className="input wfbar__name" value={name} maxLength={state.workflowNameMax} aria-label="Nama workflow" onChange={e => setName(e.target.value)} />
        {dirty && <span className="pill pill--warn">belum disimpan</span>}
        {run && <span className={`pill pill--${taskTone}`} title={run.task.result ?? ''}>{`Jalan terakhir: ${taskText}`}</span>}
        <span className="dhead__space" />
        {run?.task.status === 'gagal' && <button type="button" className="btn btn--sm" disabled={busy} onClick={onResume} title="Simpan suntingan, lalu lanjutkan dari node yang gagal"><Icon name="play" size="sm" />Lanjutkan</button>}
        <button type="button" className="btn btn--sm btn--danger" data-do="wf-stop" disabled={!running}><Icon name="pause" size="sm" />Stop</button>
        <button type="button" className="btn btn--sm" disabled={busy} onClick={act(save)}><Icon name="check" size="sm" />Simpan</button>
        <button type="button" className="btn btn--sm btn--primary" disabled={busy || running} onClick={onRun}><Icon name="play" size="sm" />Jalankan</button>
      </header>
      {issues['']?.length > 0 && <p className="wfissues form-error" role="alert" ref={general}>{issues[''].map(i => i.message).join(' ')}</p>}
      <div className="wfbody">
        <nav className="wfpal" aria-label="Node">
          {GROUPS.map(([group, icon]) => (
            <div className="wfpal__group" key={group}>
              <h3 className="section-label"><span>{group}</span></h3>
              {catalog.filter(d => d.group === group).map(d => (
                <button type="button" className="wfpal__item" draggable key={d.kind} title={`Klik atau seret ke canvas: ${d.label}`}
                  onClick={() => add(d.kind)} onDragStart={e => { e.dataTransfer.setData('application/rj-node', d.kind); e.dataTransfer.effectAllowed = 'copy'; }}>
                  <Icon name={icon} size="sm" /><span>{d.label}</span>
                </button>
              ))}
            </div>
          ))}
        </nav>
        <div className="wfcanvas" onDragOver={e => { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; }} onDrop={onDrop}>
          <Canvas.Provider value={{ catalog, issues, run, state }}>
            <ReactFlow
              nodes={nodes} edges={edges} nodeTypes={NODE_TYPES}
              onNodesChange={onNodesChange} onEdgesChange={onEdgesChange}
              onConnect={c => setEdges(list => addEdge({ ...c, id: `${c.source}.${c.sourceHandle}>${c.target}.${c.targetHandle}` }, list))}
              isValidConnection={c => canConnect(catalog, nodes, edges, c)}
              deleteKeyCode={['Backspace', 'Delete']} colorMode={ui.theme === 'gelap' ? 'dark' : 'light'}
              fitView fitViewOptions={{ padding: 0.2, maxZoom: 1 }} minZoom={0.2} proOptions={{ hideAttribution: true }}
            >
              <Background gap={20} size={1.5} />
              <Controls showInteractive={false} />
            </ReactFlow>
          </Canvas.Provider>
        </div>
        <Config node={picked} def={catalog.find(d => d.kind === picked?.data.kind)} state={state} set={set} remove={remove} key={picked?.id ?? ''} />
      </div>
    </div>
  );
}

function List({ state, visible }) {
  const root = useRef(null);
  const list = state?.workflows ?? [];
  useLayoutEffect(() => { if (visible) revealList([...root.current.querySelectorAll('.wfcard, .wflist__empty')].slice(0, 18), { y: 10, stagger: 0.03 }); }, [visible, list.map(w => w.id).join()]);
  return (
    <div className="tcard wflist" ref={root}>
      {PHONE && <p className="muted">Penyunting workflow belum tersedia di Android.</p>}
      <div className="wflist__grid">
        {list.map(w => {
          const run = runView(state.tasks ?? [], w.id);
          const [text, tone] = run ? TASK[run.task.status] ?? [run.task.status, 'plain'] : ['belum jalan', 'plain'];
          return (
            <article className="wfcard" data-workflow={w.id} key={w.id}>
              <span className="rsplit__icon"><Icon name="branch" /></span>
              <span className="meta"><b>{w.name}</b><small>{`${w.nodes.length} node · diubah ${when(w.updated)}`}</small></span>
              <span className={`pill pill--${tone}`}>{text}</span>
              <span className="tbl__tools">
                {!PHONE && <button type="button" className="btn btn--sm btn--primary" data-do="pick" data-room="workflow" data-id={w.id}>Buka</button>}
                <button type="button" className="btn btn--sm" data-do="wf-duplicate" data-id={w.id}>Duplikat</button>
                <button type="button" className="ibtn ibtn--sm ibtn--flat" data-do="wf-delete" data-id={w.id} aria-label={`Hapus workflow: ${w.name}`} title="Hapus"><Icon name="trash" /></button>
              </span>
            </article>
          );
        })}
      </div>
      {state && !list.length && <p className="muted wflist__empty">Belum ada workflow. Tekan Workflow baru, atau Dari templat untuk mulai dari contoh.</p>}
    </div>
  );
}

export function Workflow({ state }) {
  const visible = ui.tab === 'workflow';
  const open = !PHONE && state?.workflows?.find(w => w.id === ui.pick.workflow);
  return (
    <section id="tab-workflow" className="sidetab room" aria-label="Workflow" hidden={!visible}>
      {open
        ? <ReactFlowProvider key={open.id}><Editor state={state} w={open} /></ReactFlowProvider>
        : <List state={state} visible={visible} />}
    </section>
  );
}
