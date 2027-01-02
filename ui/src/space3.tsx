// 3D frames without three.js (0.2.6): what the members are coloured by, the deflection scale, the
// legend under the 3D view and the plane bar over it. The 3D view itself (view3d.tsx, with
// three.js) is loaded only when a 3D frame is open, so the window starts light.
import { legendFolded, setLegendFolded } from "./store";
import { showMesh } from "./study";
import { Show, createEffect, createMemo, createSignal } from "solid-js";
import { Model, SpaceMember, SpaceResults, SolidResults, num, isSolidA, solidDisp } from "./api";
import { solved, model, spaceRes, solidRes, stale, show, opts, setView, tool, act, setSel } from "./store";
import { defaultLoad, defaultSupport } from "./panels";
import { palette, curField, fieldsFor, rangeOf, ColourBar, shownVals, solidMask, allShown, shownSet, setShownSet, AccLine } from "./parts";
import { fmt, unit, Q } from "./units";
import { setPlane, plane, solid } from "./plane3";
import { C, imbalanceOf } from "./cmds";
import { Icon, MomentLine } from "./ui";
import { dynDialog } from "./steps";
import { LegendHead, MarksToggle } from "./viewline";

export type P3 = [number, number, number];
export const at3 = (m: Model) => new Map(m.nodes.map(n => [n.id, [n.x, n.y, n.z ?? 0] as P3]));

/** The result the members are coloured by. */
export type Q3 = "util" | "n" | "mz" | "my" | "t" | "vy" | "vz" | "d" | "none";
export const Q3S: [Q3, string, Q][] = [["util", "Utilisation", "ratio"], ["n", "Axial force N", "force"], ["mz", "Bending moment Mz (about the strong axis)", "moment"], ["my", "Bending moment My (about the weak axis)", "moment"], ["t", "Torque T", "moment"], ["vy", "Shear Vy", "force"], ["vz", "Shear Vz", "force"], ["d", "Deflection", "len"], ["none", "None", "ratio"]];
export const [q3, setQ3] = createSignal<Q3>("util");
/** What the plates are coloured by (0.4.1). */
export const PQS: [string, string, Q][] = [["vm", "Von Mises stress (worse face)", "stress"], ["umag", "Movement", "len"], ["uy", "Movement in y", "len"], ["mx", "Moment Mx (per length)", "force"], ["my", "Moment My (per length)", "force"], ["mxy", "Twisting moment Mxy", "force"], ["nx", "Membrane force Nx (per length)", "dist"], ["ny", "Membrane force Ny", "dist"], ["nxy", "Membrane shear Nxy", "dist"]];
export const [pq, setPq] = createSignal("vm");
export const plateRange = createMemo((): [number, number] | null => {
  const f = spaceRes()?.plates?.fields.find(x => x.key === pq()); if (!f) return null;
  return f.max - f.min > 1e-12 * Math.max(Math.abs(f.max), Math.abs(f.min), 1e-300) ? [f.min, f.max] : [f.min, f.min + 1];
});

