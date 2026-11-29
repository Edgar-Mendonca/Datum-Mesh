// The sketch sheet (0.7.1; rebuilt 0.10.11 for the user's review): a sheet square to the sketch's
// plane, over the 3D view, where clicks place the points. It shows what the engine knows of the
// sketch: dimensions drawn as dimensions (extension lines, arrows and the value, changed by a
// double-click and moved by dragging the value), constraint icons beside what they tie (pointing
// at one lights up the curves it ties; a click selects it, Delete removes it), sizes typed while a
// shape is drawn (width and height, diameter, length and angle; Tab between them), level and
// upright lines shown and held as they are drawn, and the sketch panel on the right.
import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { fmt } from "./units";
import { toast, openMenu, Item, model } from "./store";
import { invoke } from "./api";
import {
  activeSketch, cadRun, setCad, cadTool, setCadTool, pickTool, TOOLS, NEED, EDITS, BADGE, draft, setDraft, picks, setPicks, dimEdit, setDimEdit,
  dimWay, dimPick, setDimPick, pickDim, DIM_WAYS, CadSketch, showOpen,
  sel, setSel, consMode, setConsMode, sheetView, setSheetView, deleteSelected, toggleConstruction, finishSketch, cancelSketch,
  showDims, setShowDims, showCons, setShowCons, showPts, setShowPts, snapOn, setSnapOn, autoCons, setAutoCons, sides, slotW,
  d, ang, minorR, P2, Pick, Need, CadCurve, CadMark, DimShape,
} from "./cad";

type V = [number, number];
const add = (a: V, b: V): V => [a[0] + b[0], a[1] + b[1]];
const sub = (a: V, b: V): V => [a[0] - b[0], a[1] - b[1]];
const mul = (a: V, k: number): V => [a[0] * k, a[1] * k];
const dot = (a: V, b: V) => a[0] * b[0] + a[1] * b[1];
const unit = (a: V): V => { const L = Math.hypot(a[0], a[1]) || 1; return [a[0] / L, a[1] / L]; };
const perp = (a: V): V => [-a[1], a[0]];
const fromAngle = (t: number): V => [Math.cos(t), Math.sin(t)];

/** The sizes a shape can be given as it is drawn, by the engine's names for them (0.10.11). */
const SIZES: Record<string, [string, string][]> = {
  line: [["length", "L"], ["angle", "∠"]],
  rect: [["width", "W"], ["height", "H"]], rectc: [["width", "W"], ["height", "H"]], rectr: [["width", "W"], ["height", "H"]],
  circle: [["diameter", "Ø"]],
  polyin: [["radius", "R"]], polyout: [["radius", "R"]],
};
/** The engine command each sized tool draws with. */
const CMD: Record<string, string> = { line: "sketch.line", rect: "sketch.rectangle.two_point", rectc: "sketch.rectangle.center", rectr: "sketch.rectangle.rounded", circle: "sketch.circle.center", polyin: "sketch.polygon.inscribed", polyout: "sketch.polygon.circumscribed" };

/** A dimension laid out on the sheet (sketch mm): its lines, arrows (tip, direction) and the
 *  value's centre. `px` is the sketch length of one screen pixel. */
type Lay = { lines: V[][]; arrows: [V, V][]; text: V };
const arcPts = (c: V, r: number, a0: number, sw: number): V[] => { const n = Math.max(2, Math.min(120, Math.ceil(Math.abs(sw) / 0.06))); return Array.from({ length: n + 1 }, (_, i) => add(c, mul(fromAngle(a0 + sw * i / n), r))); };
const layout = (f: DimShape, text: V | null | undefined, px: number, away?: V): Lay => {
  const over = 4 * px;
  if (f.k === "linear") {
    // Placed by itself, a linear dimension goes on the side away from the middle of the sketch.
    const n = perp(f.dir), m = mul(add(f.p0, f.p1), 0.5), side = away && dot(sub(m, away), n) < -1e-9 ? -1 : 1, t = text ?? [0, side * 22 * px], h = t[1];
    const q0 = add(f.p0, mul(n, h - dot(sub(f.p0, m), n))), q1 = add(f.p1, mul(n, h - dot(sub(f.p1, m), n)));
    const s0 = Math.sign(h - dot(sub(f.p0, m), n)) || 1, s1 = Math.sign(h - dot(sub(f.p1, m), n)) || 1;
    const along = unit(sub(q1, q0)), mid = mul(add(q0, q1), 0.5), tc = add(mid, mul(f.dir, t[0]));
    const lines: V[][] = [[f.p0, add(q0, mul(n, over * s0))], [f.p1, add(q1, mul(n, over * s1))], [q0, q1]];
    // A value set outside its dimension line: the line runs on to it.
    const ta = dot(sub(tc, q0), along), L = dot(sub(q1, q0), along);
    if (ta < 0) lines.push([q0, add(q0, mul(along, ta))]); else if (ta > L) lines.push([q1, add(q0, mul(along, ta))]);
    return { lines, arrows: [[q0, mul(along, -1)], [q1, along]], text: tc };
  }
  if (f.k === "radial") {
    const t = text ?? mul([Math.SQRT1_2, Math.SQRT1_2], f.r + 18 * px), u = unit(t), tc = add(f.c, t), edge = add(f.c, mul(u, f.r)), far = Math.hypot(t[0], t[1]);
    const lines: V[][] = f.dia ? [[add(f.c, mul(u, -f.r)), far > f.r ? tc : edge]] : [[f.c, far > f.r ? tc : edge]];
    const arrows: [V, V][] = f.dia ? [[edge, u], [add(f.c, mul(u, -f.r)), mul(u, -1)]] : [[edge, u]];
    return { lines, arrows, text: tc };
  }
  if (f.k === "angular") {
    const a0 = Math.atan2(f.d0[1], f.d0[0]), t = text ?? mul(fromAngle(a0 + f.sweep / 2), 48 * px), R = Math.hypot(t[0], t[1]);
    const e0 = add(f.v, mul(fromAngle(a0), R)), e1 = add(f.v, mul(fromAngle(a0 + f.sweep), R));
    return { lines: [arcPts(f.v, R, a0, f.sweep), [f.v, e0], [f.v, e1]], arrows: [[e0, perp(fromAngle(a0)).map(x => -x) as V], [e1, perp(fromAngle(a0 + f.sweep))]], text: add(f.v, t) };
  }
  const t = text ?? mul(fromAngle(f.start + f.sweep / 2), f.r + 20 * px), R = Math.hypot(t[0], t[1]);
  const e0 = add(f.c, mul(fromAngle(f.start), R)), e1 = add(f.c, mul(fromAngle(f.start + f.sweep), R));
  return { lines: [arcPts(f.c, R, f.start, f.sweep)], arrows: [[e0, perp(fromAngle(f.start)).map(x => -x) as V], [e1, perp(fromAngle(f.start + f.sweep))]], text: add(f.c, t) };
};
/** Where a value centred at `at` is kept, relative to its dimension (as the engine keeps it):
 *  along and across from the middle of a linear one, else from its centre or vertex. */
const encode = (f: DimShape, at: V): V => {
  if (f.k === "linear") { const r = sub(at, mul(add(f.p0, f.p1), 0.5)); return [dot(r, f.dir), dot(r, perp(f.dir))]; }
  return sub(at, f.k === "angular" ? f.v : f.c);
};
const isAngle = (m: CadMark) => m.name.startsWith("Angular") || m.name.includes("Angle") || m.name.includes("Sweep");
/** A dimension's value as the sheet writes it: R for a radius, Ø a diameter, ° an angle; a
 *  reference (driven) size in brackets. */
