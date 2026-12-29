// Setup essentials (0.11.1, loaded on demand): named sets, reference points tied to faces by a
// coupling, springs and dashpots, point masses. Their cards in the Inspector and their dialogs;
// the engine keeps, checks and solves them (crates/core: sets.rs, solids/refs.rs).
import { For, Show, createSignal } from "solid-js";
import { act, model, openDialog, sel, setSel, setTool, solidRes, toast } from "./store";
import { Dialog } from "./ui";
import { Model, NamedSet, RefPoint, Spring, num, nameMatch } from "./api";
import { NumField, targetName, defaultLoad, defaultSupport } from "./panels";
import { fmt } from "./units";
import { faceLabel } from "./study";
import { toD, fromD, AX, V3 } from "./axes";
import { BeamCard } from "./joints";

const put = (kind: string, item: object) => act({ Set: { item: { [kind]: item } } });
const add = async (kind: string, item: object) => { const o = await act({ Add: { item: { [kind]: { id: 0, ...item } } } }); if (o?.created.length) setSel(o.created); return o; };
const faceName = (m: Model, n: string) => m.volume?.source === "geometry" ? faceLabel(n) : n;
const Vec = (p: { pre: string; q: "coord" | "force" | "moment" | "len" | "rotinertia"; v: V3; set: (v: V3) => void; min?: number }) => {
  const d = () => toD(p.v);
  return <>{[0, 1, 2].map(k => <NumField label={`${p.pre}${AX[k]}`} q={p.q} v={d()[k]} min={p.min} set={x => { const n = [...d()] as V3; n[k] = x; p.set(fromD(n)); }} />)}</>;
};
const Name = (p: { v: string; set: (v: string) => void }) => <div class="iprow"><label>Name</label><input value={p.v} onChange={e => { const v = e.currentTarget.value.trim(); if (v) p.set(v); else e.currentTarget.value = p.v; }} /></div>;

const SetCard = (p: { s: NamedSet; m: Model }) => {
  const solid = () => p.m.analysis === "solid" || p.m.analysis === "solidheat";
  const on = () => ({ on: "set", id: p.s.id });
  const found = (n: string) => !!p.m.volume?.faces.some(f => nameMatch(n, f.name));
  return <>
    <Name v={p.s.name} set={name => put("Set", { ...p.s, name })} />
    <Show when={solid()} fallback={<>
      <p class="muted small">{(p.s.nodes ?? []).length} nodes, {(p.s.members ?? []).length} members. A support or a force on the set acts on each of its nodes; a distributed load on each of its members.</p>
      <p class="ibtns"><button class="btn sm" onClick={() => { const m = model()!, ids = sel(); put("Set", { ...p.s, nodes: m.nodes.filter(n => ids.includes(n.id)).map(n => n.id), members: m.members.filter(b => ids.includes(b.id)).map(b => b.id) }); }} title="The nodes and members selected now become the set">Take the Selection</button></p>
      <p class="ibtns"><button class="btn sm" onClick={() => add("Support", { at: on(), kind: defaultSupport("fixed") })}>Fix Each Node</button><button class="btn sm" onClick={() => add("Load", { at: on(), kind: defaultLoad("force", true) })}>Force on Each Node</button><button class="btn sm" onClick={() => add("Load", { at: on(), kind: defaultLoad("dist", true) })}>Load on Each Member</button></p>
    </>}>
      <div class="setfaces"><For each={p.s.faces ?? []} fallback={<p class="muted small">No faces yet: Pick Faces, then click them in the view.</p>}>{n => <div class="iprow"><span classList={{ bad: !found(n) }}>{faceName(p.m, n)}{found(n) ? "" : " (not in the mesh)"}</span></div>}</For></div>
      <p class="muted small">Faces are kept by their lasting names: the set finds them again after a new mesh or a change of the solid, and covers both pieces of a face split in two. A face the solid no longer has is reported, never swapped for another; nothing is solved until it is back or taken out.</p>
      <p class="ibtns"><button class="btn sm" onClick={() => { setTool(`set:${p.s.id}`); toast(`Click faces to put them in ${p.s.name}; click one again to take it out. Esc when done.`, true); }}>Pick Faces</button>
        <Show when={(p.s.faces ?? []).some(n => !found(n))}><button class="btn sm" onClick={() => put("Set", { ...p.s, faces: (p.s.faces ?? []).filter(found) })}>Take Out the Missing</button></Show></p>
      <p class="ibtns"><button class="btn sm" onClick={() => add("Support", { at: on(), kind: defaultSupport("fixed") })}>Fix It</button><button class="btn sm" onClick={() => add("Load", { at: on(), kind: defaultLoad("pressure", false) })}>Pressure</button><button class="btn sm" onClick={() => add("Load", { at: on(), kind: { kind: "traction", fx: 0, fy: -1e3, fz: 0, total: true } })}>Face Force</button><button class="btn sm" onClick={() => add("Ref", { name: "", at: [0, 0, 0], on: on(), coupling: "distributing" })}>Reference Point</button></p>
    </Show>
  </>;
};