export const span3 = (m: Model) => {
  if (!m.nodes.length) return 1;
  const lo = [0, 1, 2].map(k => Math.min(...m.nodes.map(n => [n.x, n.y, n.z ?? 0][k]))), hi = [0, 1, 2].map(k => Math.max(...m.nodes.map(n => [n.x, n.y, n.z ?? 0][k])));
  return Math.max(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2], 1e-6);
};
export const dlen = (d: P3) => Math.hypot(d[0], d[1], d[2]);
/** How many times the deflections are drawn larger: a round number, as for plane frames. */
export const deform3 = (m: Model, r: SpaceResults) => {
  // Large rotations (0.5.8): the shape as it truly is.
  if (r.path) return show().scale;
  const sv = solved(r), dmax = Math.max(0, ...sv.members.flatMap(mr => mr.d.map(dlen)), ...(sv.plates?.disp.map(dlen) ?? []));
  if (!(dmax > 1e-12 * span3(m))) return 0;
  const f = 0.08 * span3(m) / dmax, p = 10 ** Math.floor(Math.log10(f)), k = f / p;
  return (k >= 5 ? 5 : k >= 2 ? 2 : 1) * p * show().scale;
};
/** A member's values for the chosen result, one per station. */
export const vals = (mr: SpaceMember, q: Q3): number[] => q === "util" ? mr.x.map(() => mr.util) : q === "d" ? mr.d.map(dlen) : q === "none" ? mr.x.map(() => 0) : mr[q];
export const range3 = createMemo((): [number, number] | null => {
  const r = spaceRes(), q = q3(); if (!r || q === "none") return null;
  const v = r.members.flatMap(mr => vals(mr, q)); if (!v.length) return null;
  let lo = Math.min(...v), hi = Math.max(...v);
  if (q === "util") { lo = 0; hi = Math.max(hi, 1); }
  if (hi - lo < 1e-12 * Math.max(Math.abs(hi), Math.abs(lo), 1e-300)) { hi = lo + 1; }
  return [lo, hi];
});

/** Under the 3D view once solved: what colours the members, the deflection scale, equilibrium. */
export const SpaceLegend = () => {
  const r = () => spaceRes(), m = () => model();
  const qd = () => Q3S.find(x => x[0] === q3())!;
  const dmax = () => Math.max(0, ...(r()?.members.flatMap(mr => mr.d.map(dlen)) ?? [0]), ...(r()?.plates?.disp.map(dlen) ?? []));
  const pd = () => PQS.find(x => x[0] === pq())!;
  const cols = () => palette(opts().contours);
  return (
    <Show when={r() && m()}>
      <div class="legend rleg" classList={{ folded: legendFolded() }}><button class="lfold" title={legendFolded() ? "Show the legend" : "Fold the legend away"} onClick={() => setLegendFolded(!legendFolded())}>{legendFolded() ? "▸ Legend" : "▾"}</button>
        <Show when={stale()}><div class="stalebar"><Icon n="info" /> The model changed since it was solved. <button class="btn sm pri" onClick={C.solve}>Solve again (F5)</button></div></Show>
        <LegendHead name={qd()[1].split(" (")[0]} unit={q3() === "util" ? "%" : q3() === "none" ? undefined : unit(qd()[2])} />
        <MomentLine />
        <div><b>Colour by</b><select class="fpick" value={q3()} onChange={e => setQ3(e.currentTarget.value as Q3)}>{Q3S.map(([k, l]) => <option value={k} selected={k === q3()}>{l}</option>)}</select></div>
        <Show when={range3()}>{rg => <span class="cbar"><span class="cb">{cols().map((c, k) => <i style={{ background: c, "--bh": `${Math.max(3, Math.min(13, 160 / cols().length))}px` }}><Show when={k % Math.ceil(cols().length / 4) === 0}><small>{q3() === "util" ? `${num((rg()[0] + (rg()[1] - rg()[0]) * k / cols().length) * 100, 2)}%` : num(+fmt(qd()[2], rg()[0] + (rg()[1] - rg()[0]) * k / cols().length, 3).split(" ")[0].replace("−", "-"), 3)}</small></Show></i>)}<b><small>{q3() === "util" ? `${num(rg()[1] * 100, 2)}%` : num(+fmt(qd()[2], rg()[1], 3).split(" ")[0].replace("−", "-"), 3)}</small></b></span><em>{q3() === "util" ? "" : unit(qd()[2])}</em></span>}</Show>
        <Show when={r()!.slack?.length}><div><b>Slack</b><span>{r()!.slack!.length} tension-only or compression-only member{r()!.slack!.length > 1 ? "s" : ""}, carrying nothing (faint)</span></div></Show>
        <Show when={r()!.plates}><div><b>Plates by</b><select class="fpick plates" value={pq()} onChange={e => setPq(e.currentTarget.value)}>{PQS.map(([k, l]) => <option value={k} selected={k === pq()}>{l}</option>)}</select></div>
          <Show when={plateRange()}>{rg => <span class="cbar"><span class="cb">{cols().map((c, k) => <i style={{ background: c, "--bh": `${Math.max(3, Math.min(13, 160 / cols().length))}px` }}><Show when={k % Math.ceil(cols().length / 4) === 0}><small>{num(+fmt(pd()[2], rg()[0] + (rg()[1] - rg()[0]) * k / cols().length, 3).split(" ")[0].replace("−", "-"), 3)}</small></Show></i>)}<b><small>{num(+fmt(pd()[2], rg()[1], 3).split(" ")[0].replace("−", "-"), 3)}</small></b></span><em>{unit(pd()[2])}</em></span>}</Show></Show>
        <div><b>Deflected shape</b><span>{r()!.path ? <>largest {fmt("len", dmax())} · drawn true to size{show().scale !== 1 ? ` × ${num(show().scale, 3)}` : ""} (large deflection)</> : deform3(m()!, r()!) > 0 ? <>largest {fmt("len", dmax())} · drawn × {num(deform3(m()!, r()!), 3)}</> : "nothing moves: there are no loads"}</span>
          <input type="range" min="0.1" max="5" step="0.1" value={show().scale} onInput={e => C.show({ scale: +e.currentTarget.value })} title="Exaggeration" /></div>
        <Show when={r()!.dynamic?.kind !== "spectrum"} fallback={<div class="eqline"><Icon n="info" /><span>Peak values of the modes combined by {r()!.dynamic!.combined}: no balance to check</span><button class="lnk" onClick={dynDialog}>Modes</button></div>}>
        <div class="eqline" classList={{ bad: imbalanceOf(r()!) > 1e-6 }}><Icon n={imbalanceOf(r()!) > 1e-6 ? "info" : "check"} /><span>{imbalanceOf(r()!) > 1e-6 ? "Reactions do not balance the loads" : r()!.dynamic ? `Equilibrium at t = ${num(r()!.dynamic!.peak_t, 4)} s, inertia included` : "Equilibrium: reactions balance the loads"}</span><button class="lnk" onClick={() => setView("results")}>Details</button></div></Show>
      </div>
    </Show>
  );
};

