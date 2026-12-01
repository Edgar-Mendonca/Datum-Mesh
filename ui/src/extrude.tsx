// Extrude and Revolve with the solid in view (0.7.2; one step since 0.10.12; 0.10.17, the user:
// a see-through preview until OK, a handle to drag, the regions to use picked in the view, and a
// compact panel). The feature is made at once from the sketch picked (or the last) and rebuilt on
// every change (the distance or angle, the direction or axis, the regions), so it is always ONE
// step of the history: OK keeps it (one Undo takes it back whole) and Cancel leaves no trace.
// The distance may be a number or an expression over the parameters (plate_thickness, W / 2).
import { For, Show, createSignal } from "solid-js";
import { toast } from "./store";
import { Icon } from "./ui";
import { cad, cadRun, extrudeD, setExtrudeD, extrudeDir, setExtrudeDir, revolveA, setRevolveA, revolveAxis, setRevolveAxis, chosenSketch, meshOld, setMeshOld, setSelFeature, type CadScene } from "./cad";

export type FeatureKind = "extrude" | "revolve";
type Dir = "positive" | "negative" | "symmetric";
export type Panel = {
  kind: FeatureKind; sketch: number; name: string;
  /** The distance (mm) for Extrude, the angle (°) for Revolve, as typed. */
  size: string; dir: Dir; axis: "x" | "y";
  /** The regions used, by the engine's index; null: as drawn (a region inside another's hole is a hole). */
  regions: number[] | null;
  /** Whether the feature is in the design now (one step of the history), and its name. */
  made: boolean; feature: string;
  /** The size the feature in the design was made at (0.10.20: the drag stretches the preview from it). */
  built: number | null;
  /** The bodies as they were when the panel opened: the ones made or changed since are the preview. */
  before: string[];
  mesh: boolean; err: string | null;
};
export const [extrudePanel, setExtrudePanel] = createSignal<Panel | null>(null);
/** A body's shape in a few numbers: when it changes, the body is part of the preview. */
export const bodyKey = (b: CadScene["bodies"][number]) => `${b.name}|${b.pos.length}|${b.pos.slice(0, 6).map(v => v.toFixed(3)).join(",")}`;

const params = (p: Panel) => {
  const t = p.size.trim(), v = isNaN(+t) ? t : +t;
  const regions = p.regions ? { profiles: p.regions, exact_regions: true } : {};
  return p.kind === "extrude"
    ? ["solid.extrude", { distance: v, direction: p.dir, sketch: p.sketch, ...regions }] as const
    : ["solid.revolve", { axis: p.axis, angle: v, sketch: p.sketch, ...regions }] as const;
};
let busy = Promise.resolve();
/** Makes the feature again as the panel now says: the last one undone, the new one made. */
const rebuild = (p: Panel) => {
  busy = busy.then(async () => {
    const cur = extrudePanel(); if (!cur) return;
    if (cur.made && !(await cadRun("edit.undo", {}, true))) return;
    const [id, ps] = params(p);
    const ok = await cadRun(id, ps, true);
    const f = ok ? (cad()?.features ?? []).slice(-1)[0] : null;
    const now = extrudePanel(); if (!now) return;
    const t = p.size.trim();
    setExtrudePanel({ ...now, made: ok, built: ok && !isNaN(+t) ? +t : null, feature: f?.name ?? now.feature, err: ok ? null : p.kind === "extrude" ? "The engine cannot make this extrusion: check the distance (a size, or an expression over the parameters) and the regions." : "The engine cannot make this revolution: check the angle, the axis (the sketch must lie on one side of it) and the regions." });
  });
  return busy;
};

/** Opens Extrude (or Revolve) on the sketch picked (or the last): the feature is made at once. */
export const openFeature = async (kind: FeatureKind) => {
  const sk = chosenSketch();
  if (!sk) return toast(kind === "extrude" ? "Draw a sketch first: New Sketch, then a closed shape." : "Draw a sketch first: New Sketch, then a closed shape beside an axis.");
  if (!sk.profiles) return toast(`${sk.name} has no closed region to ${kind}: close the shape.`);
  const p: Panel = { kind, sketch: sk.id, name: sk.name, size: String(kind === "extrude" ? extrudeD() : revolveA()), dir: extrudeDir(), axis: revolveAxis(), regions: null, made: false, built: null, feature: "", before: (cad()?.bodies ?? []).map(bodyKey), mesh: meshOld(), err: null };
  setExtrudePanel(p);
  // 0.10.20: the sketch's card closes, so the view is clear for the preview and its arrow.
  setSelFeature(null);
  await rebuild(p);
};
export const openExtrude = () => openFeature("extrude");
export const openRevolve = () => openFeature("revolve");

/** A change from the panel, the view's handle or a region clicked: kept, and the feature rebuilt
 *  (after a short pause while a size is typed or dragged). */
