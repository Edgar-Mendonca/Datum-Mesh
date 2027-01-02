// Title bar, quick access toolbar, Tell Me and the ribbon (0.11.15, the mock-ups the user approved):
// eight main tabs (Home · Geometry · Materials · Loads · Mesh · Analysis · View · Help), and tool tabs
// on the right while they apply: Result Tools (Results, Animate) once there are results, Sketch
// Tools (Sketch) while a sketch is open, Shape or Member Tools (Format) on a selection. Copied from Datum Plan's
// ribbon by way of Datum Sim; planned tools are shown dimmed with the release they arrive in.
import { localAxes, setLocalAxes, sectionsOn, setSectionsOn, rawResults, modeOn } from "./store";
import { memberTruss, setMemberTruss, memberPlates, setMemberPlates } from "./cad";
import { hasSolids, meshSolids } from "./study";
import { For, Show, JSX, createSignal, createMemo, createEffect, createRoot, on, onMount, lazy, Suspense } from "solid-js";
const ResultsGroups = lazy(() => import("./resulttools"));
const SketchGroups = lazy(() => import("./sketchtools"));
const AnimateGroups = lazy(() => import("./player").then(k => ({ default: k.AnimateGroups })));
import { holeD, setHoleD, edgeSize, setEdgeSize, sketch, modes, toast, call, out, model, tab, setTab, setBackstage, openMenu, openDialog, closeDialog, theme, setTheme, sel, opts, setOpts, tool, act, results, show, solving, partRes, setSel, setEdgeSel, view, setView } from "./store";
import { C, ALL_CMDS, offered } from "./cmds";
import * as D from "./dialogs";
import * as K from "./sketch";
import { CasePicker, casesDialog } from "./cases";
import { stepsDialog, isNonlinear } from "./steps";
import { Icon, Dialog } from "./ui";
import { PlannedGroups, showPlanned, setShowPlanned } from "./planned";
import { Help, helpCard, helpTopics } from "./help";
import { invoke, Example, isFrame, isSolidA, isSwept } from "./api";
import { onPlane, plateT, setPlateT, setPlane } from "./plane3";
import { parseNum } from "./api";
import { toU, fromU, unit } from "./units";
import { setPlanePick } from "./cad";
import { partsOpen, setPartsOpen, setPopWhat, setInspOpen } from "./panels";
import { planeOff, setPlaneOff, cad3Tool, pick3, TOOLS3, holeD3, setHoleD3, holeDepth, setHoleDepth, fillet3R, setFillet3R, chamfer3D, setChamfer3D, shellT, setShellT, pressD, setPressD, draftA, setDraftA } from "./cad";
import { cad, cadRun, cadQuery, activeSketch, pickTool, ways, newSketch, extrudeDir, setExtrudeDir, revolveAxis, setRevolveAxis } from "./cad";

const GH = "https://github.com/Edgar-Mendonca/Datum-Mesh";

export const B = (p: { i: string; l: string; run?: (e: MouseEvent) => void; big?: boolean; on?: boolean; off?: boolean; dd?: (e: MouseEvent) => void; title?: string; keep?: boolean }) => p.big && p.run && p.dd ? (
  <div class="rbw big splitbig" classList={{ on: p.on }} data-keep={p.keep ? "" : undefined}>
    <button class="rb top" title={p.title ?? p.l} disabled={p.off} onClick={e => p.run!(e)}><Icon n={p.i} /></button>
    <button class="rb bot" title={`${p.l} options`} onClick={e => p.dd!(e)}><span>{p.l}</span><b class="car">▾</b></button>
  </div>
) : (
  <div class="rbw" classList={{ big: p.big }} data-keep={p.keep ? "" : undefined}>
    <button class="rb" classList={{ big: p.big, on: p.on }} disabled={p.off} title={p.title ?? p.l} onClick={e => { if (!p.run) { const b = e.currentTarget; b.dataset.t = b.title; b.title = ""; } (p.run ?? p.dd)?.(e); }} onMouseLeave={e => { const b = e.currentTarget; if (b.dataset.t) { b.title = b.dataset.t; delete b.dataset.t; } }}><Icon n={p.i} />{p.big ? <span>{p.l}{p.dd && !p.run ? " ▾" : ""}</span> : <span>{p.l}</span>}{!p.big && p.dd && !p.run && <b class="car">▾</b>}</button>
    {p.run && p.dd && <button class="rb split" onClick={e => p.dd!(e)}>▾</button>}
  </div>
);
/** A ribbon group. When the ribbon cannot fit, a group folds into one named button that opens
 *  its tools, with their names (0.10.20, the user); Exit and Sizes never fold. */
export const G = (p: { l: string; h?: string; pin?: boolean; children: JSX.Element }) => (
  <div class="grp" data-pin={p.l === "Sizes" || p.l === "Exit" ? "hard" : p.pin ? "soft" : undefined}>
    <div class="items" onClick={e => { if ((e.target as HTMLElement).closest(".rb:not(.split):not(.bot)")) setTimeout(closeFolds); }}>{p.children}</div>
    <button class="gcol" onClick={e => openFold(e.currentTarget.parentElement!)}><span class="gico" /><span>{p.l}</span><b class="car">▾</b></button>
    <div class="cap">{p.l}{p.h && <Help k={p.h} />}</div></div>
);
/** Closes any folded group that is open. */
const closeFolds = () => document.querySelectorAll<HTMLElement>(".ribbon .grp.gopen").forEach(g => { g.classList.remove("gopen"); const it = g.querySelector<HTMLElement>(":scope > .items"); if (it) it.style.cssText = ""; });
/** Opens a folded group's tools under it (fixed, so the ribbon's edge does not clip them). */
const openFold = (g: HTMLElement) => {
  const was = g.classList.contains("gopen"); closeFolds(); if (was) return;
  g.classList.add("gopen");
  const it = g.querySelector<HTMLElement>(":scope > .items")!, r = g.getBoundingClientRect(), rb = g.closest(".ribbon")!.getBoundingClientRect();
  it.style.top = `${rb.bottom}px`; it.style.left = `${r.left}px`;
  requestAnimationFrame(() => { const w = it.getBoundingClientRect().width; if (r.left + w > window.innerWidth - 8) it.style.left = `${Math.max(8, window.innerWidth - 8 - w)}px`; });
};
document.addEventListener("pointerdown", e => { const t = e.target as HTMLElement; if (!t.closest?.(".grp.gopen") && !t.closest?.(".menu")) closeFolds(); }, true);
document.addEventListener("keydown", e => { if (e.key === "Escape") closeFolds(); });
export const S = (p: { children: JSX.Element }) => <div class="stack">{p.children}</div>;
/** A length typed on the ribbon (shown units), kept in metres. */
const Num = (p: { l: string; title: string; v: () => number; set: (v: number) => void }) => (
  <label class="ribnum" title={p.title}>{p.l}<input class="mono" value={toU("len", p.v())} onChange={e => { const v = parseNum(e.currentTarget.value); if (v !== null && v > 0) p.set(fromU("len", v)); else e.currentTarget.value = String(toU("len", p.v())); }} /><span class="unit">{unit("len")}</span></label>
);
const Mo = () => import("./modelling");
/** A planned tool: shown dimmed with the release it arrives in. */
const Planned = (p: { i: string; l: string; v: string; big?: boolean }) => <B i={p.i} l={p.l} big={p.big} off title={`${p.l}: planned for ${p.v}`} />;
/** Element size: automatic, or the current size made coarser or finer. */
const sizeMenu = (e: MouseEvent) => {
  const m = model(); if (!m) return;
  const now = m.mesh.size > 0 ? m.mesh.size : partRes()?.mesh.size ?? 0;
  const at = (f: number) => () => { if (now > 0) C.meshSettings({ size: now * f }); else toastAuto(); };
  openMenu(e, [
    { label: "Automatic", on: m.mesh.size === 0, run: () => C.meshSettings({ size: 0 }) },
    { label: "Coarser (× 2)", run: at(2) }, { label: "Finer (÷ 2)", run: at(0.5) }, { label: "Much finer (÷ 4)", run: at(0.25) },
    "-", { label: "Type a size…", run: () => { setSel([]); setEdgeSel(null); C.toastSize(); } },
  ]);
};
const fm = (e: MouseEvent) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); import("./joints").then(k => k.formulationMenu({ x: r.left, y: r.bottom + 2 })); };
const toastAuto = () => C.mesh().then(() => C.toastSize());
/** A canvas tool: highlighted while it is picked. */
export const T = (p: { i: string; l: string; t: string; big?: boolean; title?: string }) => <B i={p.i} l={p.l} big={p.big} on={tool() === p.t} title={p.title ?? p.l} run={() => C.tool(p.t)} />;

