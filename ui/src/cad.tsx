// The geometry engine in the window (0.7.1): sketches on a plane and solids made from them, by
// the engine behind crates/cad (the shell's cad_run). This file keeps what the engine last
// returned (the scene), the drawing tools with their ways of drawing, and the sketch canvas: a
// sheet over the 3D view, square to the sketch's plane, where clicks place the points.
import { createSignal } from "solid-js";
import { invoke, Out } from "./api";
import { toast, note, setTab, model, setOut } from "./store";

export type CadBody = { name: string; pos: number[]; nrm: number[]; tris: number[]; face: number[]; edges: number[][]; closed: boolean };
export type CadCurve = { id: string; pts: [number, number][]; construction: boolean; kind: string; start: string | null; end: string | null; center: string | null; fixed: boolean };
export type CadPoint = { id: string; at: [number, number]; fixed: boolean };
/** What a dimension measures, in sketch mm (0.10.11): the sheet draws its lines from it. */
export type DimShape = { k: "linear"; p0: [number, number]; p1: [number, number]; dir: [number, number] } | { k: "radial"; c: [number, number]; r: number; dia: boolean }
  | { k: "angular"; v: [number, number]; d0: [number, number]; sweep: number } | { k: "arc"; c: [number, number]; r: number; start: number; sweep: number };
/** A dimension or constraint: what it ties (ents), whether it is a reference size, its parameter. */
export type CadMark = { id: string; name: string; value: number | null; at: [number, number]; ents?: string[]; driven?: boolean; param?: string | null; failing?: boolean; redundant?: boolean; frame?: DimShape | null; text?: [number, number] | null };
export type CadSketch = { id: number; name: string; origin: number[]; x: number[]; y: number[]; curves: CadCurve[]; points: CadPoint[]; marks: CadMark[]; profiles: number; status: string; dof?: number; conflicts?: string[];
  /** The closed regions as outlines, sketch mm (0.10.17): index i is the engine's profile i. */
  regions?: { outer: [number, number][]; holes: [number, number][][]; area: number; material?: boolean }[] };
export type CadScene = { bodies: CadBody[]; sketches: CadSketch[]; features: { id: number; name: string; kind: string; suppressed: boolean }[]; marker: number | null; active: number | null; undo: boolean; redo: boolean; planes?: { name: string; plane: { origin: number[]; x_dir: number[]; y_dir: number[] } | null }[] };

export const [cad, setCad] = createSignal<CadScene | null>(null);
/** The feature picked in the tree or the timeline (0.7.2; here since 0.10.12, so Extrude and
 *  Revolve use the sketch picked). */
export const [selFeature, setSelFeature] = createSignal<number | null>(null);
/** Runs one engine command; the scene comes back. False (and a message) when it is refused. */
/** The solids have changed since they were meshed (0.7.3): the mesh is made again before it is used. */
export const [meshOld, setMeshOld] = createSignal(false);
export const cadRun = async (id: string, params: object = {}, quiet = false) => {
  try { setCad(await invoke<CadScene>("cad_run", { id, params })); setMeshOld(true); if (!quiet) note(`Geometry: ${id.replace(/^(\w+)\./, (_, g) => `${g} › `).replace(/[._]/g, " ")}`, "info", "action"); return true; } catch (e) { toast(String(e)); return false; }
};
/** One engine command's own reply (a report, a list); null (and a message) when refused. */
export const cadQuery = async <T,>(id: string, params: object = {}) => { try { return await invoke<T>("cad_query", { id, params }); } catch (e) { toast(String(e)); return null; } };
export const cadLoad = async () => { try { setCad(await invoke<CadScene>("cad_scene")); } catch { /* no engine yet */ } };
window.addEventListener("cad-reload", () => { pickTool(null); setCad3Tool(null); cadLoad().then(() => setMeshOld(false)); });
/** The sketch being drawn in, if any. */
export const activeSketch = () => { const c = cad(); return c && c.active != null ? c.sketches.find(s => s.id === c.active) ?? null : null; };

// ---------------------------------------------------------------- the drawing tools