const valueText = (m: CadMark) => {
  if (m.value === null) return "";
  const v = m.name.startsWith("Diameter") ? `Ø${+m.value.toPrecision(5)}` : m.name.startsWith("Radi") ? `R${+m.value.toPrecision(5)}` : isAngle(m) ? `${+m.value.toPrecision(4)}°` : `${+m.value.toPrecision(5)}`;
  return m.driven ? `(${v})` : v;
};
/** Names a constraint for its tooltip. */
const NAMES: Record<string, string> = { Coincident: "Coincident: two points held together", PointOnCurve: "Point on curve", Horizontal: "Horizontal (level)", Vertical: "Vertical (upright)", HorizontalPoints: "Level with each other", VerticalPoints: "Upright with each other", Parallel: "Parallel", Perpendicular: "Perpendicular", Collinear: "Collinear: on one line", Tangent: "Tangent", Equal: "Equal size", Concentric: "Concentric: same centre", MidPoint: "Midpoint", Symmetry: "Symmetric about a line", Fix: "Fixed where it is", Smooth: "Smooth (curvature continuous)" };

/** A dimension before it is placed (0.10.16, the user): what is picked and where the pointer is
 *  give its shape, the value it would have, and the engine's type. The engine decides the same way
 *  when it is placed (a line's level, upright or aligned size by where the value goes). */
type Preview = { frame: DimShape; text: V; value: number; angle: boolean; type: string; label: string };
const lineDir = (a: V, b: V, at: V, way: string): V => {
  if (way === "horizontal") return [1, 0];
  if (way === "vertical") return [0, 1];
  const inX = Math.min(a[0], b[0]) <= at[0] && at[0] <= Math.max(a[0], b[0]), inY = Math.min(a[1], b[1]) <= at[1] && at[1] <= Math.max(a[1], b[1]);
  const L = Math.hypot(b[0] - a[0], b[1] - a[1]), level = Math.abs(b[1] - a[1]) <= 1e-9 * L, upright = Math.abs(b[0] - a[0]) <= 1e-9 * L;
  if (!level && !upright && inX && !inY) return [1, 0];
  if (!level && !upright && inY && !inX) return [0, 1];
  return unit(sub(b, a));
};
const signedAngle = (a: V, b: V) => Math.atan2(a[0] * b[1] - a[1] * b[0], dot(a, b));
export const dimPreview = (s: CadSketch | null | undefined, ents: string[], at: V, way: string): Preview | null => {
  if (!s || !ents.length) return null;
  const type = DIM_WAYS.find(w => w.k === way)?.type ?? "auto";
  const pt = (id: string): V | null => (s.points.find(q => q.id === id)?.at as V | undefined) ?? null;
  const cv = (id: string) => s.curves.find(c => c.id === id) ?? null;
  const ends = (c: CadCurve): [V, V] => [c.pts[0] as V, c.pts[c.pts.length - 1] as V];
  const centre = (c: CadCurve): V | null => c.center ? pt(c.center) : null;
  const linear = (a: V, b: V, dir: V): Preview => {
    const frame: DimShape = { k: "linear", p0: a, p1: b, dir };
    const v = Math.abs(dot(sub(b, a), dir));
    return { frame, text: encode(frame, at), value: v, angle: false, type, label: `${+v.toPrecision(5)}` };
  };
  const [e0, e1] = ents;
  const c0 = cv(e0), c1 = e1 ? cv(e1) : null, p0 = pt(e0), p1 = e1 ? pt(e1) : null;
  if (ents.length === 1) {
    if (c0 && c0.kind === "line") {
      const [a, b] = ends(c0);
      if (way === "radius" || way === "diameter") return null;
      if (way === "angle") {
        const sweep = Math.atan2(b[1] - a[1], b[0] - a[0]), frame: DimShape = { k: "angular", v: a, d0: [1, 0], sweep };
        return { frame, text: sub(at, a), value: Math.abs(sweep) * 180 / Math.PI, angle: true, type, label: `${+(Math.abs(sweep) * 180 / Math.PI).toPrecision(4)}°` };
      }
      return linear(a, b, lineDir(a, b, at, way));
    }
    if (c0 && (c0.kind === "circle" || c0.kind === "arc")) {
      const c = centre(c0); if (!c) return null;
      const r = Math.hypot(c0.pts[0][0] - c[0], c0.pts[0][1] - c[1]);
      const dia = way === "diameter" || (way !== "radius" && c0.kind === "circle");
      const frame: DimShape = { k: "radial", c, r, dia };
      return { frame, text: sub(at, c), value: dia ? 2 * r : r, angle: false, type, label: `${dia ? "Ø" : "R"}${+(dia ? 2 * r : r).toPrecision(5)}` };
    }
    return null;
  }
  // Two items: points and the centres of round curves stand for themselves.
  const asPt = (c: CadCurve | null, p: V | null): V | null => p ?? (c && c.kind !== "line" ? centre(c) : null);
  const q0 = asPt(c0, p0), q1 = asPt(c1, p1);
  if (q0 && q1) return linear(q0, q1, lineDir(q0, q1, at, way));
  const ln = (c: CadCurve | null) => c && c.kind === "line" ? ends(c) : null;
  const L0 = ln(c0), L1 = ln(c1);
  const foot = (q: V, [a, b]: [V, V]): V => { const u = unit(sub(b, a)); return add(a, mul(u, dot(sub(q, a), u))); };
  if (q0 && L1) { const f = foot(q0, L1); return Math.hypot(f[0] - q0[0], f[1] - q0[1]) < 1e-9 ? null : linear(q0, f, unit(sub(f, q0))); }
  if (q1 && L0) { const f = foot(q1, L0); return Math.hypot(f[0] - q1[0], f[1] - q1[1]) < 1e-9 ? null : linear(f, q1, unit(sub(q1, f))); }
  if (L0 && L1) {
    const u0 = unit(sub(L0[1], L0[0])), u1 = unit(sub(L1[1], L1[0])), cr = u0[0] * u1[1] - u0[1] * u1[0];
    if (Math.abs(cr) < 1e-9 && way !== "angle") { const f = foot(L0[0], L1); return Math.hypot(f[0] - L0[0][0], f[1] - L0[0][1]) < 1e-9 ? null : linear(L0[0], f, unit(sub(f, L0[0]))); }
    if (Math.abs(cr) < 1e-9) return null;
    // Where the two lines cross, and the one of the four angles the pointer is in.
    const t = dot(perp(u1), sub(L1[0], L0[0])) / dot(perp(u1), u0), v = add(L0[0], mul(u0, t)), w = sub(at, v);
    for (const [s0, s1] of [[1, 1], [1, -1], [-1, 1], [-1, -1]]) {
      const A = mul(u0, s0), B = mul(u1, s1), sw = signedAngle(A, B), aw = signedAngle(A, w);
      if (Math.sign(aw) === Math.sign(sw) && Math.abs(aw) <= Math.abs(sw)) {
        const frame: DimShape = { k: "angular", v, d0: A, sweep: sw }, deg = Math.abs(sw) * 180 / Math.PI;
        return { frame, text: w, value: deg, angle: true, type: way === "smart" || way === "measure" ? "auto" : type, label: `${+deg.toPrecision(4)}°` };
      }
    }
  }
  return null;
};