/** A whole number or a length typed on the ribbon, in the sketch's millimetres. */
export const MmNum = (p: { l: string; title: string; v: () => number; set: (v: number) => void; u?: string; int?: boolean }) => (
  <label class="ribnum" title={p.title}>{p.l}<input class="mono" value={p.v()} onChange={e => { const v = parseNum(e.currentTarget.value); if (v !== null && v > 0 && (!p.int || (Number.isInteger(v) && v >= 3))) p.set(v); else e.currentTarget.value = String(p.v()); }} /><span class="unit">{p.u ?? "mm"}</span></label>
);

type Field = [string, string, boolean, () => number, (v: number) => void];
/** The sizes of the 3D tool in use (or of Extrude and Revolve when none is). */
const size3 = (): Field[] => {
  const t = cad3Tool();
  if (t === "hole3") return [["Ø", "mm", false, holeD3, setHoleD3], ["Depth (0: through)", "mm", false, holeDepth, v => setHoleDepth(Math.max(0, v))]];
  if (t === "fillet3") return [["Radius", "mm", false, fillet3R, setFillet3R]];
  if (t === "chamfer3") return [["Distance", "mm", false, chamfer3D, setChamfer3D]];
  if (t === "shell3") return [["Wall", "mm", false, shellT, setShellT]];
  if (t === "draft3") return [["Draft angle", "°", false, draftA, setDraftA]];
  if (t === "press3") return [["Distance", "mm", false, pressD, setPressD]];
  if (t === "g:planeoff") return [["Offset", "mm", false, planeOff, setPlaneOff]];
  return [];
};
const NumIn = (p: { l: string; v: () => number; set: (v: number) => void; u?: string }) => (
  <label class="fld">{p.l}<input class="mono" value={p.v()} onChange={e => { const v = parseNum(e.currentTarget.value); if (v !== null) p.set(v); else e.currentTarget.value = String(p.v()); }} /><span class="unit">{p.u ?? "mm"}</span></label>
);
/** Construct › Offset Plane, then a sketch on it. */
export const offsetPlaneDialog = (from: "XY" | "XZ" | "YZ" = "XY") => {
  const [base, setBase] = createSignal<"XY" | "XZ" | "YZ">(from), [off, setOff] = createSignal(20);
  openDialog(() => <Dialog title="Offset plane" help="sketchplane">
    <div class="row"><span>Parallel to</span><For each={[["XY", "the floor (XY)"], ["XZ", "the front (XZ)"], ["YZ", "the side (YZ)"]] as const}>{([k, l]) => <label class="chk"><input type="radio" name="opb" checked={base() === k} onChange={() => setBase(k)} />{l}</label>}</For></div>
    <div class="row"><NumIn l="Set off by" v={off} set={setOff} /></div>
    <div class="row end"><button class="btn pri" onClick={async () => {
      const r = await cadQuery<any>("construct.plane.offset", { base: base(), offset: off() }); if (!r) return;
      const name = r.name ?? r.plane ?? r.created?.[0] ?? r.id;
      closeDialog(); pick3(null);
      if (await cadRun("sketch.create", { plane: name })) pickTool(ways().Line);
    }}>Sketch on it</button></div>
  </Dialog>);
};

const ST = () => import("./solidtools");
/** Import and export of solids (STEP, IGES, mesh files, DXF; STEP and STL out). */
const SolidImport = () => <G l="Import" h="import"><B big i="import" l="Model File" run={() => import("./solidtools").then(k => k.importStep())} title="Bring in the solids of a STEP, IGES, FreeCAD (.FCStd) or Rhino (.3dm) file, to mesh and analyse (▾: a mesh file, or a DXF section)"
              dd={e => openMenu(e, [{ label: "STEP, IGES, FreeCAD or Rhino file (solids)…", run: () => import("./solidtools").then(k => k.importStep()) }, ...([["coordinates in millimetres", 1e-3], ["coordinates in metres", 1], ["coordinates in inches", 0.0254]] as [string, number][]).map(([l, u]) => ({ label: `Mesh file, ${l} (.msh, .inp)…`, run: () => C.importMesh(u as number) })), { label: "DXF section (extruded)…", run: K.importDxf }])} />
            <S><B i="export" l="Export" dd={e => openMenu(e, [{ label: "STEP file (solids)…", run: () => import("./solidtools").then(k => k.exportCad("step")) }, { label: "STL file (surface triangles)…", run: () => import("./solidtools").then(k => k.exportCad("stl")) }])} title="Save the solids as a STEP or STL file for other programs" /></S></G>;
/** 0.7.1: the geometry engine's tools on the Geometry ribbon of a 3D solid (0.11.15: the sketcher's
 * own tools are on Sketch Tools › Sketch): New Sketch on a plane, Create, Primitives, Modify, Arrange,
 * Parts (the Assembly tab's, 0.10.19), Construct, Inspect, the sizes of the tool in use, Edit. */
const CadSolidGroups = () => <>
  <G l="Sketch" h="sketchplane"><B big i="sketch" l="New Sketch" run={() => { pick3(null); setPlanePick(true); }} title="Start a sketch: click a plane at the origin or a flat face of a solid (▾: a named plane, or a plane set off from one)"
    dd={e => openMenu(e, [...([["On the floor (XY)", "XY"], ["On the front (XZ)", "XZ"], ["On the side (YZ)", "YZ"]] as const).map(([l, pl]) => ({ label: l, run: () => { pick3(null); newSketch(pl); } })),
      ...(cad()?.planes ?? []).map(({ name: n }) => ({ label: `On ${n}`, run: () => { pick3(null); newSketch({ named: n }); } })),
      { label: "On a face of a solid…", run: () => pick3("sketchface") }, { label: "On an offset plane…", run: offsetPlaneDialog }])} /></G>
  <G l="Create" pin><B big i="extrude" l="Extrude" run={() => { pick3(null); import("./extrude").then(k => k.openExtrude()); }} title="Extrude the sketch selected in the tree (or the last one) into a solid; the panel sets distance and direction (▾: which way it starts)"
      dd={e => openMenu(e, ([["Out of the sketch", "positive"], ["Into it", "negative"], ["Both ways evenly", "symmetric"]] as const).map(([l, k]) => ({ label: l, on: extrudeDir() === k, run: () => setExtrudeDir(k) })))} />
    <B big i="revolve" l="Revolve" run={() => { pick3(null); import("./extrude").then(k => k.openRevolve()); }} title="Turn the sketch selected in the tree (or the last one) about one of its axes into a solid (▾: which axis it starts with)"
      dd={e => openMenu(e, (["x", "y"] as const).map(k => ({ label: `Revolve about the sketch's ${k} axis`, on: revolveAxis() === k, run: () => setRevolveAxis(k) })))} />
    <S><B i={TOOLS3.hole3.icon} l="Hole" on={cad3Tool() === "hole3"} run={() => pick3("hole3")} title={TOOLS3.hole3.hint} />
      <B i="sweep" l="Sweep" run={() => { pick3(null); ST().then(k => k.sweepDialog()); }} title="Carry a closed profile along a path drawn in another sketch (pipes, rails, springs)" />
      <B i="loft" l="Loft" run={() => { pick3(null); ST().then(k => k.loftDialog()); }} title="A solid through closed sections drawn on different planes (a square base to a round top)" /></S></G>
  <G l="Primitives" h="modelling"><B big i="box" l="Box" run={() => import("./primitives").then(k => k.primitiveDialog("box"))} title="A box: its corner and its length, width and height (▾: a cylinder, cone or sphere)" dd={e => openMenu(e, ([["cylinder", "Cylinder"], ["cone", "Cone"], ["sphere", "Sphere"]] as const).map(([k, l]) => ({ label: `${l}…`, icon: k, run: () => import("./primitives").then(m => m.primitiveDialog(k)) })))} />
    <S><B i="combine" l="Combine" run={() => import("./primitives").then(k => k.combineDialog())} title="Join, cut or intersect solids" /></S></G>
  <G l="Modify"><S><For each={["fillet3", "chamfer3", "shell3"]}>{k => <B i={TOOLS3[k].icon} l={TOOLS3[k].label} on={cad3Tool() === k} run={() => pick3(k)} title={TOOLS3[k].hint} />}</For></S>
    <S><B i={TOOLS3.draft3.icon} l={TOOLS3.draft3.label} on={cad3Tool() === "draft3"} run={() => pick3("draft3")} title={TOOLS3.draft3.hint} />
      <B i={TOOLS3.press3.icon} l={TOOLS3.press3.label} on={cad3Tool() === "press3"} run={() => pick3("press3")} title={TOOLS3.press3.hint} />
      <B i="split" l="Split" run={() => { pick3(null); ST().then(k => k.splitDialog()); }} title="Cut a solid in two by a plane: each piece a solid of its own" /></S></G>
  <G l="Arrange" pin><S><B i="move" l="Move / Copy" run={() => ST().then(k => k.moveDialog())} title="Move, turn or copy solids" />
    <B i="mirror" l="Mirror" run={() => ST().then(k => k.mirrorDialog())} title="Mirror solids in a plane, as a copy (or joined)" />
      <B i="pattern" l="Pattern" run={() => ST().then(k => k.patternDialog())} title="Copies of solids in rows and columns, or round an axis" /></S></G>
  <PartsGroup asm />
  <G l="Inspect" h="modelling"><S><B i="measure" l="Measure" on={cad3Tool() === "measure3"} run={() => pick3("measure3")} title={TOOLS3.measure3.hint} />
    <B i="massprops" l="Mass" run={() => ST().then(k => k.massDialog())} title="Each solid's volume, area, centre of mass and mass" />
      <B i="fx" l="Parameters" run={() => ST().then(k => k.parametersDialog())} title="Named sizes (W = 40) that dimensions and features can use" /></S></G>
  <SolidImport />
  <Show when={size3().length}><G l="Sizes"><S><For each={size3()}>{f => <MmNum l={f[0]} u={f[1]} int={f[2]} title={f[0]} v={f[3]} set={f[4]} />}</For></S></G></Show>
  <G l="Edit"><S><B i="undo" l="Undo" off={!cad()?.undo} run={() => cadRun("edit.undo")} title="Undo the last change to the solids" /><B i="redo" l="Redo" off={!cad()?.redo} run={() => cadRun("edit.redo")} title="Redo" /><B i="select" l="Select" on={!cad3Tool()} run={() => pick3(null)} title="Pick faces, edges and solids (Esc)" /></S></G>