export type P2 = [number, number];
/** A drawing tool: the points it takes, what to tell the user for each, and the engine command. */
type Tool = { label: string; icon: string; hint: string[]; cmd: (p: P2[]) => [string, object] | null };
export const d = (a: P2, b: P2) => Math.hypot(b[0] - a[0], b[1] - a[1]);
export const ang = (a: P2, b: P2) => Math.atan2(b[1] - a[1], b[0] - a[0]) * 180 / Math.PI;
export const [sides, setSides] = createSignal(6);
export const [slotW, setSlotW] = createSignal(10);
/** The corner radius of the next rounded rectangle (mm, 0.7.6). */
export const [roundR, setRoundR] = createSignal(5);
/** The ellipse through centre c, major-axis end m and a point q: its minor radius, q's distance from the major axis. */
export const minorR = (c: P2, m: P2, q: P2) => { const L = d(c, m) || 1, u = [(m[0] - c[0]) / L, (m[1] - c[1]) / L]; return Math.abs(-u[1] * (q[0] - c[0]) + u[0] * (q[1] - c[1])); };
export const TOOLS: Record<string, Tool> = {
  line: { label: "Line", icon: "w-line", hint: ["Click where the line starts", "Click the next point (double-click or Esc to end the chain)"], cmd: p => ["sketch.line", { points: p }] },
  arc3: { label: "Arc · 3 points", icon: "w-arc3", hint: ["Click where the arc starts", "Click where it ends", "Click a point it passes through"], cmd: p => ["sketch.arc.three_point", { start: p[0], end: p[1], through: p[2] }] },
  arcc: { label: "Arc · centre and ends", icon: "w-arcc", hint: ["Click the centre", "Click where the arc starts", "Click where it ends (anticlockwise)"], cmd: p => ["sketch.arc.center_point", { center: p[0], start: p[1], end: p[2] }] },
  circle: { label: "Circle · centre and radius", icon: "w-circle", hint: ["Click the centre", "Click a point on the circle"], cmd: p => ["sketch.circle.center", { center: p[0], radius: d(p[0], p[1]) }] },
  circle2: { label: "Circle · 2 points", icon: "w-circle2", hint: ["Click one end of a diameter", "Click the other end"], cmd: p => ["sketch.circle.two_point", { p0: p[0], p1: p[1] }] },
  circle3: { label: "Circle · 3 points", icon: "w-circle3", hint: ["Click a point on the circle", "Click a second point", "Click a third point"], cmd: p => ["sketch.circle.three_point", { p0: p[0], p1: p[1], p2: p[2] }] },
  rect: { label: "Rectangle · 2 corners", icon: "w-rect", hint: ["Click one corner", "Click the opposite corner"], cmd: p => ["sketch.rectangle.two_point", { p0: p[0], p1: p[1] }] },
  rectc: { label: "Rectangle · centre and corner", icon: "w-rectc", hint: ["Click the centre", "Click a corner"], cmd: p => ["sketch.rectangle.center", { center: p[0], corner: p[1] }] },
  rect3: { label: "Rectangle · 3 points", icon: "w-rect3", hint: ["Click where the first side starts", "Click where it ends", "Click a point on the opposite side"], cmd: p => ["sketch.rectangle.three_point", { p0: p[0], p1: p[1], p2: p[2] }] },
  polyin: { label: "Polygon · inside a circle", icon: "w-polyin", hint: ["Click the centre", "Click a corner"], cmd: p => ["sketch.polygon.inscribed", { center: p[0], radius: d(p[0], p[1]), sides: sides(), angle: ang(p[0], p[1]) }] },
  polyout: { label: "Polygon · around a circle", icon: "w-polyout", hint: ["Click the centre", "Click the middle of a side"], cmd: p => ["sketch.polygon.circumscribed", { center: p[0], radius: d(p[0], p[1]), sides: sides(), angle: ang(p[0], p[1]) }] },
  polyedge: { label: "Polygon · by one side", icon: "w-polyedge", hint: ["Click where a side starts", "Click where it ends"], cmd: p => ["sketch.polygon.edge", { p0: p[0], p1: p[1], sides: sides() }] },
  slotc: { label: "Slot · centre to centre", icon: "w-slotc", hint: ["Click the centre of one end", "Click the centre of the other end"], cmd: p => ["sketch.slot.center_to_center", { p0: p[0], p1: p[1], width: slotW() }] },
  slot: { label: "Slot · overall", icon: "w-slot", hint: ["Click one end", "Click the other end"], cmd: p => ["sketch.slot.overall", { p0: p[0], p1: p[1], width: slotW() }] },
  // 0.7.6: more shapes the engine draws.
  rectr: { label: "Rectangle · rounded corners", icon: "w-rectr", hint: ["Click one corner", "Click the opposite corner (the corner radius is set beside the button)"], cmd: p => ["sketch.rectangle.rounded", { p0: p[0], p1: p[1], radius: roundR() }] },
  ellipse: { label: "Ellipse", icon: "w-ellipse", hint: ["Click the centre", "Click the end of the long axis", "Click a point the ellipse passes through across it"], cmd: p => ["sketch.ellipse", { center: p[0], major: p[1], minor_radius: Math.max(minorR(p[0], p[1], p[2]), 1e-3) }] },
  spline: { label: "Spline", icon: "w-spline", hint: ["Click where the curve starts", "Click the points it passes through: double-click or Enter on the last one"], cmd: p => ["sketch.spline.fit_point", { points: p }] },
};
export const NEED: Record<string, number> = { rectr: 2, ellipse: 3, spline: 1e9, line: 2, arc3: 3, arcc: 3, circle: 2, circle2: 2, circle3: 3, rect: 2, rectc: 2, rect3: 3, polyin: 2, polyout: 2, polyedge: 2, slotc: 2, slot: 2 };
/** Each shape's ways of drawing, in the order its ▾ lists them. */
export const FAMILIES: [string, string, string[]][] = [
  ["Line", "beam", ["line"]], ["Arc", "curve", ["arc3", "arcc"]], ["Circle", "circle", ["circle", "circle2", "circle3"]],
  ["Rectangle", "rect", ["rect", "rectc", "rect3", "rectr"]], ["Polygon", "ngon", ["polyin", "polyout", "polyedge"]], ["Slot", "slot", ["slotc", "slot"]],
  ["Ellipse", "circle", ["ellipse"]], ["Spline", "curve", ["spline"]],
];
export const [cadTool, setCadTool] = createSignal<string | null>(null);
/** The way last used for each shape (what its button draws). */
export const [ways, setWays] = createSignal<Record<string, string>>({ Line: "line", Arc: "arc3", Circle: "circle", Rectangle: "rect", Polygon: "polyin", Slot: "slotc", Ellipse: "ellipse", Spline: "spline" });
export const [draft, setDraft] = createSignal<P2[]>([]);
export const pickTool = (t: string | null) => { setCadTool(t); setDraft([]); };

