// Extrude with the solid in view (0.7.2; one step since 0.10.12): the solid is made at once from
// the sketch picked (or the last), and the panel over the 3D view changes it live. OK keeps it as
// ONE step of the history (one Undo takes it back whole); Cancel leaves no trace: every change
// the panel made is undone, and the mesh is as it was. The distance may be a number or an
// expression over the parameters (plate_thickness, W / 2): the engine checks it.
import { For, Show, createSignal } from "solid-js";
import { toast } from "./store";
import { cad, cadRun, cadQuery, extrudeD, setExtrudeD, extrudeDir, setExtrudeDir, chosenSketch, meshOld, setMeshOld } from "./cad";

type Panel = { feature: number; name: string; sketch: number; param: string | null; extent: Record<string, unknown> | null; dist: string; dir: "positive" | "negative" | "symmetric"; steps: number; changed: boolean; mesh: boolean; err: string | null };
export const [extrudePanel, setExtrudePanel] = createSignal<Panel | null>(null);

/** Extrude the sketch picked (or the last) and open the panel on the new feature. */
export const openExtrude = async () => {
  const sk = chosenSketch();
  if (!sk) return toast("Draw a sketch first: New Sketch, then a closed shape.");
  if (!sk.profiles) return toast(`${sk.name} has no closed region to extrude: close the shape.`);
  const mesh = meshOld();
  if (!(await cadRun("solid.extrude", { distance: extrudeD(), direction: extrudeDir(), sketch: sk.id }))) return;
  const f = (cad()?.features ?? []).slice(-1)[0]; if (!f) return;
  const r = await cadQuery<any>("timeline.inspect", { feature: f.id });
  const input = (r?.inputs ?? []).find((i: any) => /distance/i.test(i.label)) ?? (r?.inputs ?? [])[0];
  setExtrudePanel({ feature: f.id, name: f.name, sketch: sk.id, param: input?.param ?? null, extent: r?.definition?.extent ?? null, dist: input?.expression ?? String(extrudeD()), dir: extrudeDir(), steps: 1, changed: false, mesh, err: null });
};

/** Each change the panel makes is one step of the engine's history, counted to undo them. */
const step = async (id: string, params: object) => {
  const ok = await cadRun(id, params, true);
  const p = extrudePanel();
  if (ok && p) setExtrudePanel({ ...p, steps: p.steps + 1, changed: true });
  return ok;
};
let timer = 0;
const setDist = (v: string) => {
  const p = extrudePanel(); if (!p) return;
  setExtrudePanel({ ...p, dist: v, err: null });
  clearTimeout(timer);
  // The solid follows as the size is typed (after a short pause), through the feature's input.
  timer = window.setTimeout(async () => {
    const t = v.trim(), n = parseFloat(t); if (!t || !p.param || (!isNaN(+t) && !(n > 0))) return;
    if (await step("parameters.change", { name: p.param, expression: t })) { if (!isNaN(+t)) setExtrudeD(n); }
    else { const q = extrudePanel(); if (q) setExtrudePanel({ ...q, err: "Not a size the engine can use: a number, or an expression over the parameters." }); }
  }, 180);
};
const nudge = (k: number) => { const p = extrudePanel(); if (!p) return; const n = parseFloat(p.dist) || 0, st = n >= 100 ? 10 : n >= 10 ? 1 : 0.5; if (isNaN(+p.dist)) return; setDist(String(Math.max(st, +(n + k * st).toFixed(3)))); };
const setDir = async (d: Panel["dir"]) => {
  const p = extrudePanel(); if (!p) return;
  if (p.extent && await step("timeline.edit", { feature: p.feature, set: { extent: { ...p.extent, direction: d } } })) { const q = extrudePanel()!; setExtrudePanel({ ...q, dir: d, extent: { ...p.extent, direction: d } }); setExtrudeD(parseFloat(q.dist) || extrudeD()); setExtrudeDir(d); }
};
/** Takes back every step the panel made (the extrusion too). */
const undoAll = async (n: number) => { for (let i = 0; i < n; i++) if (!(await cadRun("edit.undo", {}, true))) return false; return true; };
/** OK: kept as one step. When the panel changed it, the steps are undone and the extrusion is made
 *  again once, as it now is. */
export const okExtrude = async () => {
  clearTimeout(timer);
  const p = extrudePanel(); if (!p) return;
  if (p.changed) {
    if (!(await undoAll(p.steps))) return;
    const t = p.dist.trim();
    if (!(await cadRun("solid.extrude", { distance: isNaN(+t) ? t : +t, direction: p.dir, sketch: p.sketch }))) return;
  }
  setExtrudePanel(null);
};
/** Cancel: as if Extrude had never been pressed. */
export const cancelExtrude = async () => {
  clearTimeout(timer);
  const p = extrudePanel(); if (!p) return;
  if (await undoAll(p.steps)) { setMeshOld(p.mesh); setExtrudePanel(null); }
};

/** The panel over the 3D view. */
export const ExtrudePanel = () => (
  <Show when={extrudePanel()}>{p => (
    <div class="xpanel" onPointerDown={e => e.stopPropagation()} onPointerUp={e => e.stopPropagation()} onWheel={e => { e.stopPropagation(); e.preventDefault(); nudge(e.deltaY < 0 ? 1 : -1); }}>
      <header><b>Extrude</b><small>{p().name} · from {cad()?.sketches.find(s => s.id === p().sketch)?.name ?? "the sketch"}</small></header>
      <label>Distance<span class="xrow"><button class="btn sm" title="Less" onClick={() => nudge(-1)}>−</button>
        <input class="mono" value={p().dist} title="A size in mm, or a parameter or expression (plate_thickness, W / 2)" onInput={e => setDist(e.currentTarget.value)} onKeyDown={e => { if (e.key === "Enter") okExtrude(); if (e.key === "Escape") cancelExtrude(); if (e.key === "ArrowUp") nudge(1); if (e.key === "ArrowDown") nudge(-1); }} ref={el => setTimeout(() => { el.focus(); el.select(); })} />
        <button class="btn sm" title="More" onClick={() => nudge(1)}>+</button><span class="unit">mm</span></span></label>
      <Show when={p().err}><small class="err">{p().err}</small></Show>
      <div class="seg"><For each={[["positive", "Out"], ["negative", "In"], ["symmetric", "Both ways"]] as const}>{([k, l]) => <button classList={{ on: p().dir === k }} onClick={() => setDir(k)}>{l}</button>}</For></div>
      <footer><button class="btn pri sm" onClick={okExtrude}>OK</button>
        <button class="btn sm" onClick={cancelExtrude}>Cancel</button></footer>
    </div>)}</Show>
);