</>;

/** Parts (0.11.15: the Assembly tab's, now a group on Geometry): a new part sketched on a plane, the
 *  parts moved, turned or patterned, and the standard parts (bolts, nuts, washers, pins). */
const PartsGroup = (p: { asm?: boolean }) => <G l="Parts" h="parts" pin><B big i="newpart" l="New Part" run={() => import("./sketchmode").then(k => k.newSketch())} title="Pick a plane and sketch a new part on it; then extrude or revolve it" />
  <S><B i="bolt" l="Standard Parts" on={partsOpen()} run={() => setPartsOpen(!partsOpen())} title="Standard parts: bolts, nuts, washers and pins, ready to drop into a 3D model" />
    <Show when={p.asm}><B i="assembly" l="Assembly" on={cad3Tool()?.startsWith("g:")} dd={e => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); import("./asmtools").then(k => openMenu({ x: r.left, y: r.bottom + 2 }, k.asmItems())); }} title="Reference planes, axes and points; split, delete or replace a face; overlaps, the exploded view and repair" /></Show></S>
</G>;

/** Tell Me / command search (Ctrl+K). */
export const palette = () => openDialog(() => {
  const [q, setQ] = createSignal(""), [k, setK] = createSignal(0);
  const list = createMemo(() => { const s = q().toLowerCase(); return ALL_CMDS.filter(c => offered(c[0]) && c[0].toLowerCase().includes(s)).slice(0, 14); });
  const go = (i: number) => { const c = list()[i]; if (c) { closeDialog(); setTimeout(() => c[1]()); } };
  let input!: HTMLInputElement;
  onMount(() => input.focus());
  return (
    <div class="ov top" onMouseDown={e => e.target === e.currentTarget && closeDialog()}>
      <div class="pal">
        <input ref={input} placeholder="Tell me what you want to do" value={q()} onInput={e => { setQ(e.currentTarget.value); setK(0); }}
          onKeyDown={e => { if (e.key === "ArrowDown") { e.preventDefault(); setK(Math.min(list().length - 1, k() + 1)); } else if (e.key === "ArrowUp") { e.preventDefault(); setK(Math.max(0, k() - 1)); } else if (e.key === "Enter") { e.preventDefault(); go(k()); } else if (e.key === "Escape") closeDialog(); }} />
        <div class="pl"><For each={list()}>{(c, i) => <button classList={{ on: i() === k() }} onMouseEnter={() => setK(i())} onClick={() => go(i())}><span>{c[0]}</span>{c[2] && <kbd>{c[2]}</kbd>}</button>}</For></div>
      </div>
    </div>
  );
});

const ANALYSIS_NAMES: Record<string, string> = { frame: "2D frame", space: "3D frame", stress: "plane stress", strain: "plane strain", axi: "axisymmetric", heat: "heat", solid: "3D solid", solidheat: "3D heat" };
/** The file's name as saved (with .dmesh), or the model's name before it is. */
const fileName = (o: { path: string | null; m: { name: string } }) => o.path ? o.path.split(/[\\/]/).pop()! : o.m.name;
export const TitleBar = (p: { update: string | null }) => (
  <header class="top">
    <div class="bar">
      <div class="qat">
        <img src="logo.svg" alt="" class="logo" /><b class="appname">Datum Mesh</b>
        <button title="New (Ctrl+N)" onClick={() => setBackstage("home")}><Icon n="new" /></button>
        <button title="Open (Ctrl+O)" onClick={() => C.open()}><Icon n="open" /></button>
        <button title="Save (Ctrl+S)" onClick={() => C.save()}><Icon n="save" /></button>
        <button title="Undo (Ctrl+Z)" disabled={!out()?.undo} onClick={C.undo}><Icon n="undo" /></button>
        <button title="Redo (Ctrl+Y)" disabled={!out()?.redo} onClick={C.redo}><Icon n="redo" /></button>
        <button title="Print (Ctrl+P)" onClick={C.print}><Icon n="print" /></button>
      </div>
      {/* 0.10.2 (the mock-ups): the file, then what it is: its analysis, whether nonlinear, its units. */}
      <div class="title"><Show when={out()} fallback="Datum Mesh">{o => <><b>{fileName(o())}{o().dirty ? " •" : ""}</b><span class="tsub"> · {ANALYSIS_NAMES[o().m.analysis] ?? o().m.analysis} · {(o().m as { steps?: { kind: string }[] }).steps?.some(s => /heattime|coupled/.test(s.kind)) ? "in time" : (o().m as { steps?: { kind: string }[] }).steps?.some(s => !/^(linear|current|electrostatic|joule)/.test(s.kind)) ? "nonlinear" : "linear"} · {o().m.units === "US" ? "US" : "SI"}</span></>}</Show></div>
      <button class="search" onClick={palette} title="Search commands, models and help (Ctrl+K)"><Icon n="search" /><span>Search commands, models, help</span><kbd>Ctrl+K</kbd></button>
      <Show when={p.update}><button class="upd" onClick={() => setBackstage("about")}>Update {p.update} available</button></Show>
      <button class="theme" title="Theme: Auto follows Windows" onClick={() => setTheme(theme() === "auto" ? "light" : theme() === "light" ? "dark" : "auto")}>Theme · {theme()}</button>
    </div>
    {/* A tab clicked with the mouse takes no focus (the real app drew a ring round it); the keyboard still reaches every tab. */}
    <nav class="tabs" onMouseDown={e => { if ((e.target as HTMLElement).closest("button")) e.preventDefault(); }}>
      <button class="file" onClick={() => setBackstage("home")}>File</button>
      {/* 0.11.15 (the mock-ups the user approved): eight main tabs; the rest are tool tabs on the right, shown while they apply. */}
      <For each={MAIN_TABS()}>{([k, l]) => <button data-tab={k} classList={{ on: tab() === k }} onClick={() => setTab(k)}>{l}</button>}</For>
      <Show when={hasResults()}><div class="ctxgrp" data-ctx="results"><small>Result Tools</small><span><button data-tab="results" classList={{ on: tab() === "results" }} onClick={() => setTab("results")}>Results</button><Show when={canAnimate()}><button data-tab="animate" classList={{ on: tab() === "animate" }} onClick={() => setTab("animate")}>Animate</button></Show></span></div></Show>
      <Show when={sketching()}><div class="ctxgrp sk" data-ctx="sketch"><small>Sketch Tools</small><span><button data-tab="sketch" classList={{ on: tab() === "sketch" }} onClick={() => setTab("sketch")}>Sketch</button></span></div></Show>
      <Show when={fmtKind()}><div class="ctxgrp" data-ctx="format"><small>{fmtKind() === "shape" ? "Shape Tools" : "Member Tools"}</small><span><button data-tab="format" classList={{ on: tab() === "format" }} onClick={() => setTab("format")}>Format</button></span></div></Show>
    </nav>
  </header>
);

/** The main tabs (0.11.15): the steps of the work, then View and Help. Mesh is left out where
 *  nothing is meshed (frames); a heat model's Loads tab keeps its name, Temperatures & Heat. */