/** Starts a sketch on one of the origin planes (the floor XY, front XZ, side YZ). */
/** The three planes at the origin, as they are looked at (0.7.5): the floor from above, the front
 * from the front and the side from the right, each with Z (the height) up the screen. (The
 * engine's own XZ plane has its y axis down, so what was drawn upward went below the floor.) */
const PLANES = { XY: "XY", XZ: { origin: [0, 0, 0], x_dir: [1, 0, 0], y_dir: [0, 0, 1] }, YZ: { origin: [0, 0, 0], x_dir: [0, 1, 0], y_dir: [0, 0, 1] } } as const;
export const newSketch = async (plane: "XY" | "XZ" | "YZ" | { named: string }) => {
  if (!(await cadRun("sketch.create", { plane: typeof plane === "string" ? PLANES[plane] : plane.named }))) return;
  setTab("sketch"); pickTool(ways().Line);
  // A 3D frame is metres across: the sheet starts showing about 10 m (a part: about 200 mm).
  if (model()?.analysis === "space") setSheetView({ s: 0.08, cx: 3000, cy: plane === "XY" ? 2000 : 2500 });
  else if (model()?.analysis === "frame") setSheetView({ s: 0.08, cx: 4000, cy: 2500 });
};
/** 3D frames drawn with the sketch tools (0.7.5): whether lines become truss bars (else beams). */
export const [memberTruss, setMemberTruss] = createSignal(false);
/** 3D frames (0.7.6): whether closed outlines on their own become plates (else members round them). */
export const [memberPlates, setMemberPlates] = createSignal(false);
/** A 2D part's outline in the sketcher (0.10.13): the sketch it was drawn with, or a new one
 *  drawn from its shapes; the sheet opens over the 2D view. */