export const SketchCanvas = () => {
  let svg!: SVGSVGElement;
  const [box, setBox] = createSignal({ w: 800, h: 600 });
  const [view, setView] = [sheetView, setSheetView];
  const [hover, setHover] = createSignal<P2 | null>(null);
  /** The pointer on the sheet (sketch mm), unsnapped: where a dimension being placed follows. */
  const [ptr, setPtr] = createSignal<V | null>(null);
  /** A size read with Measure, pinned where it was clicked (0.10.16). */
  const [measured, setMeasured] = createSignal<{ ents: string[]; at: V; x: number; y: number; pv: Preview } | null>(null);
  /** What the pointer is over: a dimension or constraint (its id), to light up what it ties. */
  const [lit, setLit] = createSignal<string | null>(null);
  /** The level or upright lock shown while a line is drawn ("H", "V"), and a point snapped to. */
  const [infer, setInfer] = createSignal<{ h: boolean; v: boolean; key: boolean }>({ h: false, v: false, key: false });
  /** Sizes typed while drawing, by role (0.10.11). */
  const [typed, setTyped] = createSignal<Record<string, string>>({});
  /** A dimension's value being dragged: its id and where it is now (sketch mm). */
  const [dragText, setDragText] = createSignal<{ id: string; at: V; moved: boolean } | null>(null);
  const sk = () => activeSketch();
  const px = () => 1 / view().s;
  const toPx = (p: P2): P2 => { const v = view(), b = box(); return [b.w / 2 + (p[0] - v.cx) * v.s, b.h / 2 - (p[1] - v.cy) * v.s]; };
  const toMm = (x: number, y: number): P2 => { const v = view(), b = box(); return [v.cx + (x - b.w / 2) / v.s, v.cy - (y - b.h / 2) / v.s]; };
  const nice = (v: number) => { const p = 10 ** Math.floor(Math.log10(v)), k = v / p; return (k <= 1 ? 1 : k <= 2 ? 2 : k <= 5 ? 5 : 10) * p; };
  const step = () => nice(12 / view().s);
  /** Ends, centres and the origin: the points a click snaps to. */
  const keys = (): P2[] => [[0, 0], ...(sk()?.points ?? []).map(q => q.at)];
  const snapKey = (x: number, y: number): P2 | null => { for (const k of keys()) { const q = toPx(k); if (Math.hypot(q[0] - x, q[1] - y) < 9) return k; } return null; };
  const snap = (x: number, y: number): P2 => {
    const k = snapKey(x, y); if (k) return k;
    const p = toMm(x, y); if (!snapOn()) return p;
    const g = step(); return [Math.round(p[0] / g) * g, Math.round(p[1] / g) * g];
  };
  /** The point under the pointer as the tool will use it: snapped, then held level or upright
   *  with the last point of a line when within a few pixels of it (shown as H or V). */
  const place0 = (x: number, y: number): P2 => {
    const k = snapKey(x, y), p = k ?? snap(x, y), t = cadTool(), dr = draft();
    let h = false, v = false;
    if (!k && t === "line" && dr.length) {
      const a = dr[dr.length - 1], ap = toPx(a);
      if (Math.abs(y - ap[1]) < 8) { p[1] = a[1]; h = true; } else if (Math.abs(x - ap[0]) < 8) { p[0] = a[0]; v = true; }
    }
    setInfer({ h, v, key: !!k });
    return p;
  };
  /** Fits the sheet to what the sketch has (or about 200 mm across when it is empty). */
  const fitSheet = () => {
    const pts = (sk()?.curves ?? []).flatMap(c => c.pts);
    // The panel on the right covers PANEL px: the sketch is fitted in what is left of the sheet.
    const PANEL = 256, W = Math.max(200, box().w - PANEL);
    if (pts.length) { const xs = pts.map(p => p[0]), ys = pts.map(p => p[1]); const w = Math.max(...xs) - Math.min(...xs), h = Math.max(...ys) - Math.min(...ys), sc = Math.min(8, 0.6 * Math.min(W / (w || 1), box().h / (h || 1))); setView({ s: sc, cx: (Math.max(...xs) + Math.min(...xs)) / 2 + PANEL / 2 / sc, cy: (Math.max(...ys) + Math.min(...ys)) / 2 }); }
    // Empty: about 200 mm across for a part, 12 m for a frame (drawn in metres).
    else { const fr = ["frame", "space"].includes(model()?.analysis ?? ""), across = fr ? 12000 : 220, sc = W / across; setView({ s: fr ? sc : Math.max(1, sc), cx: PANEL / 2 / sc + (fr ? across * 0.35 : 0), cy: fr ? across * 0.25 : 0 }); }
  };
  const fitRef = { fit: () => fitSheet() };
  const sizes = () => SIZES[cadTool() ?? ""] ?? [];
  const sizing = () => draft().length > 0 && sizes().length > 0;
  let boxes: HTMLInputElement[] = [];
  onMount(() => {
    const measure = () => { const r = svg.getBoundingClientRect(); setBox({ w: r.width || 800, h: r.height || 600 }); };
    const ro = new ResizeObserver(measure); measure();
    ro.observe(svg); onCleanup(() => ro.disconnect());
    fitSheet();
    const key = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement)?.tagName === "INPUT") return;
      // A size typed while a shape is drawn goes into its first box (0.10.11).
      if (sizing() && /^[0-9.]$/.test(e.key) && boxes[0]) { e.preventDefault(); boxes[0].focus(); boxes[0].value = e.key; setTyped({ ...typed(), [sizes()[0][0]]: e.key }); return; }
      if (e.key === "Enter" && cadTool() === "spline") { endSpline(); return; }
      // Ctrl+A selects every curve of the sketch (0.10.13).
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") { e.preventDefault(); if (!cadTool()) setCadTool("select"); setSel((sk()?.curves ?? []).map(c => c.id)); return; }
      // D picks the Dimension tool (0.10.16, the user), as in most sketchers.
      if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key.toLowerCase() === "d" && !sizing() && !draft().length) { e.preventDefault(); pickDim("smart"); setMeasured(null); return; }
      if (e.key === "Escape" && (dimPick().length || measured()) && !dimEdit()) { setDimPick([]); setMeasured(null); return; }
      if (e.key === "Escape") { if (dimEdit()) { setDimEdit(null); setDimPick([]); } else if (draft().length || picks().length) { setDraft([]); setPicks([]); setTyped({}); } else if (sel().length) setSel([]); else pickTool(null); }
      if ((e.key === "Delete" || e.key === "Backspace") && sel().length) deleteSelected();
    };
    window.addEventListener("keydown", key); onCleanup(() => window.removeEventListener("keydown", key));
  });
  /** The point or curve under (x, y) px: points first (within 8 px), then curves (within 6 px). */
  const pickAt = (x: number, y: number): Pick => {
    const s = sk(), at = toMm(x, y);
    for (const q of s?.points ?? []) { const r = toPx(q.at); if (Math.hypot(r[0] - x, r[1] - y) < 8) return { kind: "point", id: q.id, at: q.at }; }
    let best: { c: CadCurve; d: number } | null = null;
    for (const c of s?.curves ?? []) for (let i = 0; i + 1 < c.pts.length; i++) {
      const a = toPx(c.pts[i]), b = toPx(c.pts[i + 1]), ab = [b[0] - a[0], b[1] - a[1]], L = ab[0] ** 2 + ab[1] ** 2 || 1;
      const t = Math.max(0, Math.min(1, ((x - a[0]) * ab[0] + (y - a[1]) * ab[1]) / L)), dd = Math.hypot(a[0] + t * ab[0] - x, a[1] + t * ab[1] - y);
      if (dd < 8 && (!best || dd < best.d)) best = { c, d: dd };
    }
    return best ? { kind: "curve", id: best.c.id, at, line: best.c.kind === "line" } : { kind: "spot", id: "", at };
  };
  const fits = (n: Need, p: Pick) => n === "spot" ? true : n === "any" ? p.kind !== "spot" : n === "line" ? p.kind === "curve" && !!p.line : p.kind === "curve";
  const edit = async (x: number, y: number, e: PointerEvent) => {
    const t = cadTool()!, p = pickAt(x, y);
    if (t === "select") {
      if (p.kind === "spot") { setSel([]); return; }
      const on = sel().includes(p.id);
      setSel(e.shiftKey || e.ctrlKey ? (on ? sel().filter(i => i !== p.id) : [...sel(), p.id]) : on ? [] : [p.id]);
      return;
    }
    if (t === "dimension") {
      // 0.10.16 (the user): click one item (or two), the dimension follows the pointer, click to
      // place it, and its value box opens there. A click on another item adds it (a distance or
      // an angle between the two).
      if (dimEdit()) { setDimEdit(null); setDimPick([]); return; }
      setMeasured(null);
      const cur = dimPick();
      if (p.kind !== "spot" && cur.length < 2 && !cur.includes(p.id)) { setDimPick([...cur, p.id]); return; }
      if (!cur.length) return;
      const at = toMm(x, y), pv = dimPreview(sk(), cur, at, dimWay());
      if (!pv) { setDimPick([]); return toast(dimWay() === "radius" || dimWay() === "diameter" ? "Pick a circle or an arc for a radius or a diameter." : dimWay() === "angle" ? "Pick two lines that are not parallel for an angle." : "These cannot be dimensioned together: pick a line, a circle or an arc, or two points, a point and a line, or two lines."); }
      if (dimWay() === "measure") { setMeasured({ ents: cur, at, x, y, pv }); setDimPick([]); return; }
      setDimEdit({ entities: cur, x, y, value: String(+pv.value.toPrecision(6)), at, kind: pv.type });
      return;
    }
    const ed = EDITS[t]; if (!ed) return;
    if (ed.sel && !sel().length) return toast("Select the curves first (Select, then click them; Shift adds), then pick " + ed.label + ".");
    const need = ed.picks[picks().length];
    if (!fits(need, p)) return toast(ed.hint[picks().length]);
    const ps = [...picks(), p];
    if (ps.length < ed.picks.length) { setPicks(ps); return; }
    setPicks([]);
    const r = ed.run(ps, sel()); if (!r) return;
    const [cmd, params] = r;
    if (await cadRun(cmd, params) && ed.sel) setSel([]);
  };
  /** A new dimension, or a changed value of one already there (its parameter is set). */
  const applyDim = async () => {
    const de = dimEdit(); if (!de) return;
    const v = de.value.trim();
    if (de.mark) {
      if (!v) return setDimEdit(null);
      if (!de.mark.param) return toast("This is a reference size: it only measures. Make it a driving size first (sketch panel, Driving).");
      if (await cadRun("parameters.change", { name: de.mark.param, expression: v })) setDimEdit(null);
      return;
    }
    const params = { entities: de.entities, ...(v ? { value: isNaN(+v) ? v : +v } : {}), ...(de.kind ? { type: de.kind } : {}), ...(de.at ? { text_at: de.at } : {}) };
    if (await cadRun("sketch.dimension", params)) { setDimEdit(null); setDimPick([]); }
  };
  /** The second point a sized shape uses: from the sizes typed, the rest from the pointer. */
  const num = (k: string) => { const v = typed()[k]; return v !== undefined && v.trim() !== "" && !isNaN(+v) ? +v : null; };
  const sized = (h: P2): P2 => {
    const t = cadTool() ?? "", dr = draft(); if (!dr.length || !SIZES[t]) return h;
    const a = dr[dr.length - 1];
    if (t === "line") { const L = num("length") ?? d(a, h), A = num("angle") !== null ? num("angle")! * Math.PI / 180 : Math.atan2(h[1] - a[1], h[0] - a[0]); return [a[0] + L * Math.cos(A), a[1] + L * Math.sin(A)]; }
    if (t === "rect" || t === "rectr") { const sx = Math.sign(h[0] - a[0]) || 1, sy = Math.sign(h[1] - a[1]) || 1; return [a[0] + sx * (num("width") ?? Math.abs(h[0] - a[0])), a[1] + sy * (num("height") ?? Math.abs(h[1] - a[1]))]; }
    if (t === "rectc") { const sx = Math.sign(h[0] - a[0]) || 1, sy = Math.sign(h[1] - a[1]) || 1; return [a[0] + sx * (num("width") !== null ? num("width")! / 2 : Math.abs(h[0] - a[0])), a[1] + sy * (num("height") !== null ? num("height")! / 2 : Math.abs(h[1] - a[1]))]; }
    if (t === "circle") { const r = num("diameter") !== null ? num("diameter")! / 2 : d(a, h), u = unit(sub(h, a)); return add(a, mul(u, r)); }
    if (t === "polyin" || t === "polyout") { const r = num("radius") ?? d(a, h), u = unit(sub(h, a)); return add(a, mul(u, r)); }
    return h;
  };
  const place = async (p: P2) => {
    const t = cadTool(); if (!t) return;
    const dr = [...draft(), p];
    if (dr.length >= 2 && d(dr[dr.length - 2], p) < 1e-9) return;
    if (dr.length < NEED[t]) { setDraft(dr); return; }
    const c = TOOLS[t].cmd(dr); if (!c) return;
    let params: any = consMode() ? { ...c[1], construction: true } : c[1];
    if (t === "line" && autoCons()) params = { ...params, infer: true };
    // Sizes typed for it: drawn and dimensioned in one step.
    const given = Object.fromEntries(Object.entries(typed()).filter(([, v]) => v.trim() !== "").map(([k, v]) => [k, isNaN(+v) ? v.trim() : +v]));
    const ok = Object.keys(given).length && CMD[t] ? await cadRun("sketch.draw.dimensioned", { command: CMD[t], params, dimensions: given }) : await cadRun(c[0], params);
    setTyped({});
    // A line goes on from where it ended; every other shape starts again.
    setDraft(ok && t === "line" ? [p] : []);
  };
  /** The sizes typed are in: the shape is drawn with them. */
  const placeTyped = () => { const h = hover(); if (h) place(sized(h)); };
  /** A spline's last point is in: draw it through all of them. */
  const endSpline = async () => { const dr = draft(); if (dr.length >= 2 && await cadRun("sketch.spline.fit_point", { points: dr, ...(consMode() ? { construction: true } : {}) })) setDraft([]); };
  let pan: { x: number; y: number; cx: number; cy: number; moved: boolean } | null = null;
  /** A point or curve being dragged (0.10.12): it moves as its constraints allow, live. */
  let drag: { id: string; from: P2; x: number; y: number; moved: boolean; e: PointerEvent } | null = null;
  let live = false, next: P2 | null = null;
  const dragTo = async (to: P2) => {
    if (!drag) return;
    if (live) { next = to; return; }
    live = true;
    try { setCad(await invoke<any>("cad_run", { id: "sketch.drag", params: { entity: drag.id, from: drag.from, to, live: true } })); } catch { /* held where it is */ }
    live = false;
    if (next) { const n = next; next = null; dragTo(n); }
  };
  /** A box being drawn on empty sheet to select what lies inside it (0.10.12). */
  const [boxSel, setBoxSel] = createSignal<{ x0: number; y0: number; x1: number; y1: number; add: boolean } | null>(null);
  const onDown = (e: PointerEvent) => {
    if (e.button === 1 || e.button === 2) { pan = { x: e.clientX, y: e.clientY, cx: view().cx, cy: view().cy, moved: false }; svg.setPointerCapture(e.pointerId); return; }
    if (e.button === 0) {
      const r = svg.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top, t = cadTool();
      // Select: a press on a point or curve may become a drag; on empty sheet, a box.
      if (!t || t === "select") {
        if (!t) setCadTool("select");
        const pk = pickAt(x, y);
        if (pk.kind === "spot") { setBoxSel({ x0: x, y0: y, x1: x, y1: y, add: e.shiftKey || e.ctrlKey }); svg.setPointerCapture(e.pointerId); return; }
        drag = { id: pk.id, from: toMm(x, y), x, y, moved: false, e }; svg.setPointerCapture(e.pointerId); return;
      }
      if (t === "dimension" || EDITS[t]) edit(x, y, e); else place(sized(place0(x, y)));
    }
  };
  const onMove = (e: PointerEvent) => {
    const r = svg.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top;
    if (pan) { if (Math.hypot(e.clientX - pan.x, e.clientY - pan.y) > 3) pan.moved = true; const v = view(); setView({ ...v, cx: pan.cx - (e.clientX - pan.x) / v.s, cy: pan.cy + (e.clientY - pan.y) / v.s }); return; }
    const dt = dragText(); if (dt) { const at = toMm(x, y), q = toPx(dt.at); if (dt.moved || Math.hypot(x - q[0], y - q[1]) > 4) setDragText({ ...dt, at, moved: true }); return; }
    const bs = boxSel(); if (bs) { setBoxSel({ ...bs, x1: x, y1: y }); return; }
    if (drag) { if (drag.moved || Math.hypot(x - drag.x, y - drag.y) > 4) { drag.moved = true; dragTo(toMm(x, y)); } return; }
    setHover(place0(x, y)); setPtr(toMm(x, y));
    setTrimAt(cadTool() === "trim" ? pickAt(x, y) : null);
  };
  const onUp = async (e: PointerEvent) => {
    if (pan) { const p0 = pan; pan = null; if (e.button === 2 && !p0.moved) menuAt(e); return; }
    const dt = dragText(); setDragText(null);
    if (dt?.moved) { await cadRun("sketch.dimension_text", { dimension: dt.id, at: dt.at }); return; }
    const bs = boxSel();
    if (bs) {
      setBoxSel(null);
      if (Math.hypot(bs.x1 - bs.x0, bs.y1 - bs.y0) < 5) { if (!bs.add) setSel([]); return; }
      const [xa, xb] = [Math.min(bs.x0, bs.x1), Math.max(bs.x0, bs.x1)], [ya, yb] = [Math.min(bs.y0, bs.y1), Math.max(bs.y0, bs.y1)];
      const inside = (q: P2) => { const v = toPx(q); return v[0] >= xa && v[0] <= xb && v[1] >= ya && v[1] <= yb; };
      const ids = (sk()?.curves ?? []).filter(c => c.pts.every(inside)).map(c => c.id);
      setSel(bs.add ? [...new Set([...sel(), ...ids])] : ids);
      return;
    }
    if (drag) {
      const d0 = drag; drag = null;
      if (d0.moved) { while (live) await new Promise(ok => setTimeout(ok, 15)); await cadRun("sketch.drag_end"); return; }
      edit(d0.x, d0.y, d0.e);
    }
  };
  /** Right-click on a curve or point (0.10.12): what can be done to it, and the constraints on it. */
  const menuAt = (e: PointerEvent) => {
    const r = svg.getBoundingClientRect(), pk = pickAt(e.clientX - r.left, e.clientY - r.top);
    if (pk.kind === "spot") { openMenu({ x: e.clientX, y: e.clientY }, [{ label: "Fit the Sketch", icon: "fit", run: fitRef.fit }, { label: "Finish Sketch", icon: "check", run: finishSketch }]); return; }
    if (!sel().includes(pk.id)) setSel([pk.id]);
    const c = sk()?.curves.find(k => k.id === pk.id);
    const on = marks().filter(m => (m.ents ?? []).includes(pk.id) || (c && [c.start, c.end, c.center].some(q => q && (m.ents ?? []).includes(q)) && m.value === null && m.name !== "Coincident" && (m.ents ?? []).length === 1));
    const items: Item[] = [];
    if (c) items.push({ label: c.construction ? "Make Normal (not construction)" : "Make Construction", icon: "tag", run: () => cadRun("sketch.construction", { curves: [c.id] }) });
    if (c) items.push({ label: "Dimension It", icon: "dist", run: () => { pickDim("smart"); setDimPick([c.id]); } });
    items.push({ label: "Delete", icon: "del", keys: "Del", run: () => cadRun("sketch.delete", { entities: [pk.id] }).then(ok => ok && setSel([])) });
    if (on.length) { items.push("-"); for (const m of on) items.push({ label: `Remove ${m.value !== null ? `the ${valueText(m)} size` : NAMES[m.name]?.split(":")[0] ?? m.name}`, icon: "clear", run: () => cadRun("sketch.delete", { entities: [m.id] }) }); }
    openMenu({ x: e.clientX, y: e.clientY }, items);
  };
  /** The curve under the pointer with the Trim tool, and the piece of it Trim would cut away. */
  const [trimAt, setTrimAt] = createSignal<Pick | null>(null);
  const trimPiece = createMemo((): P2[] | null => {
    const pk = trimAt(); if (!pk || pk.kind !== "curve") return null;
    const curves = sk()?.curves ?? [], c = curves.find(k => k.id === pk.id); if (!c || c.pts.length < 2) return null;
    const P = c.pts, cum = [0];
    for (let i = 1; i < P.length; i++) cum.push(cum[i - 1] + d(P[i - 1], P[i]));
    const L = cum[cum.length - 1], closed = d(P[0], P[P.length - 1]) < 1e-9 * Math.max(1, L);
    // Where the pointer is along it, and where other curves cross it (by length from its start).
    let s0 = 0, best = Infinity;
    for (let i = 0; i + 1 < P.length; i++) { const a = P[i], b = P[i + 1], ab = sub(b, a), t = Math.max(0, Math.min(1, dot(sub(pk.at, a), ab) / (dot(ab, ab) || 1))), q = add(a, mul(ab, t)), dd = d(q, pk.at); if (dd < best) { best = dd; s0 = cum[i] + t * d(a, b); } }
    const cuts: number[] = [];
    for (const o of curves) {
      if (o.id === c.id) continue;
      for (let i = 0; i + 1 < P.length; i++) for (let j = 0; j + 1 < o.pts.length; j++) {
        const a = P[i], b = P[i + 1], p2 = o.pts[j], q2 = o.pts[j + 1], r1 = sub(b, a), r2 = sub(q2, p2), den = r1[0] * r2[1] - r1[1] * r2[0];
        if (Math.abs(den) < 1e-12) continue;
        const w = sub(p2, a), t = (w[0] * r2[1] - w[1] * r2[0]) / den, u = (w[0] * r1[1] - w[1] * r1[0]) / den;
        if (t >= -1e-9 && t <= 1 + 1e-9 && u >= -1e-9 && u <= 1 + 1e-9) cuts.push(cum[i] + t * d(a, b));
      }
    }
    const inner = cuts.filter(v => v > 1e-6 * L && v < L - 1e-6 * L || closed);
    let lo = 0, hi = L;
    const below = inner.filter(v => v < s0), above = inner.filter(v => v > s0);
    if (below.length) lo = Math.max(...below); else if (closed && above.length) lo = Math.max(...above) - L;
    if (above.length) hi = Math.min(...above); else if (closed && below.length) hi = Math.min(...below) + L;
    if (closed && !inner.length) return P;
    const at = (sv: number): P2 => { let v = ((sv % L) + L) % L; if (!closed) v = Math.max(0, Math.min(L, sv)); let i = 1; while (i < cum.length - 1 && cum[i] < v) i++; const t = (v - cum[i - 1]) / ((cum[i] - cum[i - 1]) || 1); return add(P[i - 1], mul(sub(P[i], P[i - 1]), t)) as P2; };
    const out: P2[] = [at(lo)];
    for (let k = 0; k < 2 * cum.length; k++) { const base = k < cum.length ? cum[k] : cum[k - cum.length] + L; if (base > lo && base < hi) out.push(at(base)); }
    out.push(at(hi));
    return out;
  });
  const onWheel = (e: WheelEvent) => {
    e.preventDefault(); const r = svg.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top, before = toMm(x, y);
    const v = view(), s = Math.min(400, Math.max(0.02, v.s * (e.deltaY < 0 ? 1.2 : 1 / 1.2))), b = box();
    setView({ s, cx: before[0] - (x - b.w / 2) / s, cy: before[1] + (y - b.h / 2) / s });
  };
  const poly = (pts: P2[]) => pts.map(p => toPx(p).map(v => v.toFixed(1)).join(",")).join(" ");
  /** The tool's rubber band: the shape it would draw with the pointer (and the sizes typed) as its next point. */
  const band = (): P2[][] => {
    const t = cadTool(), h0 = hover(); if (!t || !h0 || !draft().length) return [];
    const h = sized(h0), p = [...draft(), h], a = p[0], b = p[1];
    const circ = (o: P2, r: number, n = 64, a0 = 0, sw = 360): P2[] => Array.from({ length: n + 1 }, (_, i) => { const t2 = (a0 + sw * i / n) * Math.PI / 180; return [o[0] + r * Math.cos(t2), o[1] + r * Math.sin(t2)]; });
    switch (t) {
      case "circle": return [circ(a, d(a, b))];
      case "circle2": return [circ([(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], d(a, b) / 2)];
      case "rect": case "rectr": return [[a, [b[0], a[1]], b, [a[0], b[1]], a]];
      case "ellipse": { const L = d(a, b) || 1, u = [(b[0] - a[0]) / L, (b[1] - a[1]) / L], r2 = p.length > 2 ? minorR(a, b, p[2]) : L / 2; return [Array.from({ length: 65 }, (_, i) => { const t2 = 2 * Math.PI * i / 64; return [a[0] + u[0] * L * Math.cos(t2) - u[1] * r2 * Math.sin(t2), a[1] + u[1] * L * Math.cos(t2) + u[0] * r2 * Math.sin(t2)] as P2; })]; }
      case "rectc": { const q: P2 = [2 * a[0] - b[0], 2 * a[1] - b[1]]; return [[q, [b[0], q[1]], b, [q[0], b[1]], q]]; }
      case "polyin": case "polyout": { const n = sides(), r = d(a, b) / (t === "polyout" ? Math.cos(Math.PI / n) : 1), a0 = ang(a, b) + (t === "polyout" ? 180 / n : 0); return [circ(a, r, n, a0)]; }
      case "polyedge": { const n = sides(), L = d(a, b), R = L / (2 * Math.sin(Math.PI / n)), mid: P2 = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], h2 = L / (2 * Math.tan(Math.PI / n)), u = [(b[0] - a[0]) / L, (b[1] - a[1]) / L], o: P2 = [mid[0] - u[1] * h2, mid[1] + u[0] * h2]; return [circ(o, R, n, ang(o, a))]; }
      case "slotc": case "slot": { const L = d(a, b) || 1, u = [(b[0] - a[0]) / L, (b[1] - a[1]) / L], w = slotW() / 2, n: P2 = [-u[1] * w, u[0] * w]; const [p0, p1] = t === "slot" ? [[a[0] + u[0] * w, a[1] + u[1] * w] as P2, [b[0] - u[0] * w, b[1] - u[1] * w] as P2] : [a, b]; return [[[p0[0] + n[0], p0[1] + n[1]], [p1[0] + n[0], p1[1] + n[1]]], [[p0[0] - n[0], p0[1] - n[1]], [p1[0] - n[0], p1[1] - n[1]]], circ(p0, w, 24, ang(p0, p1) + 90, 180), circ(p1, w, 24, ang(p0, p1) - 90, 180)]; }
      default: return [p];
    }
  };
  /** The band's sizes as they would be now (shown in the size boxes as placeholders). */
  const liveSize = (role: string) => {
    const t = cadTool() ?? "", h0 = hover(), dr = draft(); if (!h0 || !dr.length) return "";
    const a = dr[dr.length - 1], h = sized(h0), f = (v: number) => String(+v.toPrecision(4));
    if (role === "length") return f(d(a, h));
    if (role === "angle") return f(Math.atan2(h[1] - a[1], h[0] - a[0]) * 180 / Math.PI);
    if (role === "width") return f(Math.abs(h[0] - a[0]) * (t === "rectc" ? 2 : 1));
    if (role === "height") return f(Math.abs(h[1] - a[1]) * (t === "rectc" ? 2 : 1));
    if (role === "diameter") return f(2 * d(a, h));
    if (role === "radius") return f(d(a, h));
    return "";
  };
  const gridLines = () => {
    // Big squares with small squares inside (0.7.2): 1 → 5, 2 → 10, 5 → 50, as on the 3D floor.
    const g = step(), mant = Math.round(g / 10 ** Math.floor(Math.log10(g) + 1e-9)), G = g * (mant === 5 ? 10 : 5);
    const isMaj = (v: number) => Math.abs(v / G - Math.round(v / G)) < 1e-6;
    const b = box(), lo = toMm(0, b.h), hi = toMm(b.w, 0), out: { x1: number; y1: number; x2: number; y2: number; major: boolean }[] = [];
    for (let i = Math.ceil(lo[0] / g); i * g <= hi[0]; i++) { const x = i * g, px0 = toPx([x, 0])[0]; out.push({ x1: px0, y1: 0, x2: px0, y2: b.h, major: isMaj(x) }); }
    for (let i = Math.ceil(lo[1] / g); i * g <= hi[1]; i++) { const y = i * g, py = toPx([0, y])[1]; out.push({ x1: 0, y1: py, x2: b.w, y2: py, major: isMaj(y) }); }
    return out;
  };
  const hint = () => {
    const t = cadTool();
    if (!t || t === "select") return sel().length ? `${sel().length} selected: Delete removes them; the sketch panel has more` : "Click to select (Shift adds), drag a point or curve to move it, drag on empty sheet to box-select; double-click a dimension to change it; right-click for more";
    if (t === "dimension") {
      const w = DIM_WAYS.find(k => k.k === dimWay())!;
      if (dimEdit()) return "Type the size (or a parameter, W / 2) and press Enter; Esc leaves it";
      if (measured()) return "Keep it as a reference size, or click another item to measure again";
      if (dimPick().length) return `${w.label}: move to where the value goes and click to place it, or click a second item to measure between the two (Esc starts again)`;
      return `${w.label}: click a line, a circle or an arc, or a point and then another item (D picks this tool; ▾ on Dimension for the other kinds)`;
    }
    if (EDITS[t]) return EDITS[t].hint[Math.min(picks().length, EDITS[t].hint.length - 1)];
    if (sizing()) return `${TOOLS[t].hint[Math.min(draft().length, TOOLS[t].hint.length - 1)]}, or type its ${sizes().map(s => s[0]).join(" and ")} (Tab between them, Enter to place)`;
    return TOOLS[t].hint[Math.min(draft().length, TOOLS[t].hint.length - 1)];
  };
  const marks = () => sk()?.marks ?? [];
  /** The middle of what is drawn: dimensions placed by themselves stand away from it. */
  const centre = createMemo((): V => { const ps = (sk()?.points ?? []).map(q => q.at); if (!ps.length) return [0, 0]; const xs = ps.map(q => q[0]), ys = ps.map(q => q[1]); return [(Math.min(...xs) + Math.max(...xs)) / 2, (Math.min(...ys) + Math.max(...ys)) / 2]; });
  const dims = () => marks().filter(m => m.frame && m.value !== null);
  /** Constraint icons, set beside what they tie and spread out where several meet. */
  const glyphs = createMemo(() => {
    const out: { m: CadMark; x: number; y: number }[] = [], seen = new Map<string, number>();
    for (const m of marks()) {
      if (m.value !== null || m.name === "Coincident" || m.name.startsWith("Pattern")) continue;
      const p = toPx(m.at), k = `${Math.round(p[0] / 14)},${Math.round(p[1] / 14)}`, n = seen.get(k) ?? 0; seen.set(k, n + 1);
      out.push({ m, x: p[0] + 10 + n * 16, y: p[1] - 12 });
    }
    return out;
  });
  const litEnts = () => { const id = lit(); if (!id) return new Set<string>(); return new Set(marks().find(m => m.id === id)?.ents ?? []); };
  const picked = (id: string) => sel().includes(id) || picks().some(p => p.id === id) || (dimEdit()?.entities.includes(id) ?? false) || dimPick().includes(id) || (measured()?.ents.includes(id) ?? false);
  const openEnds = createMemo(() => {
    const s = sk(); if (!s) return [] as V[];
    const n = new Map<string, number>();
    for (const c of s.curves) if (!c.construction && c.kind !== "circle" && c.kind !== "ellipse") for (const id of [c.start, c.end]) if (id) n.set(id, (n.get(id) ?? 0) + 1);
    return [...n].filter(([, k]) => k === 1).map(([id]) => s.points.find(q => q.id === id)?.at as V | undefined).filter((q): q is V => !!q);
  });
  /** The dimension being placed, drawn where it would go: following the pointer, or held while its value is typed. */
  const placing = createMemo(() => {
    if (cadTool() !== "dimension") return null;
    const de = dimEdit(); if (de && de.at && !de.mark) return dimPreview(sk(), de.entities, de.at, dimWay());
    const m = measured(); if (m) return m.pv;
    const q = ptr(); return dimPick().length && q ? dimPreview(sk(), dimPick(), q, dimWay()) : null;
  });
  const conflicted = () => new Set((sk()?.conflicts ?? []).flatMap(id => marks().find(m => m.id === id)?.ents ?? []));
  /** A pointer press on a dimension's value or a constraint icon: select it (Shift adds), or start dragging a value. */
  const markDown = (e: PointerEvent, m: CadMark) => {
    e.stopPropagation();
    if (e.button !== 0) return;
    const t = cadTool(); if (t && t !== "select" && t !== "dimension") return;
    if (!t) setCadTool("select");
    const on = sel().includes(m.id);
    setSel(e.shiftKey || e.ctrlKey ? (on ? sel().filter(i => i !== m.id) : [...sel(), m.id]) : [m.id]);
    if (m.frame) { const r = svg.getBoundingClientRect(); setDragText({ id: m.id, at: toMm(e.clientX - r.left, e.clientY - r.top), moved: false }); }
  };
  /** Right-click on a dimension or a constraint icon (0.10.12). */
  const markMenu = (e: MouseEvent, m: CadMark) => {
    e.preventDefault(); e.stopPropagation(); setSel([m.id]);
    const items: Item[] = m.value !== null
      ? [{ label: "Change the Size…", icon: "dist", run: () => editMark(e, m) }, { label: m.driven ? "Make It Driving" : "Make It a Reference (measure only)", icon: "units", run: () => cadRun("sketch.toggle_driven", { constraint: m.id }) }, { label: "Move Its Value Back", icon: "undo", run: () => cadRun("sketch.dimension_text", { dimension: m.id, reset: true }) }, { label: "Delete", icon: "del", run: () => cadRun("sketch.delete", { entities: [m.id] }).then(ok => ok && setSel([])) }]
      : [{ label: `Remove ${NAMES[m.name]?.split(":")[0] ?? m.name}`, icon: "clear", run: () => cadRun("sketch.delete", { entities: [m.id] }).then(ok => ok && setSel([])) }];
    openMenu({ x: e.clientX, y: e.clientY }, items);
  };
  const editMark = (e: MouseEvent, m: CadMark) => {
    e.stopPropagation(); const r = svg.getBoundingClientRect();
    setDimEdit({ entities: m.ents ?? [], x: e.clientX - r.left, y: e.clientY - r.top, value: m.value === null ? "" : String(+m.value.toPrecision(6)), mark: m });
  };
  return (
    <div class="cadsheet">
      <svg ref={svg} onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp} onWheel={onWheel} onContextMenu={e => e.preventDefault()} onPointerLeave={() => { setHover(null); setTrimAt(null); }}
        onDblClick={() => { if (cadTool() === "line") setDraft([]); if (cadTool() === "spline") endSpline(); }}>
        <For each={gridLines()}>{l => <line x1={l.x1} y1={l.y1} x2={l.x2} y2={l.y2} class={l.major ? "gmaj" : "gmin"} />}</For>
        <line class="axx" x1={0} y1={toPx([0, 0])[1]} x2={box().w} y2={toPx([0, 0])[1]} />
        <line class="axy" x1={toPx([0, 0])[0]} y1={0} x2={toPx([0, 0])[0]} y2={box().h} />
        <circle class="origin" cx={toPx([0, 0])[0]} cy={toPx([0, 0])[1]} r={4} />
        <For each={sk()?.curves ?? []}>{c => <polyline class="cv" classList={{ cons: c.construction, free: !c.fixed, on: picked(c.id), lit: litEnts().has(c.id), bad: conflicted().has(c.id) }} points={poly(c.pts)} />}</For>
        <For each={(sk()?.points ?? []).filter(q => showPts() || picked(q.id) || litEnts().has(q.id) || cadTool() === "dimension" || EDITS[cadTool() ?? ""])}>{q => <circle class="spt" classList={{ on: picked(q.id) || litEnts().has(q.id), fixed: q.fixed }} cx={toPx(q.at)[0]} cy={toPx(q.at)[1]} r={3} />}</For>
        <Show when={showDims()}>
          <For each={dims()}>{m => {
            const l = () => { const dt = dragText(); return layout(m.frame!, dt && dt.id === m.id && dt.moved ? encode(m.frame!, dt.at) : m.text, px(), centre()); };
            const tp = () => toPx(l().text);
            return <g class="dim" classList={{ on: sel().includes(m.id), driven: !!m.driven, bad: !!m.failing }} onPointerEnter={() => setLit(m.id)} onPointerLeave={() => setLit(null)}>
              <For each={l().lines}>{ln => <polyline points={poly(ln)} />}</For>
              <For each={l().arrows}>{([tip, dir]) => { const a = toPx(tip), u = unit([dir[0], -dir[1]]), n2 = perp(u), b0 = add(a, add(mul(u, -9), mul(n2, 3))), b1 = add(a, add(mul(u, -9), mul(n2, -3))); return <polygon class="arw" points={`${a[0]},${a[1]} ${b0[0]},${b0[1]} ${b1[0]},${b1[1]}`} />; }}</For>
              <g class="dval" onPointerDown={e => markDown(e, m)} onDblClick={e => editMark(e, m)} onContextMenu={e => markMenu(e, m)}>
                <rect x={tp()[0] - valueText(m).length * 3.7 - 5} y={tp()[1] - 9} width={valueText(m).length * 7.4 + 10} height={18} rx={3} />
                <text x={tp()[0]} y={tp()[1] + 4}>{valueText(m)}</text>
              </g>
            </g>;
          }}</For>
        </Show>
        {/* 0.10.19: open ends: points where one curve ends and no other meets it. */}
        <Show when={showOpen()}><For each={openEnds()}>{q => <circle class="openend" cx={toPx(q)[0]} cy={toPx(q)[1]} r={7}><title>An open end: only one curve ends here</title></circle>}</For></Show>
        <Show when={placing()}>{pv => {
          const l = () => layout(pv().frame, pv().text, px()), tp = () => toPx(l().text), txt = () => dimWay() === "measure" ? `(${pv().label})` : pv().label;
          return <g class="dim placing" classList={{ driven: dimWay() === "measure" }}>
            <For each={l().lines}>{ln => <polyline points={poly(ln)} />}</For>
            <For each={l().arrows}>{([tip, dir]) => { const a = toPx(tip), u = unit([dir[0], -dir[1]]), n2 = perp(u), b0 = add(a, add(mul(u, -9), mul(n2, 3))), b1 = add(a, add(mul(u, -9), mul(n2, -3))); return <polygon class="arw" points={`${a[0]},${a[1]} ${b0[0]},${b0[1]} ${b1[0]},${b1[1]}`} />; }}</For>
            <Show when={!dimEdit()}><g class="dval"><rect x={tp()[0] - txt().length * 3.7 - 5} y={tp()[1] - 9} width={txt().length * 7.4 + 10} height={18} rx={3} /><text x={tp()[0]} y={tp()[1] + 4}>{txt()}</text></g></Show>
          </g>;
        }}</Show>
        <Show when={showCons()}>
          <For each={glyphs()}>{g => <g class="glyph" classList={{ on: sel().includes(g.m.id), bad: !!g.m.failing, dim: !!g.m.redundant }} onPointerEnter={() => setLit(g.m.id)} onPointerLeave={() => setLit(null)} onPointerDown={e => markDown(e, g.m)} onContextMenu={e => markMenu(e, g.m)}>
            <title>{NAMES[g.m.name] ?? g.m.name}{g.m.failing ? " — cannot be met with the others" : g.m.redundant ? " — already implied by the others" : ""}</title>
            <rect x={g.x - 7} y={g.y - 7} width={14} height={14} rx={2} /><text x={g.x} y={g.y + 4}>{BADGE[g.m.name] ?? g.m.name.slice(0, 1)}</text></g>}</For>
        </Show>
        <For each={band()}>{b => <polyline class="band" points={poly(b)} />}</For>
        <Show when={trimPiece()}>{tp => <polyline class="trimcut" points={poly(tp())} />}</Show>
        <Show when={boxSel()}>{bs => <rect class="boxsel" x={Math.min(bs().x0, bs().x1)} y={Math.min(bs().y0, bs().y1)} width={Math.abs(bs().x1 - bs().x0)} height={Math.abs(bs().y1 - bs().y0)} />}</Show>
        <For each={draft()}>{p => <circle class="dpt" cx={toPx(p)[0]} cy={toPx(p)[1]} r={3.5} />}</For>
        <Show when={hover()}>{h => <>
          <circle class="hpt" classList={{ key: infer().key }} cx={toPx(sized(h()))[0]} cy={toPx(sized(h()))[1]} r={infer().key ? 6 : 4} />
          <Show when={(infer().h || infer().v) && draft().length}><line class="guide" x1={toPx(draft()[draft().length - 1])[0]} y1={toPx(draft()[draft().length - 1])[1]} x2={toPx(h())[0]} y2={toPx(h())[1]} />
            <g class="glyph infer"><rect x={toPx(h())[0] + 10} y={toPx(h())[1] + 8} width={14} height={14} rx={2} /><text x={toPx(h())[0] + 17} y={toPx(h())[1] + 19}>{infer().h ? "H" : "V"}</text></g></Show>
        </>}</Show>
      </svg>
      <Show when={sizing() && hover()}>{_ => { boxes = []; const h = () => toPx(hover()!); return <div class="sizebox" style={{ left: `${Math.min(h()[0] + 18, box().w - 270 - 92 * sizes().length)}px`, top: `${Math.min(h()[1] + 18, box().h - 90)}px` }}>
        <For each={sizes()}>{([role, lab], i) => <label><span>{lab}</span><input class="mono" ref={el => { boxes[i()] = el; }} value={typed()[role] ?? ""} placeholder={liveSize(role)} title={`${role}: type a size (mm${role === "angle" ? ", degrees" : ""}) or a parameter name; Tab to the next, Enter to place`}
          onInput={e => setTyped({ ...typed(), [role]: e.currentTarget.value })} onKeyDown={e => { if (e.key === "Enter") { e.preventDefault(); placeTyped(); } if (e.key === "Escape") { setTyped({}); (e.currentTarget as HTMLInputElement).blur(); } }} /></label>}</For>
      </div>; }}</Show>
      <Show when={dimEdit()}>{de => <div class="dimbox" classList={{ at: !!de().at }} style={de().at ? { left: `${Math.max(4, Math.min(de().x - 46, box().w - 256 - 240))}px`, top: `${Math.max(4, de().y - 15)}px` } : { left: `${de().x + 10}px`, top: `${de().y - 34}px` }}>
        <input class="mono" value={de().value} ref={el => setTimeout(() => { el.focus(); el.select(); })} onInput={e => setDimEdit({ ...de(), value: e.currentTarget.value })}
          onKeyDown={e => { if (e.key === "Enter") applyDim(); if (e.key === "Escape") setDimEdit(null); }} placeholder="size (mm), or W / 2" /><span>{(de().mark && isAngle(de().mark!)) || (!de().mark && placing()?.angle) ? "°" : "mm"}</span>
        <button class="btn sm pri" onClick={applyDim}>OK</button></div>}</Show>
      <Show when={measured()}>{m => <div class="dimbox measure" style={{ left: `${Math.max(4, Math.min(m().x + 14, box().w - 256 - 300))}px`, top: `${Math.max(4, m().y + 14)}px` }}>
        <span class="mono"><b>{m().pv.label}</b>{m().pv.angle ? "" : " mm"}</span>
        <button class="btn sm" title="Keep this size on the sketch as a reference: it shows the size and follows the sketch, but does not fix it" onClick={async () => { const x = m(); if (await cadRun("sketch.dimension", { entities: x.ents, type: x.pv.type, driven: true, text_at: x.at })) setMeasured(null); }}>Keep as Reference</button>
        <button class="btn sm" title="Close (Esc)" onClick={() => setMeasured(null)}>×</button></div>}</Show>
      <div class="cadhint"><b>{sk()?.name ?? "Sketch"}</b><span>{hint()}</span>
        <Show when={hover()}>{h => <span class="mono">{fmt("coord", h()[0] * 1e-3)}, {fmt("coord", h()[1] * 1e-3)}</span>}</Show></div>
      <SketchPanel fit={fitSheet} />
    </div>
  );
};