const MAIN_TABS = (): [string, string][] => { const a = model()?.analysis; const heat = a === "heat" || a === "solidheat";
  return [["home", "Home"], ["geometry", "Geometry"], ["properties", "Materials"], ["loads", heat ? "Temperatures & Heat" : "Loads"],
    ...(isFrame(a) ? [] : [["mesh", "Mesh"] as [string, string]]), ["solve", "Analysis"], ["view", "View"], ["help", "Help"]]; };
/** Result Tools show once there are results (a solve, or natural frequencies or buckling). */
const hasResults = () => !!rawResults() || !!modes();
/** Animate, while there is something to play: not a steady heat result (heat in time plays) nor a
 *  response spectrum's peaks, which are not a motion (its modes play). */
const canAnimate = () => { const r = rawResults() as { kind?: string; frames?: { at: number[] }; dynamic?: { kind: string } } | null;
  return (modeOn() && !!modes()) || (!!r && (!/heat/.test(r.kind ?? "") || (r.frames?.at.length ?? 0) > 1) && r.dynamic?.kind !== "spectrum"); };
/** Sketch Tools show while a sketch is open: the sketcher's, or a plane sketch of a part or frame. */
const sketching = () => !!sketch() || !!activeSketch();
/** Older names of tabs that are now groups elsewhere (0.11.15). */
const MOVED: Record<string, string> = { assembly: "geometry", interactions: "loads", tools: "properties" };
/** Opens a ribbon tab by its id (home, geometry, properties, loads, mesh, solve, view, help; results,
 *  animate and sketch while they are shown): for the rail and the tree. */
export const openTab = (id: string) => setTab(MOVED[id] ?? id);
/** The tab to show when the one picked no longer applies (results cleared, the sketch finished…). */
const fallback = (t: string): string | null => {
  if (MOVED[t]) return MOVED[t];
  if ((t === "results" || t === "animate") && !hasResults()) return "solve";
  if (t === "animate" && !canAnimate()) return "results";
  if (t === "sketch" && !sketching()) return "geometry";
  if (t === "mesh" && isFrame(model()?.analysis)) return "geometry";
  if (t === "format" && !fmtKind()) return "home";
  return null;
};

/** What the Format tab works on: the selected shapes or members. */
const fmtKind = () => {
  const m = model(), s = new Set(sel()); if (!m || !s.size) return null;
  if (m.shapes.some(x => s.has(x.id))) return "shape";
  if (m.members.some(x => s.has(x.id))) return "member";
  return null;
};

/** Shrinks the ribbon in steps instead of scrolling sideways (FAMILY §6). */
const fitRibbon = (el: HTMLElement) => {
  const fit = () => {
    // 0.10.3: planned groups never shrink: those that do not fit go, from the right, into More
    // planned ▾; the working tools then shrink as before.
    const gs = [...el.querySelectorAll<HTMLElement>(":scope > .grp:not(.planned)")];
    const ps = [...el.querySelectorAll<HTMLElement>(":scope > .grp.planned:not(.pmore)")], more = el.querySelector<HTMLElement>(":scope > .grp.pmore");
    el.dataset.fit = "0"; closeFolds(); gs.forEach(g => { delete g.dataset.fit; delete g.dataset.col; }); ps.forEach(g => delete g.dataset.hide);
    if (more) more.dataset.hide = "";
    const over = () => el.scrollWidth > el.clientWidth + 1;
    if (!over()) return;
    if (more) delete more.dataset.hide;
    let hidden = 0;
    for (let i = ps.length - 1; i >= 0 && over(); i--) { ps[i].dataset.hide = ""; hidden += ps[i].querySelectorAll("button[data-planned]").length; }
    if (more) { if (!hidden) more.dataset.hide = ""; const n = more.querySelector(".pv"); if (n) n.textContent = String(hidden); }
    if (!over()) return;
    // 0.10.20 (the user: names could not be seen): tighter, then smaller names, then whole groups
    // fold, from the right, into one named button each. A name is never hidden.
    el.dataset.fit = "1";
    for (let i = gs.length - 1; i >= 0 && over(); i--) gs[i].dataset.fit = "2";
    // Groups the work leans on (pin: the sketch's Create and Constrain) fold only after the others;
    // Exit and Sizes never fold.
    const fold = (g: HTMLElement) => {
      g.dataset.col = "";
      const ico = g.querySelector(":scope > .gcol .gico"), first = g.querySelector(":scope > .items svg");
      if (ico && first && !ico.firstChild) ico.appendChild(first.cloneNode(true));
    };
    for (let i = gs.length - 1; i >= 0 && over(); i--) if (!gs[i].hasAttribute("data-pin")) fold(gs[i]);
    for (let i = gs.length - 1; i >= 0 && over(); i--) if (gs[i].dataset.pin === "soft") fold(gs[i]);
  };
  new ResizeObserver(fit).observe(el);
  new MutationObserver(() => requestAnimationFrame(fit)).observe(el, { childList: true, subtree: false });
};

const exampleMenu = async (e: MouseEvent) => {
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
  const list = await invoke<Example[]>("examples_list").catch(() => [] as Example[]);
  // 0.6.1: the blank models, then each heading of File › Examples as a submenu.
  const groups: string[] = [];
  for (const x of list) if (x.group && x.group !== "Blank" && !groups.includes(x.group)) groups.push(x.group);
  openMenu({ x: r.left, y: r.bottom + 2 }, [
    ...list.filter(x => (x.group ?? "Blank") === "Blank").map(x => ({ label: x.name, run: () => C.newModel(x.id) })),
    "-",
    ...groups.map(g => ({ label: g, sub: list.filter(x => x.group === g).map(x => ({ label: x.name, run: () => C.newModel(x.id) })) })),
    "-",
    { label: "All examples, with what each shows…", run: () => setBackstage("examples") },
  ]);
};

/** Join the selected members where they cross (crossing members are otherwise left apart). */
const joinCrossings = () => { const m = model()!, s = new Set(sel()), ids = m.members.filter(b => s.has(b.id)).map(b => b.id); if (ids.length < 2) return toast("Select two or more members that cross."); act({ JoinCrossings: { ids } }).then(o => o && toast(`Joined at ${o.created.length} ${o.created.length === 1 ? "crossing" : "crossings"}.`, true)); };
/** Format: the selected shapes or members, all at once. */
const formatShapes = (f: (s: any) => object) => { const m = model()!, s = new Set(sel()); act({ Batch: m.shapes.filter(x => s.has(x.id)).map(x => ({ Set: { item: { Shape: { ...x, ...f(x) } } } })) }); };
const formatMembers = (f: (s: any) => object) => { const m = model()!, s = new Set(sel()); act({ Batch: m.members.filter(x => s.has(x.id)).map(x => ({ Set: { item: { Member: { ...x, ...f(x) } } } })) }); };

/** Sketch tools on the selected shapes (Geometry and Format tabs). */
/** The shapes a sketch is drawn with (plane parts, and a part's sketch, 0.6.2). */
export const SketchDraw = () => <>
          <G l="Shapes" h="shapes"><T big i="rect" l="Rectangle" t="rect" /><S><T i="circle" l="Circle" t="circle" /><T i="poly" l="Polygon" t="poly" /></S></G>
          <G l="Holes" h="holes"><S><T i="hrect" l="Rectangular Hole" t="hrect" /><T i="hcircle" l="Round Hole" t="hcircle" /></S></G>
          <G l="Ready-made" h="sketch"><S><B i="slot" l="Slot…" run={() => K.makeShape("slot")} /><B i="rrect" l="Rounded Rectangle…" run={() => K.makeShape("rounded")} /><B i="ngon" l="Regular Polygon…" run={() => K.makeShape("polygon")} /></S></G>
          <SketchTools />
</>;

/** Plates drawn on a plane of a 3D frame (0.4.1). */
export const FramePlates = () => <G l="Plates" h="plates"><T big i="plate" l="Plate" t="rect" title="Draw a rectangular plate on this plane: click two corners" /><S><T i="polyplate" l="Polygon Plate" t="poly" /><T i="roundplate" l="Round Plate" t="circle" /><T i="opening" l="Opening" t="hrect" title="Cut a rectangular opening out of the plates on this plane" /></S>
            <S><label class="ribnum" title="Thickness of the plates drawn next (each plate's own is in the Inspector)">Thickness<input class="mono" value={toU("len", plateT())} onChange={e => { const v = parseNum(e.currentTarget.value); if (v !== null && v > 0) setPlateT(fromU("len", v)); else e.currentTarget.value = String(toU("len", plateT())); }} /><span class="unit">{unit("len")}</span></label></S></G>;