export const openOutline = async () => {
  try { setCad(await invoke<CadScene>("cad_outline_open")); setTab("sketch"); pickTool(null); note("Geometry: the outline opened in the sketcher", "info", "action"); }
  catch (e) { toast(String(e)); }
};
/** Whether the model is drawn in a plane (a 2D part or a 2D frame), not in 3D. */
const flat = () => { const a = model()?.analysis; return !!a && a !== "space" && a !== "solid" && a !== "solidheat"; };
export const finishSketch = async () => {
  pickTool(null);
  const sk = activeSketch();
  if (!(await cadRun("sketch.finish"))) return;
  setTurnBack(turnBack() + 1);
  // 0.10.13: a 2D frame's lines become members; a 2D part's closed regions become its outline.
  if (sk && flat()) {
    try {
      const frame2d = model()?.analysis === "frame";
      const o = await invoke<Out>(frame2d ? "cad_frame2d_apply" : "cad_outline_apply", frame2d ? { sketch: sk.id, truss: memberTruss() } : { sketch: sk.id });
      setOut({ ...o, warnings: [] }); await cadLoad();
      setTimeout(() => import("./canvas").then(k => k.fit()), 60);
      if (o.warnings?.length) toast(o.warnings.join(" "));
      else if (frame2d) { const n = o.created.filter(id => o.m.members.some(b => b.id === id)).length; toast(`${n} ${memberTruss() ? (n === 1 ? "truss bar" : "truss bars") : (n === 1 ? "beam" : "beams")} made from the sketch, joined where they meet.`, true); }
      else toast(`The outline is the part now: ${o.m.shapes.filter(s => !s.hole && !s.plate).length} ${o.m.shapes.filter(s => !s.hole && !s.plate).length === 1 ? "shape" : "shapes"} and ${o.m.shapes.filter(s => s.hole).length} ${o.m.shapes.filter(s => s.hole).length === 1 ? "hole" : "holes"}. Sketch the Outline opens it again, with its dimensions.`, true);
    } catch (e) { toast(String(e)); }
    return;
  }
  // A 3D frame: the sketch's lines become members, joined where they meet (0.7.5).
  if (model()?.analysis === "space") {
    try {
      const o = await invoke<Out>("cad_members", { truss: memberTruss(), plates: memberPlates() });
      setOut(o); await cadLoad();
      // Frame the frame now that it is there (the turn back started before it was made).
      setTurnBack(turnBack() + 1);
      const n = o.created.filter(id => o.m.members.some(b => b.id === id)).length, np = o.created.filter(id => o.m.shapes.some(s => s.id === id && s.plate)).length;
      const what = [n && `${n} ${memberTruss() ? (n === 1 ? "truss bar" : "truss bars") : (n === 1 ? "beam" : "beams")}`, np && `${np} ${np === 1 ? "plate" : "plates"}`].filter(Boolean).join(" and ");
      toast(`${what} made from the sketch, joined where they meet: give them supports and loads, then solve.${np ? " Plates start 0.2 m thick: change it in the Inspector." : ""}`, true);
    } catch (e) { toast(String(e)); }
    return;
  }
  // Finish only finishes (0.10.12, the review): the sketch is selected, ready for Extrude or Revolve.
  const done = cad()?.sketches.find(x => x.id === sk?.id);
  if (done) setSelFeature(done.id);
  if (done && done.profiles > 0) toast(`${done.name} is finished and selected: Extrude or Revolve it.`, true);
  else if (done && !done.curves.length) toast(`${done.name} is empty: draw a closed shape in it (Edit Sketch), or delete it.`);
};
export const cancelSketch = async () => { pickTool(null); if (await cadRun("sketch.cancel")) setTurnBack(turnBack() + 1); };

// ---------------------------------------------------------------- editing a sketch

