// 0.11.11 (loaded on demand): Mesh › Formulation (mixed u–p or displacement elements) and beams
// joined to a meshed solid (Supports & Loads › Beam to a Point, the beam's card). The engine
// keeps, checks and solves them (crates/core: solids/mixed.rs, solids/joints.rs); this only edits
// the model and shows what the engine returns.
import { For, Show, createSignal } from "solid-js";
import { act, model, openDialog, openMenu, sel, setSel, solidRes, toast } from "./store";
import { Dialog } from "./ui";
import { Beam, Model, clean } from "./api";
import { NumField } from "./panels";
import { C } from "./cmds";
import { fmt } from "./units";
import { toD, fromD, AX, V3 } from "./axes";

/** Mesh › Formulation: how the elements carry the volume. */
export const formulationMenu = (at: { x: number; y: number }) => {
  const f = model()?.mesh.formulation ?? "auto";
  openMenu(at, [
    { label: "Automatic: mixed u–p where a material has ν ≥ 0.49", on: f === "auto", run: () => C.meshSettings({ formulation: "auto" }) },
    { label: "Mixed u–p: a pressure in each element (nearly incompressible)", on: f === "mixed", run: () => C.meshSettings({ formulation: "mixed" }) },
    { label: "Displacement elements only", on: f === "displacement", run: () => C.meshSettings({ formulation: "displacement" }) },
  ]);
};

const add = async (kind: string, item: object) => { const o = await act({ Add: { item: { [kind]: { id: 0, ...item } } } }); return o?.created ?? []; };

/** Supports & Loads › Beam to a Point: a beam from a reference point (tied to a face) to a new free point. */
export const beamDialog = () => {
  const m = model()!, refs = m.refs ?? [];
  if (!refs.length) return toast("A beam starts at a reference point: tie one to a face first (Supports & Loads › Reference Point, then click the face).");
  openDialog(() => {
    const first = refs.find(r => sel().includes(r.id)) ?? refs[0];
    const [a, setA] = createSignal(first.id);
    const [to, setTo] = createSignal<V3>([first.at[0] + 1, first.at[1], first.at[2]]);
    const [sec, setSec] = createSignal(m.sections[0]?.id ?? 0), [mat, setMat] = createSignal(m.materials[0]?.id ?? 0);
    const ok = async () => {
      if (!sec()) { toast("Add a section first (Properties › Sections)."); return false; }
      const pts = await add("Ref", { name: "", at: to(), on: { on: "body" }, coupling: "rigid" });
      if (!pts.length) return false;
      const b = await add("Beam", { name: "", a: a(), b: pts[0], section: sec(), material: mat(), roll: 0 });
      if (!b.length) return false;
      setSel(b);
      toast("Beam added: load or hold its far end (a free reference point) in the Inspector.", true);
    };
    const d = () => toD(to());
    return <Dialog title="Beam joined to the solid" okText="Add" ok={ok} help="beamjoint">
      <p class="muted small">A straight beam from a reference point tied to a face of the solid to a new free point. The point's coupling joins the beam to the solid: rigid clamps the face to the beam's end, distributing spreads its force and moment over the face.</p>
      <table class="kv"><tbody>
        <tr><td>From</td><td><select value={String(a())} onChange={e => setA(+e.currentTarget.value)}><For each={refs}>{r => <option value={String(r.id)}>{r.name}</option>}</For></select></td></tr>
        <For each={[0, 1, 2]}>{k => <tr><td>To, {AX[k]}</td><td><NumField label="" q="coord" v={d()[k]} set={x => { const n = [...d()] as V3; n[k] = x; setTo(fromD(n)); }} /></td></tr>}</For>
        <tr><td>Section</td><td><select value={String(sec())} onChange={e => setSec(+e.currentTarget.value)}><For each={m.sections}>{s => <option value={String(s.id)}>{s.name}</option>}</For></select></td></tr>
        <tr><td>Material</td><td><select value={String(mat())} onChange={e => setMat(+e.currentTarget.value)}><For each={m.materials}>{x => <option value={String(x.id)}>{x.name}</option>}</For></select></td></tr>
      </tbody></table>
    </Dialog>;
  });
};

const FORCES = ["N", "Vy", "Vz", "T", "My", "Mz"];
/** The beam's card in the Inspector. */
export const BeamCard = (p: { b: Beam; m: Model }) => {
  const put = (x: Partial<Beam>) => act({ Set: { item: { Beam: { ...p.b, ...x } } } });
  const name = (id: number) => p.m.refs?.find(r => r.id === id)?.name ?? "?";
  const res = () => { const r = solidRes(); return r && "beams" in r ? r.beams?.find(x => x.id === p.b.id) : undefined; };
  return <>
    <div class="iprow"><label>Name</label><input value={p.b.name} onChange={e => { const v = e.currentTarget.value.trim(); if (v) put({ name: v }); }} /></div>
    <div class="iprow"><label>From</label><span>{name(p.b.a)}</span></div>
    <div class="iprow"><label>To</label><span>{name(p.b.b)}</span></div>
    <div class="iprow"><label>Section</label><select value={String(p.b.section)} onChange={e => put({ section: +e.currentTarget.value })}><For each={p.m.sections}>{s => <option value={String(s.id)}>{s.name}</option>}</For></select></div>
    <div class="iprow"><label>Material</label><select value={String(p.b.material)} onChange={e => put({ material: +e.currentTarget.value })}><For each={p.m.materials}>{x => <option value={String(x.id)}>{x.name}</option>}</For></select></div>
    <NumField label="Roll" q="rad" v={p.b.roll} set={roll => put({ roll })} />
    <p class="muted small">An Euler–Bernoulli beam, exact for loads at its ends: stretching, twisting and bending both ways. Load or hold its points; a point tied to a face carries it into the solid.</p>
    <Show when={res()}>{r => <table class="kv" data-beam-forces><tbody>
      <tr><td /><td>At {name(p.b.a)}</td><td>At {name(p.b.b)}</td></tr>
      <For each={FORCES}>{(f, i) => { const q = i() < 3 ? "force" : "moment", big = Math.max(...[...r().a, ...r().b].filter((_, k) => (k % 6 < 3) === (i() < 3)).map(Math.abs)); return <tr><td>{f}</td><td class="mono">{fmt(q, clean(r().a[i()], big))}</td><td class="mono">{fmt(q, clean(r().b[i()], big))}</td></tr>; }}</For>
      <tr><td>Largest stress</td><td class="mono" colspan="2">{fmt("stress", r().stress)}</td></tr>
    </tbody></table>}</Show>
  </>;
};