const SketchTools = () => <>
  <G l="Combine" h="sketch"><S><B i="union" l="Union" run={() => K.combine("union")} title="Join the two selected shapes into one" /><B i="subtract" l="Subtract" run={() => K.combine("subtract")} title="Cut the second selected shape out of the first" /><B i="intersect" l="Intersect" run={() => K.combine("intersect")} title="Keep only where the two selected shapes overlap" /></S></G>
  <G l="Modify" h="sketch"><S><B i="roundcorners" l="Round Corners…" run={() => K.corners(true)} title="Fillet: round corners of the selected polygon" /><B i="bevelcorners" l="Bevel Corners…" run={() => K.corners(false)} title="Chamfer: bevel corners of the selected polygon" /><B i="offset" l="Offset…" run={K.offset} title="A new outline parallel to the selected shape's" /></S>
    <S><B i="linpattern" l="Linear Pattern…" run={() => K.pattern(false)} title="Copies of the selected shapes in a row" /><B i="cpattern" l="Circular Pattern…" run={() => K.pattern(true)} title="Copies of the selected shapes around a centre" /></S></G>
</>;

/** A 3D solid swept from a section (its shapes), or modelled with the sketch and features (its
 *  solids in the geometry engine, or nothing yet); a model can be both. */
const swept = () => !!model()?.shapes.length;
const modelled = () => !model()?.shapes.length || !!cad()?.bodies.length;
/** A solid swept from a section (0.11.15): the section's tools, how it is swept, and a way to start
 *  modelling; with modelled solids too, the section's tools in one group. */
const SweptGroups = (p: { both: boolean }) => {
  const card = () => { setSel([]); setPopWhat("model"); setInspOpen(true); };
  return <>
    <Show when={!p.both}><G l="Sketch" h="sketchplane"><B big i="sketch" l="New Sketch" run={() => { pick3(null); setPlanePick(true); }} title="Start a modelled solid beside the section: click a plane at the origin, sketch, then Extrude" /></G></Show>
    <G l="Section" h="solid"><B big i="sketchout" l="Edit Section" run={() => setPlane("xy")} title="Change the outline the solid is extruded or turned from: the section, square on" />
      <S><B i="extrude" l="Extrude or Revolve…" run={card} title="How far the section is extruded, or the angle it is turned through: the model's card" />
        <B i="solid" l="3D View" run={() => setPlane("3d")} title="Back to the solid in 3D" /></S>
      <Show when={p.both}><S><B i="rect" l="Shapes" dd={e => openMenu(e, [{ label: "Rectangle", run: () => C.tool("rect") }, { label: "Circle", run: () => C.tool("circle") }, { label: "Polygon", run: () => C.tool("poly") }, { label: "Rectangular Hole", run: () => C.tool("hrect") }, { label: "Round Hole", run: () => C.tool("hcircle") }, "-", { label: "Slot…", run: () => K.makeShape("slot") }, { label: "Rounded Rectangle…", run: () => K.makeShape("rounded") }, { label: "Regular Polygon…", run: () => K.makeShape("polygon") }])} title="Draw the section's shapes and holes" />
        <B i="union" l="Section Tools" dd={e => openMenu(e, [{ label: "Union", run: () => K.combine("union") }, { label: "Subtract", run: () => K.combine("subtract") }, { label: "Intersect", run: () => K.combine("intersect") }, "-", { label: "Round Corners…", run: () => K.corners(true) }, { label: "Bevel Corners…", run: () => K.corners(false) }, { label: "Offset…", run: K.offset }, { label: "Linear Pattern…", run: () => K.pattern(false) }, { label: "Circular Pattern…", run: () => K.pattern(true) }])} title="Combine the section's shapes, round or bevel corners, offset, pattern" /></S></Show></G>
    <Show when={!p.both}><SketchDraw /></Show>
    <Show when={!p.both}><SolidImport /></Show>
  </>;
};