/** What a click on the sheet picked: a point (an end or a centre) or a curve, and where. */
export type Pick = { kind: "point" | "curve"; id: string; at: P2; line?: boolean } | { kind: "spot"; id: ""; at: P2 };
export type Need = "curve" | "line" | "any" | "spot";
/** An editing tool: what it asks to be clicked, in order, and the engine command it then runs
 * (with the curves selected beforehand, for the tools that work on a selection). */
type Edit = { label: string; icon: string; hint: string[]; picks: Need[]; sel?: boolean; run: (p: Pick[], sel: string[]) => [string, object] | null };
export const [consMode, setConsMode] = createSignal(false);
export const [filletR, setFilletR] = createSignal(5);
export const [chamferD, setChamferD] = createSignal(5);
export const [offsetD, setOffsetD] = createSignal(5);
export const [patN, setPatN] = createSignal(6);
export const [patA, setPatA] = createSignal(360);
export const [rowN, setRowN] = createSignal(3);
export const [rowS, setRowS] = createSignal(20);
export const [colN, setColN] = createSignal(1);
export const [colS, setColS] = createSignal(20);
const two = (name: string, cmd: string, hint: string): Edit => ({ label: name, icon: "c_" + name.toLowerCase(), hint: [hint, "Click the second one"], picks: ["any", "any"], run: p => [cmd, { a: p[0].id, b: p[1].id }] });
export const EDITS: Record<string, Edit> = {
  trim: { label: "Trim", icon: "cut", hint: ["Click the piece of a curve to cut away (up to where it crosses others)"], picks: ["curve"], run: p => ["sketch.trim", { curve: p[0].id, at: p[0].at }] },
  extend: { label: "Extend", icon: "repeat", hint: ["Click near the end of a line or arc to run it on to the next curve"], picks: ["curve"], run: p => ["sketch.extend", { curve: p[0].id, at: p[0].at }] },
  offset: { label: "Offset", icon: "offset", hint: ["Click a curve (its connected chain is offset)", "Click the side to offset it to"], picks: ["curve", "spot"], run: p => ["sketch.offset", { curves: [p[0].id], distance: offsetD(), side: p[1].at }] },
  // 0.10.19: an arc tangent to the line or arc ending at a point, and a circle tangent to two curves.
  tanarc: { label: "Tangent Arc", icon: "w-arc3", hint: ["Click the end of a line or arc to go on from", "Click where the arc ends"], picks: ["any", "spot"], run: p => {
    const s = activeSketch(), c = s?.curves.filter(k => !k.construction).find(k => k.end === p[0].id) ?? s?.curves.filter(k => !k.construction).find(k => k.start === p[0].id);
    if (!c) { toast("Click the end point of a line or an arc: the arc goes on from it, tangent."); return null; }
    return ["sketch.arc.tangent", { start: `${c.id}.${c.end === p[0].id ? "end" : "start"}`, end: p[1].at, curve: c.id }];
  } },
  tancircle: { label: "Tangent Circle", icon: "w-circle2", hint: ["Click the first curve the circle touches", "Click the second", "Click near where the circle goes"], picks: ["curve", "curve", "spot"], run: p => ["sketch.circle.two_tangent", { curves: [p[0].id, p[1].id], radius: tanR(), near: p[2].at }] },
  fillet: { label: "Fillet", icon: "fillet", hint: ["Click the first of two curves meeting at a corner", "Click the second"], picks: ["curve", "curve"], run: p => ["sketch.fillet", { a: p[0].id, b: p[1].id, radius: filletR() }] },
  chamfer: { label: "Chamfer", icon: "chamfer", hint: ["Click the first of two lines meeting at a corner", "Click the second"], picks: ["curve", "curve"], run: p => ["sketch.chamfer.equal_distance", { a: p[0].id, b: p[1].id, distance: chamferD() }] },
  mirror: { label: "Mirror", icon: "symmetry", hint: ["Click the line to mirror the selected curves in"], picks: ["line"], sel: true, run: (p, sel) => ["sketch.mirror", { entities: sel, line: p[0].id }] },
  cpattern: { label: "Circular", icon: "cpattern", hint: ["Click the centre to copy the selected curves around"], picks: ["spot"], sel: true, run: (p, sel) => ["sketch.pattern.circular", { entities: sel, center: p[0].at, count: patN(), angle: patA() }] },
  coincident: { ...two("Coincident", "sketch.constraint.coincident", "Click a point"), hint: ["Click a point", "Click another point, or a curve it should lie on"] },
  tangent: two("Tangent", "sketch.constraint.tangent", "Click a curve"),
  parallel: two("Parallel", "sketch.constraint.parallel", "Click a line"),
  perpendicular: two("Perpendicular", "sketch.constraint.perpendicular", "Click a line"),
  equal: two("Equal", "sketch.constraint.equal", "Click a line, circle or arc"),
  concentric: two("Concentric", "sketch.constraint.concentric", "Click a circle or arc"),
  collinear: two("Collinear", "sketch.constraint.collinear", "Click a line"),
  midpoint: { label: "Midpoint", icon: "c_midpoint", hint: ["Click a point", "Click the line whose middle it goes to"], picks: ["any", "line"], run: p => ["sketch.constraint.midpoint", { a: p[0].id, b: p[1].id }] },
  symmetry: { label: "Symmetry", icon: "symmetry", hint: ["Click a point or curve", "Click its partner", "Click the line they are symmetric about"], picks: ["any", "any", "line"], run: p => ["sketch.constraint.symmetry", { a: p[0].id, b: p[1].id, line: p[2].id }] },
  hv: { label: "Horizontal / Vertical", icon: "c_hv", hint: ["Click a line: it turns level or upright, whichever it is nearer"], picks: ["line"], run: p => ["sketch.constraint.horizontal_vertical", { line: p[0].id }] },
  fix: { label: "Fix", icon: "pin", hint: ["Click a point or a curve to hold it where it is"], picks: ["any"], run: p => ["sketch.constraint.fix", { entity: p[0].id }] },
};
/** The constraints, in the order the Constrain ▾ lists them. */
export const CONSTRAINTS = ["coincident", "tangent", "parallel", "perpendicular", "equal", "concentric", "collinear", "midpoint", "symmetry", "hv", "fix"];
/** A constraint's mark on the sheet. */
export const BADGE: Record<string, string> = { Coincident: "●", PointOnCurve: "◦", Horizontal: "H", Vertical: "V", HorizontalPoints: "H", VerticalPoints: "V", Parallel: "∥", Perpendicular: "⊥", Collinear: "⋯", Tangent: "T", Equal: "=", Concentric: "◎", Midpoint: "M", MidPoint: "M", Symmetric: "⇋", Symmetry: "⇋", Fix: "⚓", Smooth: "S" };
export const [sel, setSel] = createSignal<string[]>([]);
export const [picks, setPicks] = createSignal<Pick[]>([]);
/** A dimension being typed: what it measures (or the dimension being changed), where its box is, and the value shown. */
export const [dimEdit, setDimEdit] = createSignal<{ entities: string[]; x: number; y: number; value: string; mark?: CadMark; at?: [number, number]; kind?: string } | null>(null);
/** The kinds of dimension (0.10.16, the user): Smart takes what fits what is picked and where it
 *  is placed; the others fix it; Measure only reads a size, and can keep it as a reference. */