let timer = 0;
export const changePanel = (ch: Partial<Panel>, wait = 0) => {
  const p = extrudePanel(); if (!p) return;
  const q = { ...p, ...ch, err: null };
  setExtrudePanel(q);
  clearTimeout(timer);
  const go = () => {
    const t = q.size.trim(), n = parseFloat(t);
    if (!t || (!isNaN(+t) && !(n > 0))) return;
    busy = rebuild(extrudePanel() ?? q);
  };
  if (wait) timer = window.setTimeout(go, wait); else go();
  return busy;
};
/** The size shown while the arrow is dragged: the panel follows, the engine waits for the release. */
export const showSize = (v: number) => { const p = extrudePanel(); if (p) setExtrudePanel({ ...p, size: String(v) }); };
/** A region clicked in the view: added to the ones used, or taken out (never the last one). */
export const toggleRegion = (i: number) => {
  const p = extrudePanel(); if (!p) return;
  const cur = usedRegions(p);
  const next = cur.includes(i) ? cur.filter(k => k !== i) : [...cur, i].sort((a, b) => a - b);
  if (!next.length) return toast("At least one region is used: click another region first, then this one to leave it out.");
  const def = usedRegions({ ...p, regions: null });
  changePanel({ regions: JSON.stringify(next) === JSON.stringify(def) ? null : next });
};
/** The regions in use: those picked, or as drawn (every region but those inside another's hole). */
export const usedRegions = (p: Panel) => {
  const rs = cad()?.sketches.find(s => s.id === p.sketch)?.regions ?? [];
  return p.regions ?? rs.map((r, k) => r.material === false ? -1 : k).filter(k => k >= 0);
};
const nudge = (k: number) => {
  const p = extrudePanel(); if (!p || isNaN(+p.size)) return;
  const n = parseFloat(p.size) || 0, st = p.kind === "revolve" ? 15 : n >= 100 ? 10 : n >= 10 ? 1 : 0.5;
  changePanel({ size: String(Math.max(st, +(n + k * st).toFixed(3))) }, 150);
};

/** OK: the feature stays as it is, one step of the history. */
export const okExtrude = async () => {
  clearTimeout(timer); await busy;
  const p = extrudePanel(); if (!p) return;
  if (!p.made) return toast(p.err ?? "Nothing to keep yet.");
  const n = parseFloat(p.size);
  if (!isNaN(+p.size.trim())) { if (p.kind === "extrude") { setExtrudeD(n); setExtrudeDir(p.dir); } else { setRevolveA(n); setRevolveAxis(p.axis); } }
  setExtrudePanel(null);
};
/** Cancel: as if Extrude or Revolve had never been pressed. */
export const cancelExtrude = async () => {
  clearTimeout(timer); await busy;
  const p = extrudePanel(); if (!p) return;
  if (p.made && !(await cadRun("edit.undo", {}, true))) return;
  setMeshOld(p.mesh); setExtrudePanel(null);
};

const DIRS: [Dir, string, string, string][] = [["positive", "Out", "xout", "Out from the sketch plane, along its normal"], ["negative", "In", "xin", "Into the other side of the sketch plane"], ["symmetric", "Both", "xboth", "Half each way"]];

/** The panel over the 3D view: compact (0.10.17, the user). */
export const ExtrudePanel = () => (
  <Show when={extrudePanel()}>{p => {
    const regions = () => cad()?.sketches.find(s => s.id === p().sketch)?.regions ?? [];
    const used = () => usedRegions(p()).length;
    return (
      <div class="xpanel" onPointerDown={e => e.stopPropagation()} onPointerUp={e => e.stopPropagation()} onWheel={e => { e.stopPropagation(); e.preventDefault(); nudge(e.deltaY < 0 ? 1 : -1); }}>
        <header><Icon n={p().kind === "extrude" ? "solid" : "axi"} /><b>{p().kind === "extrude" ? "Extrude" : "Revolve"}</b><small>{p().name}</small>
          <span class="xact"><button class="xok" title="OK: keep it (Enter)" disabled={!p().made} onClick={okExtrude}>✓</button><button class="xno" title="Cancel: leave no trace (Esc)" onClick={cancelExtrude}>✕</button></span></header>
        <div class="xf"><span>{p().kind === "extrude" ? "Distance" : "Angle"}</span>
          <span class="xnum"><input class="mono" value={p().size} title={p().kind === "extrude" ? "A size in mm, or a parameter or expression (plate_thickness, W / 2). Or drag the arrow in the view" : "An angle in degrees (360: all the way round)"}
            onInput={e => changePanel({ size: e.currentTarget.value }, 220)} onKeyDown={e => { if (e.key === "Enter") okExtrude(); if (e.key === "Escape") cancelExtrude(); if (e.key === "ArrowUp") { e.preventDefault(); nudge(1); } if (e.key === "ArrowDown") { e.preventDefault(); nudge(-1); } }} />
            <span class="xspin"><button title="More (↑, or the wheel)" onClick={() => nudge(1)}>▴</button><button title="Less (↓)" onClick={() => nudge(-1)}>▾</button></span></span>
          <i>{p().kind === "extrude" ? "mm" : "°"}</i></div>
        <Show when={p().err}><small class="err">{p().err}</small></Show>
        <Show when={p().kind === "extrude"} fallback={
          <div class="xf"><span>Axis</span><div class="xseg"><For each={["x", "y"] as const}>{k => <button classList={{ on: p().axis === k }} title={`About the sketch's ${k} axis`} onClick={() => changePanel({ axis: k })}>{k.toUpperCase()}</button>}</For></div></div>}>
          <div class="xf"><span>Direction</span><div class="xseg"><For each={DIRS}>{([k, l, , t]) => <button classList={{ on: p().dir === k }} title={t} onClick={() => changePanel({ dir: k })}>{l}</button>}</For></div></div>
        </Show>
        <div class="xf"><span>Regions</span><small class="xreg">{used() === regions().length ? `All ${regions().length}` : `${used()} of ${regions().length}`}{p().regions ? "" : used() < regions().length ? " (as drawn: holes stay open)" : ""}
          <Show when={p().regions}><button class="xlink" title="Back to the regions as drawn" onClick={() => changePanel({ regions: null })}>as drawn</button></Show></small></div>
        <small class="xhint">{regions().length > 1 ? "Click a region in the view to leave it out or take it back. " : ""}{p().kind === "extrude" ? "Drag the arrow to set the distance." : ""} The solid is shown see-through until OK.</small>
      </div>
    );
  }}</Show>
);