export const Ribbon = () => {
  const m = () => model();
  const frame = () => isFrame(m()?.analysis), heat = () => m()?.analysis === "heat" || m()?.analysis === "solidheat", sp = () => m()?.analysis === "space", solid3 = () => isSolidA(m()?.analysis);
  return (
    <section class="ribbon" ref={fitRibbon}>
      <Show when={tab() === "home"}>
        <G l="Model" h="analysis"><S><B i="frame" l="Frame or truss" on={m()?.analysis === "frame"} run={() => C.analysis("frame")} /><B i="pstress" l="Plane stress" on={m()?.analysis === "stress"} run={() => C.analysis("stress")} /></S>
          <S><B i="pstrain" l="Plane strain" on={m()?.analysis === "strain"} run={() => C.analysis("strain")} /><B i="heat" l="Heat conduction" on={m()?.analysis === "heat"} run={() => C.analysis("heat")} /></S>
          <S><B i="axi" l="Axisymmetric" on={m()?.analysis === "axi"} run={() => C.analysis("axi")} title="Axisymmetric: draw the half-section right of the y axis; it is turned a full circle about it (vessels, shafts, discs)" /><B i="space" l="3D Frame" on={sp()} run={() => C.analysis("space")} title="3D frames and trusses: members bend both ways and twist; drawn on planes, seen in 3D" /></S>
          <S><B i="solid" l="3D Solid" on={m()?.analysis === "solid"} run={() => C.analysis("solid")} title="3D solids: the part's section extruded along z or revolved about y, solved in 3D for stress and vibration" /><B i="heat3" l="3D Heat" on={m()?.analysis === "solidheat"} run={() => C.analysis("solidheat")} title="Heat conduction in a 3D solid, extruded or revolved: temperatures and heat flow in 3D" /></S></G>
        <G l="Units" h="units"><S><B i="units" l={frame() ? "SI: m, kN" : "SI: mm, N, MPa"} on={m()?.units === "SI"} run={() => C.units("SI")} /><B i="unitsus" l={frame() ? "US: ft, kip" : "US: in, lbf, ksi"} on={m()?.units === "US"} run={() => C.units("US")} /></S></G>
        <G l="Select" h="select"><T big i="select" l="Select" t="select" /><S><B i="all" l="Select All" run={C.selectAll} /><B i="del" l="Delete" run={C.del} off={!sel().length} /></S></G>
        <G l="Examples" h="examples"><B big i="open" l="Examples" dd={exampleMenu} /></G>
        <G l="Solve" h="solve"><B big i="solve" l="Solve" run={C.solve} off={solving()} title="Solve the model (F5)" /></G>
      </Show>
      <Show when={tab() === "sketch"}><Suspense><SketchGroups /></Suspense></Show>
      <Show when={tab() === "geometry"}>
        <Show when={activeSketch()}><G l="Sketch" h="sketchplane"><B big i="sketchtab" l="Back to the Sketch" run={() => setTab("sketch")} title="A sketch is open: its tools are on Sketch Tools › Sketch (Finish Sketch there, or Cancel)" /></G></Show>
        <Show when={frame()} fallback={<>
          {/* 0.11.15: only the tools the solid's kind takes: a modelled solid its features, a solid swept from a section its section tools (both: the section in one group). */}
          <Show when={isSolidA(m()?.analysis) && !m()?.parts?.length && modelled()}><CadSolidGroups /></Show>
          <Show when={isSolidA(m()?.analysis) && !m()?.parts?.length && swept()}><SweptGroups both={modelled()} /></Show>
          <Show when={isSolidA(m()?.analysis) && m()?.parts?.length}>
            <G l="Features" h="modelling"><B big i="extrude" l="Extrude" run={() => Mo().then(k => k.editSweep())} title="Extrude or revolve the selected part, with a preview: how far, and which way" />
              <S><T i="hole3" l="Hole" t="hole3" title="Click a part's front or back face: a round hole right through it" /><T i="fillet" l="Fillet" t="fillet3" title="Click a part near an edge along its depth: the edge is rounded" /><T i="chamfer" l="Chamfer" t="chamfer3" title="Click a part near an edge along its depth: the edge is bevelled" /></S>
              <S><Num l="Ø" title="Diameter of the holes made next" v={holeD} set={setHoleD} /><Num l="Size" title="Radius of the next fillet, or how much the next chamfer cuts off each side" v={edgeSize} set={setEdgeSize} /></S>
              <B big i="cutpart" l="Cut" run={() => Mo().then(k => k.cutParts())} title="Cut the selected part right through another: its outlines become holes there" /></G>
            <PartsGroup />
            <G l="Arrange" h="modelling"><S><B i="moveparts" l="Move or Copy…" run={() => Mo().then(k => k.moveParts())} title="Move the selected parts, or copy them in a row" /><B i="turnparts" l="Turn or Pattern…" run={() => Mo().then(k => k.turnParts())} title="Turn the selected parts about an axis, or copy them round it" /><B i="mirror" l="Mirror…" run={() => Mo().then(k => k.mirrorParts())} title="Mirror the selected parts in a plane" /></S></G>
          </Show>
          <Show when={!isSolidA(m()?.analysis) && !activeSketch()}><G l="Sketcher" h="sketchplane"><B big i="sketchout" l="Sketch the Outline" run={() => import("./cad").then(k => k.openOutline())} title="Draw the part's outline and holes with the sketcher: dimensions, constraints, sizes typed as you draw. Finish Sketch makes them the part (supports and loads follow their edges)" /></G></Show>
          <Show when={!isSolidA(m()?.analysis) && !activeSketch()}><SketchDraw /></Show>
          <Show when={!activeSketch() && isSolidA(m()?.analysis) && !!m()?.parts?.length}><SolidImport /></Show>
          <Show when={!activeSketch() && !isSolidA(m()?.analysis)}><G l="Import" h="import"><B big i="dxf" l="DXF" run={K.importDxf} title="Import a section drawn in CAD (ASCII DXF): its closed outlines become shapes and holes" /><B big i="importmesh" l="Mesh" dd={(e: MouseEvent) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); openMenu({ x: r.left, y: r.bottom + 2 }, [["Coordinates in millimetres", 1e-3], ["Coordinates in metres", 1], ["Coordinates in inches", 0.0254]].map(([l, u]) => ({ label: `${l} (.msh, .inp)…`, run: () => C.importMesh(u as number) }))); }} title="A part of any shape: a tetrahedral mesh from a mesher (Gmsh .msh, CalculiX-format .inp), as a new 3D solid" /></G></Show>
        </>}>
          <Show when={!sp() && !activeSketch()}><G l="Sketch" h="sketchplane"><B big i="sketch" l="Sketch Members" run={() => { pick3(null); newSketch("XY"); }} title="Draw the frame with the sketcher: lines (and arcs) with dimensions and constraints; Finish Sketch makes them members joined where they meet" />
            <S><B i="asbeam" l="Lines become Beams" on={!memberTruss()} run={() => setMemberTruss(false)} /><B i="astruss" l="Lines become Truss Bars" on={memberTruss()} run={() => setMemberTruss(true)} /></S></G></Show>
          <Show when={sp() && !activeSketch()}><G l="Sketch" h="sketchplane"><B big i="sketch" l="New Sketch" run={() => { pick3(null); setPlanePick(true); }} title="Draw the frame with the sketch tools: click a plane, draw lines (and arcs); Finish Sketch makes them members joined where they meet (▾: on a level)"
              dd={e => openMenu(e, [...([["On the ground (XY)", "XY"], ["On the front (XZ)", "XZ"], ["On the side (YZ)", "YZ"]] as const).map(([l, pl]) => ({ label: l, run: () => { pick3(null); newSketch(pl); } })),
                ...(cad()?.planes ?? []).map(({ name: n }) => ({ label: `On ${n}`, run: () => { pick3(null); newSketch({ named: n }); } }))])} />
            <B big i="grid" l="Levels" run={() => import("./solidtools").then(k => k.levelsDialog())} title="Levels (a plane at each floor to sketch its beams on) and a grid of column lines on the ground" />
            <S><B i="asbeam" l="Lines become Beams" on={!memberTruss()} run={() => setMemberTruss(false)} /><B i="astruss" l="Lines become Truss Bars" on={memberTruss()} run={() => setMemberTruss(true)} /><B i="toplates" l="Closed Shapes become Plates" on={memberPlates()} run={() => setMemberPlates(!memberPlates())} title="A closed outline drawn on its own (a rectangle, polygon or circle, its corners touching nothing else) becomes a plate (a slab or wall), not members round it" /></S></G></Show>
          <Show when={!activeSketch()}>
          <G l="Draw" h="members"><T big i="beam" l="Beam" t="beam" title="Draw beams: click two points; it continues from the last" /><T big i="truss" l="Truss Bar" t="truss" /><S><T i="node" l="Node" t="node" /><B i="nodeat" l="Node at…" run={() => D.nodeAt()} /><Show when={sp()}><B i="planesketch" l="Members & Plates" run={() => import("./sketchmode").then(k => k.newSketch())} title="Pick a plane and draw members and plates on it one by one (the plane sketch of 0.6.2)" /></Show></S></G>
          <G l="Edit" h="members"><B big i="splitm" l="Split" run={() => import("./frameedit").then(k => k.splitDialog())} title="Split the selected members into equal pieces, or at a distance; their loads go with the pieces" />
            <S><B i="reversem" l="Reverse" run={() => import("./frameedit").then(k => k.reverseMembers())} title="Turn the selected members end for end; hinges, offsets and loads follow" /><B i="mergem" l="Merge Members" run={() => import("./frameedit").then(k => k.mergeMembers())} title="Join two selected members in line into one" /><B i="mergen" l="Merge Nodes…" run={() => import("./frameedit").then(k => k.mergeNodesDialog())} title="Make nodes closer than a tolerance into one" /></S></G>
          <G l="Design Members" h="members"><B big i="designmember" l="Form Design Member" run={() => import("./design").then(k => k.formDesignMember())} title="Join the selected members, end to end in a straight line, into one beam or column to check" />
            <S><B i="checks" l="Mechanics Checks" run={() => import("./design").then(k => k.checksDialog())} title="Stress against yield, the Euler load and deflection of every design member, with the formulas and values; from mechanics, not a design code (also on Result Tools › Results)" />
              <B i="drift" l="Storey Drift" run={() => import("./design").then(k => k.checksDialog("drift"))} title="Each storey's movement against the one below, over its height, against your limit" />
              <B i="probe" l="Values Along" run={() => import("./design").then(k => k.valuesDialog())} off={!(m()?.design_members ?? []).length} title="Axial force, shear, moment and deflection at any distance along a design member, both sides of a jump" /></S></G>
          <Show when={sp()}><G l="3D" h="space"><B big i="orient" l="Orientation" run={() => import("./frameedit").then(k => k.orientDialog())} title="Turn the selected members' sections about their own axes: to an angle, or so the depth faces a point or a direction" />
            <B big i="repeat" l="Repeat" run={() => D.repeat()} title="Copy the selected members along the depth and join the copies (bays of a building)" />
            <S><B i="localaxes" l="Local Axes" on={localAxes()} run={() => setLocalAxes(!localAxes())} title="Draw each member's local axes: x along it, y the section's depth, z" /></S></G></Show>
          <Show when={sp() && onPlane()}><FramePlates /></Show>
          <G l="Tables" h="tables"><S><B i="table" l="Nodes & Members" run={() => import("./console").then(k => k.showTables())} title="The nodes and members in tables under the view: type into them, and click a row to pick it" />
            <B i="paste" l="Paste from a Sheet" run={() => import("./tables").then(k => k.pasteSheet())} title="Add the nodes or members copied from a spreadsheet: x, y (z) for a node; x, y to x, y for a member; or two node numbers such as N1 and N2" /></S></G>
          </Show>
        </Show>
        <Show when={!activeSketch() && !isSolidA(m()?.analysis) && !sp()}><G l="Snap" h="snap"><S><label class="chk"><input type="checkbox" checked={opts().snap} onChange={e => setOpts({ ...opts(), snap: e.currentTarget.checked })} />Snap to grid</label><label class="chk"><input type="checkbox" checked={opts().grid} onChange={e => setOpts({ ...opts(), grid: e.currentTarget.checked })} />Show grid</label></S></G></Show>
      </Show>
      <Show when={tab() === "mesh"}>
        <Show when={hasSolids()}>
          <G l="Mesh" h="mesh"><B big i="mesh" l="Mesh" run={() => meshSolids()} off={solving()} title="Fill the solids with elements; made again when the solids change" />
            <S><B i="elsize" l="Element Size" dd={sizeMenu} /><B i="showmesh" l="Show Elements" on={show().mesh} run={() => C.show({ mesh: !show().mesh })} title="Draw the elements' edges on the solid" /><T i="refine" l="Finer Near a Face" t="refine" title="Click a face to mesh finer near it (a quarter of the element size there; change it in the tree under Mesh); click it again to take it off" /></S></G>
          <G l="Elements" h="elements"><B big i="eltype" l="Element Type" dd={e => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); import("./elemtype").then(k => k.elemMenu({ x: r.left, y: r.bottom + 2 })); }} title="Automatic, tetrahedra or hexahedra (bricks), quadratic or linear" /><B big i="seeds" l="Seeds" run={() => import("./seeds").then(k => k.seedsDialog())} /><S><B i="formulation" l="Formulation" dd={fm} title="Mixed u–p elements (nearly incompressible) or displacement elements" /></S></G>
          <G l="Quality" h="mesh"><B big i="meshstats" l="Mesh Statistics" run={() => import("./console").then(k => k.showTables())} title="The mesh's elements, sizes and shapes, and its worst elements, in a table under the view" /></G>
          <G l="Sets" h="sets"><B big i="sets" l="Sets" run={() => import("./setup").then(k => k.setsDialog())} title="Named groups of faces, kept by the faces' lasting names through every new mesh and change of the solid" /></G>
        </Show>
        <Show when={!frame() && !hasSolids()} fallback={<Show when={frame()}><G l="Mesh" h="mesh"><div class="rnote">Frames and trusses are not meshed: each member is one exact element. Meshing is for parts.</div></G><G l="Sets" h="sets"><B big i="sets" l="Sets" run={() => import("./setup").then(k => k.setsDialog())} title="Named groups of nodes and members (select them first): a support or load on a set acts on each" /></G></Show>}>
          <G l="Mesh" h="mesh"><B big i="mesh" l="Mesh" run={C.mesh} off={solving()} title="Mesh the part and show it" />
            <S><B i="elsize" l="Element Size" dd={sizeMenu} /><T i="refine" l="Refine Near" t="refine" title="Click an edge or a point: elements a quarter of the size there" /><B i="showmesh" l="Show the Mesh" on={view() === "mesh"} run={() => view() === "mesh" ? setView("model") : C.mesh()} title="Show the elements (the mesh view), or go back to the part" /></S></G>
          <G l="Elements" h="elements"><S><B i="tri6" l="Quadratic (6-node)" on={m()?.mesh.order === 2} run={() => C.meshSettings({ order: 2 })} /><B i="tri3" l="Linear (3-node)" on={m()?.mesh.order === 1} run={() => C.meshSettings({ order: 1 })} /><B i="formulation" l="Formulation" dd={fm} off={heat()} title="Mixed u–p elements (nearly incompressible) or displacement elements" /></S></G>
          <G l="Accuracy" h="accuracy"><B big i="adapt" l="Refine to a Target Error" on={!!m()?.mesh.adapt} off={heat()} dd={e => import("./accuracy").then(k => k.refineMenu(e))} /></G>
          <G l="Quality" h="mesh"><S><B i="quality" l="Colour by Quality" on={show().quality && view() === "mesh"} run={() => { C.show({ quality: view() !== "mesh" || !show().quality }); if (view() !== "mesh") C.mesh(); }} /><B i="meshstats" l="Mesh Statistics" run={() => import("./console").then(k => k.showTables())} title="The mesh's elements, sizes and shapes, and its worst elements, in a table under the view" /></S></G>
        </Show>
      </Show>
      <Show when={tab() === "loads"}>
        <Show when={!heat()}>
          <G l="Supports" h="supports"><T big i="fixed" l="Fixed" t="sup:fixed" /><T big i="pinned" l="Pinned" t="sup:pinned" />
            <S><Show when={frame()} fallback={<><T i="roller" l="Roller" t="sup:roller" /><T i="symmetry" l="Symmetry" t="sup:symmetry" /><Show when={solid3()}><T i="hold" l="Hold Directions" t="sup:hold" title="Hold only chosen directions (x, y, z) of a face; set them in the Inspector, or make it a line along the face" /></Show></>}><T i="rollerx" l="Roller (along x)" t="sup:rollerx" /><T i="rollery" l="Roller (along y)" t="sup:rollery" /><T i="spring" l="Spring" t="sup:spring" /></Show></S></G>
          <G l="Loads" h="loads"><T big i="force" l="Force" t="load:force" />
            <Show when={frame()} fallback={<S><T i="pressure" l="Pressure" t="load:pressure" /><T i="edgeforce" l={solid3() ? "Face Force" : "Edge Force"} t="load:traction" /><Show when={solid3()}><T i="settle" l="Move a Face" t="load:settlement" title="Move a face by a set amount (a crusher's platen, a pull test); with a crushing step the force it takes is drawn against the movement" /><T i="remote" l="Remote Force" t="load:remote" title="A force and moment acting at a point off the face (a pin, a coupling, a load on an arm), carried onto the face you click" /></Show><Show when={["axi", "strain"].includes(m()?.analysis ?? "")}><T i="settle" l="Move an Edge" t="load:settlement" title="Move an edge by a set amount (a crusher's platen): with a crushing step in time the part folds, and the force it takes is drawn against the movement" /></Show><Show when={m()?.analysis !== "axi" && !solid3()}><T i="pin" l="Pin Load" t="load:bearing" title="Pin Load: click a hole's edge; the pin presses on the side it pushes into" /></Show><B i="gravity" l="Gravity" run={() => C.body("gravity")} /></S>}>
              <T big i="dist" l="Distributed" t="load:dist" /><S><T i="moment" l="Moment" t="load:moment" /><B i="gravity" l="Self-weight" run={() => C.body("gravity")} /><T i="settle" l="Settlement" t="load:settlement" title="Move a support: click a supported node; set how far in the Inspector" /></S><S><T i="memberpoint" l="Point on Member" t="load:concentrated" title="A force at a point along a member: click the member where it acts; set the place and size in the Inspector" /><T i="memberpart" l="Part of Member" t="load:patch" title="A distributed load over part of a member, even or tapering, per length of the member or of its projection: click the member" /></S><S><T i="mass" l="Mass" t="load:mass" title="A mass at a node, for natural frequencies and dynamics (in every load case; no weight in a static solve)" /><Show when={sp()}><T i="platepress" l="Plate Pressure" t="load:platepressure" title="Pressure on a plate: click inside it (positive pushes a floor down)" /></Show></S></Show></G>
            <Show when={solid3() && !!m()?.volume}><G l="Reference Points" h="refpoints"><S><T i="refpoint" l="Reference Point" t="ref:rigid" title="Click a face: a point at its middle, tied to it rigidly (change it in the Inspector), to load, hold, spring or weigh the face through" />
              <T i="refdist" l="Distributing Point" t="ref:distributing" title="Click a face: a point whose force and moment are spread over the face, which stays free to deform" /><B i="beampoint" l="Beam to a Point" run={() => import("./joints").then(k => k.beamDialog())} title="A beam from a reference point on the solid to a free point" /></S><S><B i="damper" l="Spring or Damper" run={() => import("./setup").then(k => k.springDialog())} title="A spring and dashpot from a reference point to the ground, or between two reference points" /><B i="pointmass" l="Point Mass" run={() => import("./setup").then(k => k.massDialog())} title="A mass on a reference point: inertia in natural frequencies, weight under gravity" /></S></G></Show>
            <Show when={solid3() && !!m()?.volume}><G l="In Time" h="explicit"><B big i="up" l="Velocity" run={() => C.body("velocity")} dd={e => openMenu(e, [{ label: "The whole solid starts moving", run: () => C.body("velocity") }, { label: "A face starts moving (click it)…", run: () => C.tool("load:velocity") }])} title="A starting velocity for explicit dynamics (elastic): the whole solid, or a face (▾)" /></G></Show>
            <Show when={solid3()}><G l="Interactions" h="contact"><B big i="contact" l="Contact" off={(cad()?.bodies.length ?? 0) < 2} run={() => import("./solidtools").then(k => k.contactDialog())} title={`Let two touching solids press and slide on each other (with friction) instead of being joined${(cad()?.bodies.length ?? 0) < 2 ? " (needs two solids)" : ""}${(m()?.contacts?.length ?? 0) ? `; ${m()!.contacts!.length} so far` : ""}`} /></G></Show>
        </Show>
        <Show when={heat()}>
          <G l="Heat" h="heat"><T big i="temp" l="Temperature" t="sup:temperature" /><S><T i="flux" l="Heat Flux" t="load:flux" /><T i="convection" l="Convection" t="load:convection" /><B i="heatgen" l="Heat Generation" run={() => C.body("heat")} /></S></G>
        </Show>
        <Show when={!frame()}><G l="Electric" h="electric"><T big i="volt" l="Voltage" t="sup:voltage" /><S><T i="current" l="Current" t="load:current" /><T i="charge" l="Charge" t="load:charge" /><B i="chargeden" l="Charge Density" run={() => C.body("charge")} /></S></G></Show>
        <Show when={!heat() && !isSwept(m())}><G l="Thermal" h="thermal"><Show when={!frame()} fallback={<B big i="tchange" l="Temperature Change" run={() => C.body("warming")} title="A uniform change of temperature: thermal stress" />}><S><B i="tchange" l="Temperature Change" run={() => C.body("warming")} title="A uniform change of temperature: thermal stress" />
          <T i="tedge" l={solid3() ? "Face Temperature" : "Edge Temperature"} t="sup:temperature" title="Hold an edge at a temperature; the temperatures inside are solved first, then the thermal stress" /><T i="convection" l="Convection" t="load:convection" /></S></Show></G></Show>
        <G l="Load Cases" h="cases"><S><CasePicker /><B i="cases" l="Cases and Combinations…" run={casesDialog} title="Name the load cases and give each combination its factors" /><B i="combogen" l="Combinations by Rule…" off={!m()?.cases?.length} run={() => import("./cases").then(k => k.combosByRule())} title="Make the combinations from the load cases: each variable case leading in turn, with your factors" /></S></G>
      </Show>
      <Show when={tab() === "properties"}>
        <G l="Materials" h="materials"><B big i="material" l="Materials" run={() => D.materials()} title="The materials of the model: pick from the library or type your own" />
          <S><B i="assign" l="Assign ▾" off={!sel().length} dd={e => openMenu(e, (m()?.materials ?? []).map(x => ({ label: x.name, run: () => (frame() ? formatMembers : formatShapes)(() => ({ material: x.id })) })))} title="Give the selected parts or members a material" /></S></G>
        <Show when={!frame() && !heat()}><G l="Material Models" h="materials"><S><B i="elastic" l="Elastic Model…" run={() => D.materials(undefined, "elastic")} title="Orthotropic, or a rubber model (neo-Hookean, Mooney–Rivlin, Yeoh, Ogden) for large stretches" /><B i="plastic" l="Metal Plasticity…" run={() => D.materials(undefined, "yield")} title="How a metal hardens past yield: a straight line, Johnson–Cook, and kinematic hardening (Prager, Armstrong–Frederick, Chaboche)" /></S></G></Show>
        <Show when={frame()}><G l="Sections" h="sections"><B big i="section" l="Sections" run={() => D.sections()} title="Cross-sections of the members: steel tables, or typed sizes" /></G></Show>
        <G l="Libraries" h="materials"><B big i="library" l="Materials Library" run={() => D.library()} title="The materials library: metals and plastics, each with its source" />
          <Show when={!frame()}><B big i="section" l="Sections" run={() => D.sections()} title="Cross-sections: steel tables, or typed sizes (for members and plates)" /></Show></G>
      </Show>
      <Show when={tab() === "solve"}>
        <G l="Solve" h="solve"><B big i="solve" l="Solve" run={C.solve} off={solving()} title="Solve the model (F5)" />
          <S><B i="restable" l="Results Tables" run={() => C.view("results")} off={!results()} /><B i="verify" l="Verification" run={() => D.verification()} /></S></G>
        <G l="Studies" h="solve"><S><B i="modes" l="Natural Frequencies" run={() => C.modes()} off={solving() || heat()} title="The lowest natural frequencies and their mode shapes" /><B i="buckle" l="Buckling" run={() => C.buckling()} off={solving() || !frame()} title="The lowest buckling load factors of a frame and their shapes" /><Planned i="convergence" l="Mesh Convergence" v="a later release" /></S></G>
        <G l="Jobs" h="jobs"><B big i="jobs" l="Job Queue" run={() => import("./console").then(k => k.showTab("jobs"))} title="Queue analyses to run in the background while you keep working" /></G>
        <Show when={frame()}><G l="Check" h="solve"><B big i="modelcheck" l="Model Check" run={() => import("./console").then(k => k.showCheck())} title="Look for what would spoil the solve: loose and nearly-meeting nodes, overlapping members, pieces nothing holds" /></G></Show>
        <G l="Steps" h="steps"><B big i="steps" l="Steps" on={isNonlinear()} run={stepsDialog} title="Analysis steps: linear, or large deflection (P-delta, large rotations, snap-through)" /></G>
      </Show>
      <Show when={tab() === "results"}><Suspense><ResultsGroups /></Suspense></Show>
      <Show when={tab() === "animate"}><Suspense><AnimateGroups /></Suspense></Show>
      <Show when={tab() === "view"}>
        <G l="Zoom" h="zoom"><B big i="fit" l="Fit" run={C.fit} /><S><B i="zin" l="Zoom In" run={C.zoomIn} /><B i="zout" l="Zoom Out" run={C.zoomOut} /></S></G>
        <G l="Planned" h="planned"><S><label class="chk" title="Show the features still to come, dimmed, with the release that brings each (the whole map of the program)"><input type="checkbox" checked={showPlanned()} onChange={e => setShowPlanned(e.currentTarget.checked)} />Show planned features</label></S></G>
        <G l="Show" h="show"><S>
          <label class="chk"><input type="checkbox" checked={opts().grid} onChange={e => setOpts({ ...opts(), grid: e.currentTarget.checked })} />Grid</label>
          <label class="chk"><input type="checkbox" checked={opts().snap} onChange={e => setOpts({ ...opts(), snap: e.currentTarget.checked })} />Snap to grid</label>
          <label class="chk"><input type="checkbox" checked={opts().rulers} onChange={e => setOpts({ ...opts(), rulers: e.currentTarget.checked })} />Rulers</label>
          <Show when={m()?.analysis === "space"}><label class="chk" title="Draw each member as its section (I, channel, box, tube…) swept along it, turned as the solver turns it"><input type="checkbox" checked={sectionsOn()} onChange={e => setSectionsOn(e.currentTarget.checked)} />Section shapes</label></Show>
        </S></G>
      </Show>
      <Show when={tab() === "format"}>
        <Show when={fmtKind() === "shape"}><G l="Shape" h="shapes"><B big i="makehole" l="Make a Hole" run={() => formatShapes(() => ({ hole: true }))} /><B big i="makesolid" l="Make Solid" run={() => formatShapes(() => ({ hole: false }))} />
          <S><B i="assign" l="Material ▾" dd={e => openMenu(e, (m()?.materials ?? []).map(x => ({ label: x.name, run: () => formatShapes(() => ({ material: x.id })) })))} /></S></G><SketchTools /></Show>
        <Show when={fmtKind() === "member"}><G l="Member" h="members"><B big i="beam" l="Beam" run={() => formatMembers(() => ({ kind: "beam" }))} /><B big i="truss" l="Truss Bar" run={() => formatMembers(() => ({ kind: "truss" }))} /><B big i="joincross" l="Join Where They Cross" run={() => joinCrossings()} title="Put a node where the selected members cross, joining them there" />
          <S><B i="assignsec" l="Section ▾" dd={e => openMenu(e, (m()?.sections ?? []).map(x => ({ label: x.name, run: () => formatMembers(() => ({ section: x.id })) })))} /><B i="assign" l="Material ▾" dd={e => openMenu(e, (m()?.materials ?? []).map(x => ({ label: x.name, run: () => formatMembers(() => ({ material: x.id })) })))} /></S></G></Show>
      </Show>
      <Show when={tab() === "help"}>
        <G l="Learn"><B big i="start" l="Getting Started" run={() => D.gettingStarted()} /><B big i="glossary" l="Glossary" run={() => D.glossary()} /><B big i="help" l="What Is This Tool?" dd={e => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); helpTopics().then(all => openMenu({ x: r.left, y: r.bottom + 2 }, all.map(([k, h]) => ({ label: h.t, run: () => helpCard(k) })))); }} /><B big i="keys" l="Shortcuts" run={() => D.shortcuts()} /><B big i="search" l="Tell Me" run={palette} /></G>
        <G l="Trust"><B big i="verify" l="Verification" run={() => D.verification()} /></G>
        <G l="Automate"><B big i="cli" l="Command Line" run={() => D.cliHelp()} title="Datum Mesh without its window: the command line, scripts and AI agents (MCP)" /><B big i="python" l="Python" run={() => import("./console").then(k => k.showTab("python"))} title="Drive Datum Mesh from your own Python scripts (in the bottom panel)" /></G>
        <G l="Datum Mesh on GitHub"><B big i="github" l="GitHub" run={() => call("open_url", { url: GH })} /><B big i="tag" l="Releases" run={() => call("open_url", { url: `${GH}/releases` })} /><B big i="bug" l="Report an Issue" run={() => call("open_url", { url: `${GH}/issues/new` })} /></G>
        <G l="Updates"><B big i="upd" l="Check for Updates" run={() => setBackstage("about")} /><B big i="list" l="Roadmap" run={() => setBackstage("roadmap")} /></G>
      </Show>
      {/* 0.10.0: the tab's planned features, dimmed, after its working tools (View › Show planned features). */}
      <For each={["home", "geometry", "properties", "loads", "mesh", "solve", "results", "animate", "view"]}>{t => <Show when={tab() === t}><PlannedGroups tab={t} /></Show>}</For>
    </section>
  );
};

createRoot(() => {
  createEffect(() => { const f = fallback(tab()); if (f) setTab(f); });
  // A sketch that opens brings its tool tab forward (0.11.15); the Geometry tab no longer changes.
  createEffect(on(sketching, (s, was) => { if (s && !was) queueMicrotask(() => setTab("sketch")); }, { defer: true }));
  // Picking a result to show (in the tree, the legend or the ribbon) opens Result Tools › Results.
  createEffect(on(() => show().field, () => { if (hasResults() && !["results", "animate"].includes(tab())) setTab("results"); }, { defer: true }));
});