export const DIM_WAYS: { k: string; label: string; icon: string; type: string; hint: string }[] = [
  { k: "smart", label: "Smart Dimension", icon: "dim", type: "auto", hint: "A line's length (level, upright or along it, by where you place it), a circle's diameter, an arc's radius, or between two items" },
  { k: "horizontal", label: "Horizontal", icon: "dimh", type: "horizontal", hint: "The level distance across a line or between two points" },
  { k: "vertical", label: "Vertical", icon: "dimv", type: "vertical", hint: "The upright distance along a line or between two points" },
  { k: "angle", label: "Angle", icon: "dimang", type: "angle", hint: "The angle between two lines" },
  { k: "radius", label: "Radius", icon: "dimrad", type: "radius", hint: "A circle's or an arc's radius" },
  { k: "diameter", label: "Diameter", icon: "dimdia", type: "diameter", hint: "A circle's or an arc's diameter" },
  { k: "measure", label: "Measure", icon: "measure", type: "auto", hint: "Read a length, a distance between two items or an angle, without fixing it" },
];
export const [dimWay, setDimWay] = createSignal("smart");
/** What the Dimension tool has picked so far (one or two items), before the dimension is placed. */
export const [dimPick, setDimPick] = createSignal<string[]>([]);
/** Picks the Dimension tool in one of its kinds (D on the keyboard: Smart). */
export const pickDim = (k = dimWay()) => { setDimWay(k); pickTool("dimension"); setPicks([]); setDimEdit(null); setDimPick([]); };
/** What the sheet shows (0.10.11, the sketch panel): dimensions, constraint icons, points; snapping
 *  to ends and the grid; level and upright lines held so as they are drawn. */