const RefCard = (p: { r: RefPoint; m: Model }) => {
  const on = () => ({ on: "ref", id: p.r.id });
  const here = () => [...p.m.supports.filter(s => s.at.on === "ref" && s.at.id === p.r.id).map(s => `${s.kind.kind === "hold" ? "Held directions" : s.kind.kind === "fixed" ? "Fixed" : "Pinned"}`), ...p.m.loads.filter(l => l.at.on === "ref" && l.at.id === p.r.id).map(l => l.kind.kind === "mass" ? `Point mass ${fmt("mass", l.kind.m)}` : l.kind.kind === "moment" ? "Moment" : "Force"), ...(p.m.springs ?? []).filter(s => s.a === p.r.id || s.b === p.r.id).map(s => s.name)];
  const res = () => { const r = solidRes(); return r && "points" in r ? r.points?.find(x => x.id === p.r.id) : undefined; };
  return <>
    <Name v={p.r.name} set={name => put("Ref", { ...p.r, name })} />
    <div class="iprow"><label>Tied to</label><span>{p.r.on.on === "body" ? "Nothing: a free point (a beam's end)" : targetName(p.m, p.r.on)}</span></div>
    <Show when={p.r.on.on !== "body"}><div class="iprow"><label>Coupling</label><select value={p.r.coupling} onChange={e => put("Ref", { ...p.r, coupling: e.currentTarget.value })}><option value="rigid">Rigid: the faces move with the point</option><option value="distributing">Distributing: its load spread, the faces free</option></select></div></Show>
    <Vec pre="" q="coord" v={p.r.at} set={at => put("Ref", { ...p.r, at })} />
    <p class="muted small">{p.r.coupling === "rigid" ? "Every node of the faces moves with the point as one rigid body: a stiff flange, a clamp, a shaft's end." : "The point moves as the faces do on average; its force and moment reach the faces as a spread whose resultant and moment are exact, and the faces stay free to deform: a bolt's load, a bearing, a load on an arm."}</p>
    <Show when={here().length}><div class="iprow"><label>On it</label><span>{here().join(", ")}</span></div></Show>
    <Show when={res()}>{r => <><div class="iprow"><label>Moved</label><span class="mono">{toD(r().u).map(v => fmt("len", v)).join(", ")}</span></div><div class="iprow"><label>Turned</label><span class="mono">{toD(r().turn).map(v => num(v, 4)).join(", ")} rad</span></div></>}</Show>
    <p class="ibtns"><button class="btn sm" onClick={() => add("Support", { at: on(), kind: { kind: "fixed" } })}>Fix</button><button class="btn sm" onClick={() => add("Support", { at: on(), kind: { kind: "pinned" } })}>Pin</button><button class="btn sm" onClick={() => add("Support", { at: on(), kind: { kind: "hold", x: true, y: true, z: true, rx: false, ry: false, rz: false } })}>Hold</button></p>
    <p class="ibtns"><button class="btn sm" onClick={() => add("Load", { at: on(), kind: { kind: "force", fx: 0, fy: -1e3, fz: 0 } })}>Force</button><button class="btn sm" onClick={() => add("Load", { at: on(), kind: { kind: "moment", m: 0, mx: 100, my: 0 } })}>Moment</button><button class="btn sm" onClick={() => add("Load", { at: on(), kind: { kind: "mass", m: 10, inertia: [0, 0, 0], offset: [0, 0, 0] } })}>Point Mass</button><button class="btn sm" onClick={() => add("Spring", { name: "", a: p.r.id, b: 0, k: [1e6, 1e6, 1e6, 0, 0, 0], c: [0, 0, 0, 0, 0, 0] })}>Spring to Ground</button></p>
  </>;
};