/** A support or load is being placed on a solid: the line above the view says where it can go. */
export const placingNow = () => model()?.analysis === "solidheat" ? /temp|flux|conv|volt|curr|charge/.test(tool()) : (tool().startsWith("sup:") && !["sup:temperature", "sup:rollerx", "sup:rollery", "sup:spring"].includes(tool())) || ["load:pressure", "load:traction", "load:remote", "ref:rigid", "ref:distributing"].includes(tool()) || tool().startsWith("set:");
/** What a 3D solid is made of, in the line above the view (0.11.15: in that line, not a bar of its own): the mesh, the parts, or the section with Edit Section; and where a support or load being placed can go. */
export const PlaneBar = () => {
  /** Put the support or load being placed on the back or front face of a solid. */
  const onEnd = async (front: boolean) => {
    const t = tool(), [kind, val] = t.startsWith("sup:") ? ["Support", defaultSupport(t.slice(4) === "pinned" ? "fixed" : t.slice(4))] : ["Load", defaultLoad(t.slice(5), false)];
    const o = await act({ Add: { item: { [kind]: { id: 0, at: { on: "end", front }, kind: val } } } });
    if (o?.created.length) setSel(o.created);
  };
  // A solid made with the modelling tools has no section to draw on (0.7.2): always the 3D view.
  createEffect(() => { const m = model(); if (solid() && m && !m.volume && !m.parts?.length && !m.shapes.length && plane() !== "3d") setPlane("3d"); });
  const full = () => (model()?.revolve ?? 0) >= Math.PI * 2 - 1e-9;
  const placing = placingNow;
  return (<>
    <Show when={solid() && model()?.volume && (model()!.volume!.source !== "geometry" || showMesh())}>{(() => { const v = () => model()!.volume!; return <>
      <Show when={v().source === "geometry"} fallback={<><span class="seg"><button class="on" title="The imported mesh in 3D: turn it with the left button, pan with the right, zoom with the wheel">3D</button></span>
      <span class="muted">Imported mesh{v().source ? ` (${v().source})` : ""}: {v().elements.toLocaleString()} {v().kind}, {v().faces.length} faces</span></>}>
        <span class="muted">Meshed from the solids: {v().elements.toLocaleString()} {v().kind}, {v().nodes.toLocaleString()} nodes, {v().faces.length} faces</span></Show>
      <Show when={placing()}><span class="grow" /><span class="muted">Click a face of the mesh to put it on</span></Show>
    </>; })()}</Show>
    <Show when={solid() && !model()?.volume && model()?.parts?.length}>
      <>
        <Show when={model()?.assembly} fallback={<span class="warn small">{model()?.assembly_error ?? "Not meshed"}</span>}>{a => <span class="muted">{model()!.parts!.length} part{model()!.parts!.length === 1 ? "" : "s"}, {a().elements.toLocaleString()} {a().order === 2 ? "10-node" : "4-node"} tetrahedra{a().ties ? `, tied at ${a().ties.toLocaleString()} nodes where they touch` : ""}</span>}</Show>
        <Show when={placing()}><span class="grow" /><span class="muted">Click a face of a part in 3D to put it on</span></Show>
      </>
    </Show>
    <Show when={solid() && !model()?.volume && !model()?.parts?.length && model()?.shapes.length}>
      <>
        <Show when={plane() === "3d"} fallback={<><b>Editing the section</b><span class="muted">it is extruded or turned into the solid when you finish</span><button class="btn sm pri" onClick={() => setPlane("3d")} title="Back to the solid in 3D">Finish Editing</button></>}>
          <span class="muted">{model()?.revolve ? `revolved ${num(model()!.revolve! * 180 / Math.PI, 4)}° about the y axis` : `extruded ${fmt("len", model()?.thickness ?? 0)} along z`}</span>
          <button class="btn sm" onClick={() => setPlane("xy")} title="Change the outline this solid is extruded or turned from (as Edit Sketch does)">Edit Section</button></Show>
        <Show when={placing()}><span class="grow" /><span class="muted">Click a face in 3D, or put it on</span><Show when={!full()}><button class="btn sm" onClick={() => onEnd(false)} title={model()?.revolve ? "The cut face where the turn starts" : "The face at z = 0"}>the back face</button><button class="btn sm" onClick={() => onEnd(true)} title={model()?.revolve ? "The cut face where the turn ends" : "The face at z = thickness"}>the front face</button></Show><span class="muted">or an edge in Section</span></Show>
      </>
    </Show>

  </>);
};