export const [showDims, setShowDims] = createSignal(true);
export const [showCons, setShowCons] = createSignal(true);
export const [showPts, setShowPts] = createSignal(true);
export const [snapOn, setSnapOn] = createSignal(true);
export const [autoCons, setAutoCons] = createSignal(true);
export const pickEdit = (t: string | null) => { pickTool(t); setPicks([]); setDimEdit(null); setDimPick([]); };
/** Turns the selected curves into construction (or back). */
export const toggleConstruction = () => { const s = sel(); if (!s.length) return toast("Select curves first (Select, then click them)."); cadRun("sketch.construction", { curves: s }); };
export const deleteSelected = () => { const s = sel(); if (!s.length) return; cadRun("sketch.delete", { entities: s }).then(ok => ok && setSel([])); };
export const rectPattern = () => { const s = sel(); if (!s.length) return toast("Select the curves to copy first."); cadRun("sketch.pattern.rectangular", { entities: s, count: rowN(), spacing: rowS(), ...(colN() > 1 ? { count2: colN(), spacing2: colS() } : {}) }); };

/** The sketch sheet's scale and pan (px per mm, centre in mm): the 3D view's flat camera follows
 * it, so what is drawn on the sheet lies on the plane, over the model (0.7.2). */
export const [sheetView, setSheetView] = createSignal({ s: 4, cx: 0, cy: 0 });
/** Picking the plane to sketch on: the origin planes show, and a click on one (or on a flat face
 * of a solid) starts the sketch there (0.7.2). */
export const [planePick, setPlanePick] = createSignal(false);
/** A Finish Sketch just happened: the 3D view turns back to its usual view (0.7.2). */
export const [turnBack, setTurnBack] = createSignal(0);

// The sketch canvas itself is in sketchsheet.tsx (0.10.11), loaded with the 3D view.

// ---------------------------------------------------------------- solids from a sketch

export const [extrudeD, setExtrudeD] = createSignal(20);
export const [extrudeDir, setExtrudeDir] = createSignal<"positive" | "negative" | "symmetric">("positive");
export const [revolveA, setRevolveA] = createSignal(360);
export const [revolveAxis, setRevolveAxis] = createSignal<"x" | "y">("y");
/** The sketch Extrude and Revolve use (0.10.12, the review): the one selected in the tree or the
 *  timeline (or just finished), else the last one. */
export const chosenSketch = () => { const s = cad()?.sketches ?? [], id = selFeature(); return s.find(x => x.id === id) ?? s[s.length - 1]; };
export const extrude = () => {
  const s = chosenSketch(); if (!s) return toast("Draw a sketch first: New Sketch, then a closed shape.");
  if (!s.profiles) return toast(`${s.name} has no closed region to extrude: close the shape.`);
  return cadRun("solid.extrude", { distance: extrudeD(), direction: extrudeDir(), sketch: s.id });
};
export const revolve = () => {
  const s = chosenSketch(); if (!s) return toast("Draw a sketch first: New Sketch, then a closed shape beside an axis.");
  if (!s.profiles) return toast(`${s.name} has no closed region to revolve: close the shape.`);
  return cadRun("solid.revolve", { axis: revolveAxis(), angle: revolveA(), sketch: s.id });
};

// ---------------------------------------------------------------- 3D tools (picked in the 3D view)