const DIRS = ["along x", "along y", "along z", "turning about x", "turning about y", "turning about z"];
const SpringCard = (p: { s: Spring; m: Model }) => {
  const refs = () => p.m.refs ?? [];
  const a = () => refs().find(r => r.id === p.s.a), b = () => refs().find(r => r.id === p.s.b);
  const apart = () => { const x = a(), y = b(); return !!x && !!y && Math.hypot(x.at[0] - y.at[0], x.at[1] - y.at[1], x.at[2] - y.at[2]) > 1e-7; };
  const setK = (i: number, k: number) => { const v = [...p.s.k]; v[i] = k; put("Spring", { ...p.s, k: v }); };
  const setC = (i: number, c: number) => { const v = [...p.s.c]; v[i] = c; put("Spring", { ...p.s, c: v }); };
  // Shown in the view's axes (Z up): engine y is shown Z.
  const order = [0, 2, 1, 3, 5, 4];
  return <>
    <Name v={p.s.name} set={name => put("Spring", { ...p.s, name })} />
    <div class="iprow"><label>From</label><span>{a()?.name ?? "?"}</span></div>
    <div class="iprow"><label>To</label><select value={String(p.s.b)} onChange={e => put("Spring", { ...p.s, b: +e.currentTarget.value, k: [p.s.k[0], 0, 0, 0, 0, 0], c: [p.s.c[0], 0, 0, 0, 0, 0] })}><option value="0">The ground</option><For each={refs().filter(r => r.id !== p.s.a)}>{r => <option value={String(r.id)}>{r.name}</option>}</For></select></div>
    <Show when={apart()} fallback={<For each={order}>{(i, j) => <><NumField label={`k ${["X", "Y", "Z", "θX", "θY", "θZ"][j()]}`} q={i < 3 ? "spring" : "rspring"} v={p.s.k[i]} min={0} set={v => setK(i, v)} /><NumField label={`c ${["X", "Y", "Z", "θX", "θY", "θZ"][j()]}`} q={i < 3 ? "damp" : "rdamp"} v={p.s.c[i]} min={0} set={v => setC(i, v)} /></>}</For>}>
      <NumField label="Stiffness along the line" q="spring" v={p.s.k[0]} min={0} set={v => setK(0, v)} />
      <NumField label="Damping along the line" q="damp" v={p.s.c[0]} min={0} set={v => setC(0, v)} />
    </Show>
    <p class="muted small">{apart() ? "Between two points apart, the spring and dashpot act along the line between them." : `Stiffness and damping ${DIRS.join(", ")}. Stiffness acts in static solves and natural frequencies; damping gives each mode its damping ratio.`}</p>
  </>;
};

/** The Inspector's card for a set, a reference point or a spring. */
export const SetupInsp = (p: { id: number; m: Model }) => <>
  <Show when={(p.m.sets ?? []).find(x => x.id === p.id)}>{s => <SetCard s={s()} m={p.m} />}</Show>
  <Show when={(p.m.refs ?? []).find(x => x.id === p.id)}>{r => <RefCard r={r()} m={p.m} />}</Show>
  <Show when={(p.m.springs ?? []).find(x => x.id === p.id)}>{s => <SpringCard s={s()} m={p.m} />}</Show>
  <Show when={(p.m.beams ?? []).find(x => x.id === p.id)}>{b => <BeamCard b={b()} m={p.m} />}</Show>
</>;

/** Mesh › Sets: the model's named sets, and a new one. */
export const setsDialog = () => openDialog(() => {
  const m = model()!, solid = m.analysis === "solid" || m.analysis === "solidheat";
  const [name, setName] = createSignal("");
  const ok = async () => {
    const ids = sel(), item = solid ? { name: name().trim(), faces: [] } : { name: name().trim(), nodes: m.nodes.filter(n => ids.includes(n.id)).map(n => n.id), members: m.members.filter(b => ids.includes(b.id)).map(b => b.id) };
    const o = await add("Set", item);
    if (!o) return false;
    if (solid) { setTool(`set:${o.created[0]}`); toast("Click faces to put them in the set; click one again to take it out. Esc when done.", true); }
  };
  return <Dialog title="Sets" okText="New Set" ok={ok} help="sets">
    <p class="muted small">{solid ? "A set is a named group of faces, kept by the faces' lasting names: supports, loads and reference points on it find their faces again after every new mesh and change of the solid." : "A set is a named group of nodes and members: a support or load on it acts on each of them. The nodes and members selected now go in the new set."}</p>
    <table class="kv"><tbody><For each={m.sets ?? []} fallback={<tr><td class="muted">No sets yet.</td></tr>}>{s => <tr><td>{s.name}</td><td class="muted">{solid ? `${(s.faces ?? []).length} faces` : `${(s.nodes ?? []).length} nodes, ${(s.members ?? []).length} members`}</td></tr>}</For>
      <tr><td>New set's name</td><td><input value={name()} placeholder="Set-1" onInput={e => setName(e.currentTarget.value)} /></td></tr></tbody></table>
  </Dialog>;
});