// ---------------------------------------------------------------- the sketch panel

/** The most freedom each sketch has had (for the freedom bar's length). */
const most = new Map<number, number>();
/** The panel on the right while sketching (0.10.11, the user): how defined the sketch is, how the
 *  next curves are drawn, what the sheet shows, what is selected, and Finish or Cancel. */
const SketchPanel = (p: { fit: () => void }) => {
  const sk = () => activeSketch();
  const dof = () => sk()?.dof ?? 0;
  const over = () => (sk()?.conflicts ?? []).length;
  const frac = () => { const s = sk(); if (!s) return 0; const m = Math.max(most.get(s.id) ?? 0, dof()); most.set(s.id, m); return m ? 1 - dof() / m : 1; };
  const selMarks = () => (sk()?.marks ?? []).filter(m => sel().includes(m.id));
  const oneDim = () => { const m = selMarks(); return m.length === 1 && m[0].value !== null ? m[0] : null; };
  const selCurves = () => (sk()?.curves ?? []).filter(c => sel().includes(c.id));
  return (
    <div class="skpanel" onPointerDown={e => e.stopPropagation()} onPointerUp={e => e.stopPropagation()} onPointerMove={e => e.stopPropagation()} onWheel={e => e.stopPropagation()}>
      <header><b>{sk()?.name ?? "Sketch"}</b><span class="muted">editing</span></header>
      <div class="dof" classList={{ ok: !over() && dof() === 0 && !!sk()?.curves.length, bad: over() > 0 }}>
        <span>{over() ? `Over-defined: ${over()} ${over() === 1 ? "constraint" : "constraints"} cannot be met` : !sk()?.curves.length ? (["frame", "space"].includes(model()?.analysis ?? "") ? "Nothing drawn yet: draw the members as lines" : "Nothing drawn yet: draw a closed shape") : dof() === 0 ? "Fully defined" : `${dof()} ${dof() === 1 ? "size or position" : "sizes or positions"} still free`}</span>
        <div class="bar"><i style={{ width: `${over() ? 100 : sk()?.curves.length ? Math.round(frac() * 100) : 0}%` }} /></div>
      </div>
      <div class="legend3"><span><i class="free" />Free to move</span><span><i class="fixed" />Fixed</span><span><i class="bad" />Cannot be met</span></div>
      <section><h5>Draw as</h5>
        <div class="seg"><button classList={{ on: !consMode() }} onClick={() => setConsMode(false)}>Normal</button><button classList={{ on: consMode() }} onClick={() => setConsMode(true)} title="Dashed guides that dimensions and constraints can use; not part of the shape">Construction</button></div>
      </section>
      <section><h5>Show</h5>
        <label class="chk"><input type="checkbox" checked={showDims()} onChange={e => setShowDims(e.currentTarget.checked)} />Dimensions</label>
        <label class="chk"><input type="checkbox" checked={showCons()} onChange={e => setShowCons(e.currentTarget.checked)} />Constraints</label>
        <label class="chk"><input type="checkbox" checked={showPts()} onChange={e => setShowPts(e.currentTarget.checked)} />Points</label>
        <label class="chk"><input type="checkbox" checked={snapOn()} onChange={e => setSnapOn(e.currentTarget.checked)} />Snap to the grid</label>
        <label class="chk" title="Lines drawn nearly level or upright are held so (H, V), and ends that meet are joined"><input type="checkbox" checked={autoCons()} onChange={e => setAutoCons(e.currentTarget.checked)} />Add constraints as I draw</label>
      </section>
      <Show when={sel().length}>
        <section class="selsec"><h5>Selected ({sel().length})</h5>
          <Show when={oneDim()}>{m => <div class="srow">
            <span>{m().name.replace(/Dimension$/, "")} size</span><b class="mono">{valueText(m())}</b>
            <button class="btn sm" onClick={() => cadRun("sketch.toggle_driven", { constraint: m().id })} title="A driving size holds the geometry; a reference size only measures it">{m().driven ? "Make Driving" : "Make Reference"}</button>
          </div>}</Show>
          <Show when={selMarks().length && !oneDim()}><div class="muted swrap">{selMarks().map(m => NAMES[m.name]?.split(":")[0] ?? m.name).join(", ")}</div></Show>
          <div class="srow">
            <Show when={selCurves().length}><button class="btn sm" onClick={toggleConstruction}>Construction</button></Show>
            <button class="btn sm" onClick={deleteSelected}>Delete</button>
          </div>
        </section>
      </Show>
      <div class="grow" />
      <button class="btn sm" onClick={p.fit} title="Fit the sketch in the view">Look At</button>
      <button class="btn pri" onClick={finishSketch}>Finish Sketch</button>
      <button class="btn" onClick={cancelSketch}>Cancel</button>
    </div>
  );
};