/** What a click in the 3D view found on the solids (engine mm, Z up). */
export type CadHit = { face: { body: string; index: number; at: [number, number, number] } | null; edge: { body: string; at: [number, number, number] } | null };
export const [cad3Tool, setCad3Tool] = createSignal<string | null>(null);
export const [holeD3, setHoleD3] = createSignal(10);
/** 0.10.19: a reference plane's offset off a face (mm); the tangent circle's radius; how far apart the solids are drawn (0: together). */
export const [planeOff, setPlaneOff] = createSignal(10);
export const [tanR, setTanR] = createSignal(10);
export const [exploded, setExploded] = createSignal(0);
/** The sketch's open ends shown (0.10.19): points where only one curve ends. */
export const [showOpen, setShowOpen] = createSignal(false);
export const [holeDepth, setHoleDepth] = createSignal(0);
export const [fillet3R, setFillet3R] = createSignal(3);
export const [chamfer3D, setChamfer3D] = createSignal(2);
export const [shellT, setShellT] = createSignal(2);
/** The draft angle of the next Draft (°, 0.7.6), measured from the floor's normal. */
export const [draftA, setDraftA] = createSignal(3);
export const [pressD, setPressD] = createSignal(5);
/** A 3D tool: what it asks for and the engine command a click makes. */
export const TOOLS3: Record<string, { label: string; icon: string; hint: string; needs: "face" | "edge"; run: (h: CadHit) => [string, object] | null }> = {
  hole3: { label: "Hole", icon: "hole3", hint: "Click a face where the hole goes (it is drilled square into it)", needs: "face", run: h => ["solid.hole", { position: h.face!.at, diameter: holeD3(), ...(holeDepth() > 0 ? { depth: holeDepth() } : {}) }] },
  fillet3: { label: "Fillet", icon: "fillet", hint: "Click an edge to round it (its smooth chain goes with it)", needs: "edge", run: h => ["solid.fillet", { edges: [h.edge!.at], radius: fillet3R() }] },
  chamfer3: { label: "Chamfer", icon: "chamfer", hint: "Click an edge to bevel it", needs: "edge", run: h => ["solid.chamfer", { edges: [h.edge!.at], distance: chamfer3D() }] },
  shell3: { label: "Shell", icon: "shell", hint: "Click the face to open: the solid is hollowed out to the wall thickness", needs: "face", run: h => ["solid.shell", { faces: [h.face!.at], thickness: shellT(), body: h.face!.body }] },
  press3: { label: "Press Pull", icon: "press", hint: "Click a face to push it out (or in, with a negative distance)", needs: "face", run: h => ["solid.press_pull", { face: h.face!.at, distance: pressD() }] },
  draft3: { label: "Draft", icon: "draft", hint: "Click a side face to slope it by the draft angle (from the floor plane up), as a moulded or cast part needs", needs: "face", run: h => ["solid.draft", { faces: [h.face!.at], angle: draftA(), neutral: "XY", body: h.face!.body }] },
  measure3: { label: "Measure", icon: "measure", hint: "Click a face or an edge to measure it; click a second for the distance and angle between them", needs: "face", run: () => null },
  sketchface: { label: "Sketch on a face", icon: "new", hint: "Click a flat face of a solid to sketch on it", needs: "face", run: h => ["sketch.create", { plane: { face: h.face!.at, body: h.face!.body, index: h.face!.index } }] },
};
export const pick3 = (t: string | null) => { setCad3Tool(t); pickTool(null); };
export const cad3Click = async (h: CadHit, tool?: string) => {
  const t = tool ?? cad3Tool(); if (!t) return;
  if (t === "measure3") return import("./solidtools").then(k => k.measureClick(h));
  if (exploded() > 0) return toast("The solids are drawn apart (Exploded): turn it off to pick on them (Geometry › Exploded).");
  // 0.10.19: the assembly tools (Geometry of a modelled solid, 0.11.15) live in asmtools.tsx.
  if (t.startsWith("g:")) return import("./asmtools").then(k => k.geoClick(h, t));
  const T = TOOLS3[t];
  if ((T.needs === "face" && !h.face) || (T.needs === "edge" && !h.edge)) return toast(T.hint);
  const c = T.run(h); if (!c) return;
  if (await cadRun(c[0], c[1]) && t === "sketchface") { setCad3Tool(null); setTab("sketch"); pickTool(ways().Line); }
};
/** The solids' names: what Move, Mirror and Pattern act on. */
export const bodyNames = () => (cad()?.bodies ?? []).map(b => b.name);