/** The cutting plane through a solved solid (0.3.2): across x, y or z, a fraction of the way
 * across the part; "off" shows the whole part. */
export type CutAxis = "off" | "x" | "y" | "z";
export const [cut, setCut] = createSignal<{ axis: CutAxis; at: number }>({ axis: "off", at: 0.5 });

/** Under the 3D view of a solved 3D solid: the result shown and its colours, the deformed shape,
 * the cutting plane, the equilibrium check. */
export const SolidLegend = () => {
  const r = () => solidRes(), fd = () => curField();
  const fld = () => r()?.fields.find(f => f.key === fd().key);
  const cols = () => palette(opts().contours, fd().reverse);
  const dmax = () => { const x = r(); return x ? Math.max(0, ...solidDisp(x).map(d => Math.hypot(d[0], d[1], d[2]))) : 0; };
  const hot = () => r()?.kind === "solidheat";
  return (
    <Show when={r() && isSolidA(model()?.analysis)}>
      <div class="legend rleg" classList={{ folded: legendFolded() }}><button class="lfold" title={legendFolded() ? "Show the legend" : "Fold the legend away"} onClick={() => setLegendFolded(!legendFolded())}>{legendFolded() ? "▸ Legend" : "▾"}</button>
        <Show when={stale()}><div class="stalebar"><Icon n="info" /> The model changed since it was solved. <button class="btn sm pri" onClick={C.solve}>Solve again (F5)</button></div></Show>
        <LegendHead name={fd().name} unit={unit(fd().q)} />
        <MomentLine />
        <div class="lmax"><span>max {fmt(fd().q, fld()?.max ?? 0)} · min {fmt(fd().q, fld()?.min ?? 0)}</span></div>
        <ColourBar d={fd()} range={fld() ? rangeOf(fd(), shownVals(fld()!.v, r()!.surface.tris, solidMask(r()!.surface))) : null} colours={cols()} edit />
        <Show when={!allShown()}><div class="shownline"><Icon n="view" /><span>Showing {shownSet().name ?? "some pieces"}; the colours span it</span><button class="lnk" onClick={() => setShownSet({ show: null, within: null, name: null })}>Show all</button></div></Show>
        <div><b>Result</b><select class="fpick" value={fd().key} onChange={e => C.show({ field: e.currentTarget.value })}>{fieldsFor(r()!.kind).map(f => <option value={f.key} selected={f.key === fd().key}>{f.name}</option>)}</select></div>
        <Show when={!hot()}><div><b>Deformed shape</b><span>{show().deformed && dmax() > 0 ? <>largest {fmt("len", r()!.fields.find(f => f.key === "umag")!.max)}{r()!.kind === "solid" && (r() as any).large ? ` · drawn true to size${show().scale !== 1 ? ` × ${num(show().scale, 3)}` : ""}` : ""}</> : "off"}</span>
          <input type="range" min="0.1" max="5" step="0.1" value={show().scale} onInput={e => C.show({ scale: +e.currentTarget.value })} title="Exaggeration" /></div></Show>
        <Show when={r()!.volume}><div><b>Cut</b><span class="seg">{/* Shown with Z up (the model is Y up): X is x, Y is the model's z, Z its y. */}{([["off", "Off"], ["x", "X"], ["z", "Y"], ["y", "Z"]] as [CutAxis, string][]).map(([a, l]) => <button classList={{ on: cut().axis === a }} title={a === "off" ? "The whole part" : `A section square to ${l}: the part beyond the plane is hidden and the inside shown, coloured by the result`} onClick={() => setCut({ ...cut(), axis: a })}>{l}</button>)}</span>
          <Show when={cut().axis !== "off"}><input type="range" min="0" max="1" step="0.01" value={cut().at} onInput={e => setCut({ ...cut(), at: +e.currentTarget.value })} title="Where the plane cuts, across the part" /></Show></div></Show>
        <div><b>Mesh</b><span>{model()?.parts?.length ? `${r()!.elements.toLocaleString()} ${r()!.order === 2 ? "10-node" : "4-node"} tetrahedra, ${model()!.parts!.length} parts` : model()?.volume ? `${r()!.elements.toLocaleString()} ${model()!.volume!.kind}, ${model()!.volume!.source === "geometry" ? "from the solids" : "imported"}` : `${r()!.elements.toLocaleString()} ${r()!.order === 2 ? "18-node" : "6-node"} wedges, ${r()!.layers} ${r()!.layers === 1 ? "layer" : "layers"}`}</span></div>
        <MarksToggle />
        <div class="eqline" classList={{ bad: imbalanceOf(r()!) > 1e-6 }}><Icon n={imbalanceOf(r()!) > 1e-6 ? "info" : "check"} /><span>{hot() ? (imbalanceOf(r()!) > 1e-6 ? "Heat in and out do not balance" : "Heat balance: heat in equals heat out") : imbalanceOf(r()!) > 1e-6 ? "Reactions do not balance the loads" : "Equilibrium: reactions balance the loads"}</span><button class="lnk" onClick={() => setView("results")}>Details</button></div>
        <Show when={r()!.kind === "solid" && (r() as SolidResults).accuracy}>{a => <AccLine a={a()} />}</Show>
      </div>
    </Show>
  );
};