/** Loads › Spring or Damper: from a reference point to the ground or to another one. */
export const springDialog = () => {
  const m = model()!, refs = m.refs ?? [];
  if (!refs.length) return toast("A spring starts at a reference point: add one first (Loads › Reference Point, then click a face).");
  openDialog(() => {
    const [a, setA] = createSignal(refs.find(r => sel().includes(r.id))?.id ?? refs[0].id), [b, setB] = createSignal(0);
    const [k, setK] = createSignal(1e6), [c, setC] = createSignal(0);
    const ok = async () => {
      const pa = refs.find(r => r.id === a())!, pb = refs.find(r => r.id === b());
      const along = !!pb && Math.hypot(pa.at[0] - pb.at[0], pa.at[1] - pb.at[1], pa.at[2] - pb.at[2]) > 1e-7;
      const kk = along ? [k(), 0, 0, 0, 0, 0] : [k(), k(), k(), 0, 0, 0], cc = along ? [c(), 0, 0, 0, 0, 0] : [c(), c(), c(), 0, 0, 0];
      if (!(await add("Spring", { name: "", a: a(), b: b(), k: kk, c: cc }))) return false;
    };
    return <Dialog title="Spring or damper" okText="Add" ok={ok} help="refpoints">
      <p class="muted small">A spring (stiffness) and a dashpot (viscous damping) from a reference point to the ground, in every direction; or between two reference points, along the line between them. Change each direction in the Inspector afterwards.</p>
      <table class="kv"><tbody>
        <tr><td>From</td><td><select value={String(a())} onChange={e => setA(+e.currentTarget.value)}><For each={refs}>{r => <option value={String(r.id)}>{r.name}</option>}</For></select></td></tr>
        <tr><td>To</td><td><select value={String(b())} onChange={e => setB(+e.currentTarget.value)}><option value="0">The ground</option><For each={refs.filter(r => r.id !== a())}>{r => <option value={String(r.id)}>{r.name}</option>}</For></select></td></tr>
        <tr><td>Stiffness (N/m)</td><td><input class="mono" type="number" min="0" value={k()} onInput={e => setK(Math.max(0, +e.currentTarget.value))} /></td></tr>
        <tr><td>Damping (N·s/m)</td><td><input class="mono" type="number" min="0" value={c()} onInput={e => setC(Math.max(0, +e.currentTarget.value))} /></td><td class="muted">0: a spring only</td></tr>
      </tbody></table>
    </Dialog>;
  });
};

/** Loads › Point Mass: a mass at a reference point. */
export const massDialog = () => {
  const m = model()!, refs = m.refs ?? [];
  if (!refs.length) return toast("A point mass sits on a reference point: add one first (Loads › Reference Point, then click a face).");
  openDialog(() => {
    const [a, setA] = createSignal(refs.find(r => sel().includes(r.id))?.id ?? refs[0].id), [mass, setMass] = createSignal(10);
    const ok = async () => { if (!(await add("Load", { at: { on: "ref", id: a() }, kind: { kind: "mass", m: mass(), inertia: [0, 0, 0], offset: [0, 0, 0] } }))) return false; };
    return <Dialog title="Point mass" okText="Add" ok={ok} help="refpoints">
      <p class="muted small">A mass carried by a reference point: in natural frequencies its inertia, in a static solve with gravity its weight. Give it rotary inertia, or put its centre off the point, in the Inspector.</p>
      <table class="kv"><tbody>
        <tr><td>On</td><td><select value={String(a())} onChange={e => setA(+e.currentTarget.value)}><For each={refs}>{r => <option value={String(r.id)}>{r.name}</option>}</For></select></td></tr>
        <tr><td>Mass (kg)</td><td><input class="mono" type="number" min="0" value={mass()} onInput={e => setMass(Math.max(0, +e.currentTarget.value))} /></td></tr>
      </tbody></table>
    </Dialog>;
  });
};

/** A point mass's own inertia and offset, in the load's card. */
export const MassMore = (p: { k: { kind: "mass"; m: number; inertia?: V3; offset?: V3 }; set: (k: object) => void }) => <>
  <Vec pre="I" q="rotinertia" v={p.k.inertia ?? [0, 0, 0]} min={0} set={inertia => p.set({ ...p.k, inertia })} />
  <Vec pre="Centre off the point, " q="len" v={p.k.offset ?? [0, 0, 0]} set={offset => p.set({ ...p.k, offset })} />
</>;
