// Graphs (0.7.7; 0.10.21 one graph for all, with a readout under the pointer, Copy as CSV and Send to
// Datum Plot): a result along a path through a part or a solid (several points, 2D and 3D), a result
// at a point through the increments or the time history, the natural frequencies by mode, and the
// movement and energies of an explicit-dynamics step. The values are the engine's; along a path
// they are read inside the element each point lies in (straight between its corners).
import { For, Show, createSignal } from "solid-js";
import { openDialog, solidRes, partRes, rawResults, modes, model, toast } from "./store";
import { curField, fieldDef } from "./parts";
import { Dialog } from "./ui";
import { num, isBuckle } from "./api";
import { toU, unit, fmt, Q } from "./units";
import { toD, fromD } from "./axes";
import { send } from "./link";

type P3 = [number, number, number];

/** The value of field `v` at point `p` (model axes, m), from the corners of the element holding
 *  it (linear between them), or null outside the solid. Exported for the checks. */
export const sampleAt = (nodes: P3[], tets: number[][], v: number[], p: P3): number | null => {
  for (const t of tets) {
    const [a, b, c, d] = t.map(i => nodes[i]);
    const e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]], e3 = [d[0] - a[0], d[1] - a[1], d[2] - a[2]], q = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    const det = (x: number[], y: number[], z: number[]) => x[0] * (y[1] * z[2] - y[2] * z[1]) - x[1] * (y[0] * z[2] - y[2] * z[0]) + x[2] * (y[0] * z[1] - y[1] * z[0]);
    const D = det(e1, e2, e3); if (Math.abs(D) < 1e-30) continue;
    const l1 = det(q, e2, e3) / D, l2 = det(e1, q, e3) / D, l3 = det(e1, e2, q) / D, l0 = 1 - l1 - l2 - l3, tol = -1e-9;
    if (l0 >= tol && l1 >= tol && l2 >= tol && l3 >= tol) return l0 * v[t[0]] + l1 * v[t[1]] + l2 * v[t[2]] + l3 * v[t[3]];
  }
  return null;
};
/** The same in a plane part: inside the drawing triangle holding the point. */
export const sampleAt2 = (nodes: number[][], tris: number[][], v: number[], p: number[]): number | null => {
  for (const t of tris) {
    const [a, b, c] = t.map(i => nodes[i]), det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]); if (Math.abs(det) < 1e-30) continue;
    const l1 = ((b[0] - p[0]) * (c[1] - p[1]) - (c[0] - p[0]) * (b[1] - p[1])) / det, l2 = ((c[0] - p[0]) * (a[1] - p[1]) - (a[0] - p[0]) * (c[1] - p[1])) / det, l3 = 1 - l1 - l2, tol = -1e-9;
    if (l1 >= tol && l2 >= tol && l3 >= tol) return l1 * v[t[0]] + l2 * v[t[1]] + l3 * v[t[2]];
  }
  return null;
};

// ---------- one graph ----------
export type Line = { name: string; ys: number[]; style?: "dash" | "green" | "ink" };
type Graph = { title: string; x: { name: string; q: Q | ""; v: number[] }; y: { name: string; q: Q | "" }; lines: Line[]; dots?: boolean };
const U = (q: Q | "", v: number) => (q ? toU(q, v) : v), Un = (q: Q | "") => (q ? unit(q) : "");
/** Round steps for an axis from lo to hi: 1, 2 or 5 times a power of ten. */
const ticks = (lo: number, hi: number, n = 5) => {
  const span = hi - lo || Math.abs(hi) || 1, raw = span / n, p = 10 ** Math.floor(Math.log10(raw)), k = raw / p, step = (k >= 5 ? 5 : k >= 2 ? 2 : 1) * p;
  const out: number[] = []; for (let v = Math.ceil(lo / step) * step; v <= hi + step * 1e-9; v += step) out.push(Math.abs(v) < step * 1e-9 ? 0 : v);
  return out;
};
/** The rows of a graph in display units, with a head line of names and units. */
const rowsOf = (g: Graph) => [[`${g.x.name}${Un(g.x.q) ? ` (${Un(g.x.q)})` : ""}`, ...g.lines.map(l => `${l.name}${Un(g.y.q) ? ` (${Un(g.y.q)})` : ""}`)], ...g.x.v.map((x, i) => [num(U(g.x.q, x), 6), ...g.lines.map(l => Number.isFinite(l.ys[i]) ? num(U(g.y.q, l.ys[i]), 6) : "")])];
/** A graph drawn to its box: axes with round ticks, the lines, and the values under the pointer. */
export const Chart = (p: { g: Graph; w?: number; h?: number }) => {
  const W = p.w ?? 560, H = p.h ?? 260, L = 62, R = 16, T = 14, B = 40;
  const xs = () => p.g.x.v.map(v => U(p.g.x.q, v)), all = () => p.g.lines.flatMap(l => l.ys.filter(Number.isFinite).map(v => U(p.g.y.q, v)));
  const xr = () => [Math.min(...xs()), Math.max(...xs())], yr = () => { const a = all(); const lo = Math.min(0, ...a), hi = Math.max(0, ...a); return [lo, hi === lo ? lo + 1 : hi]; };
  const sx = (v: number) => L + (v - xr()[0]) / ((xr()[1] - xr()[0]) || 1) * (W - L - R), sy = (v: number) => H - B - (v - yr()[0]) / (yr()[1] - yr()[0]) * (H - T - B);
  const [at, setAt] = createSignal<number | null>(null);
  const path = (l: Line) => { let d = "", pen = false; l.ys.forEach((y, i) => { if (!Number.isFinite(y)) { pen = false; return; } d += `${pen ? "L" : "M"}${sx(xs()[i]).toFixed(1)} ${sy(U(p.g.y.q, y)).toFixed(1)}`; pen = true; }); return d; };
  const move = (e: PointerEvent) => { const r = (e.currentTarget as SVGSVGElement).getBoundingClientRect(), x = (e.clientX - r.left) * W / r.width; let k = 0; xs().forEach((v, i) => { if (Math.abs(sx(v) - x) < Math.abs(sx(xs()[k]) - x)) k = i; }); setAt(k); };
  const style = (l: Line) => l.style === "dash" ? { "stroke-dasharray": "6 4" } : l.style === "green" ? { stroke: "var(--green)" } : l.style === "ink" ? { stroke: "var(--text)" } : {};
  return <div class="chart">
    <svg class="curve" viewBox={`0 0 ${W} ${H}`} width={W} height={H} role="img" aria-label={p.g.title} onPointerMove={move} onPointerLeave={() => setAt(null)}>
      <For each={ticks(yr()[0], yr()[1])}>{t => <><line class="grid" x1={L} x2={W - R} y1={sy(t)} y2={sy(t)} /><text x={L - 6} y={sy(t) + 3} text-anchor="end" class="lbl">{num(t, 4)}</text></>}</For>
      <For each={ticks(xr()[0], xr()[1], 6)}>{t => <text x={sx(t)} y={H - B + 14} text-anchor="middle" class="lbl">{num(t, 4)}</text>}</For>
      <line class="ax" x1={L} y1={sy(0)} x2={W - R} y2={sy(0)} /><line class="ax" x1={L} y1={T} x2={L} y2={H - B} />
      <For each={p.g.lines}>{l => <path class="line" d={path(l)} fill="none" style={style(l)} />}</For>
      <Show when={p.g.dots}><For each={p.g.lines[0]?.ys ?? []}>{(y, i) => <Show when={Number.isFinite(y)}><circle class="pt" cx={sx(xs()[i()])} cy={sy(U(p.g.y.q, y))} r="3" /></Show>}</For></Show>
      <text x={W - R} y={H - 6} text-anchor="end" class="lbl">{p.g.x.name}{Un(p.g.x.q) ? ` (${Un(p.g.x.q)})` : ""}</text>
      <text x={L} y={T - 3} class="lbl">{p.g.y.name}{Un(p.g.y.q) ? ` (${Un(p.g.y.q)})` : ""}</text>
      <Show when={at() !== null}>{_ => { const k = at()!; return <g class="hover"><line x1={sx(xs()[k])} x2={sx(xs()[k])} y1={T} y2={H - B} />
        <For each={p.g.lines}>{l => <Show when={Number.isFinite(l.ys[k])}><circle cx={sx(xs()[k])} cy={sy(U(p.g.y.q, l.ys[k]))} r="3.5" /></Show>}</For></g>; }}</Show>
    </svg>
    <p class="readout mono small">{at() === null ? "Point at the graph to read its values." : `${p.g.x.name} ${num(xs()[at()!], 5)}${Un(p.g.x.q) ? " " + Un(p.g.x.q) : ""} · ${p.g.lines.map(l => `${p.g.lines.length > 1 ? l.name + " " : ""}${Number.isFinite(l.ys[at()!]) ? num(U(p.g.y.q, l.ys[at()!]), 5) : "—"}`).join(" · ")}${Un(p.g.y.q) ? " " + Un(p.g.y.q) : ""}`}</p>
  </div>;
};
/** Copy as CSV and Send to Datum Plot, for the graphs of a dialog. */
const Tools = (p: { gs: () => Graph[] }) => <span class="gtools">
  <button class="btn sm" onClick={async () => { const t = p.gs().map(g => rowsOf(g).map(r => r.join(",")).join("\n")).join("\n\n"); try { await navigator.clipboard.writeText(t); toast("Copied the graph's values as CSV, in the units shown.", true); } catch { toast("Could not reach the clipboard."); } }}>Copy as CSV</button>
  <button class="btn sm" onClick={() => { const g = p.gs()[0]; if (!g) return; const si = (q: Q | "") => (q ? (({ len: "m", coord: "m", stress: "Pa", force: "N", temp: "K", flux: "W/m²", time: "s", ratio: "" } as Record<string, string>)[q] ?? "") : "");
    send("plot", `${model()?.name ?? "Model"}: ${g.title}`, { kind: "table", data: { columns: [{ name: g.x.name, unit: si(g.x.q) }, ...g.lines.map(l => ({ name: l.name, unit: si(g.y.q) }))], rows: g.x.v.map((x, i) => [x, ...g.lines.map(l => l.ys[i])]).filter(r => r.every(Number.isFinite)) } }); }}>Send to Datum Plot</button>
</span>;

// ---------- along a path ----------
/** Graph along a path of several points through a part or a solid (Results › Along a Line). */
export const lineDialog = () => openDialog(() => {
  const sr = solidRes(), pr = partRes(), vol = sr?.volume, fd = curField();
  if (!(vol || (pr && pr.kind))) return <Dialog title="Graph along a path" help="results"><p class="muted">Solve a part or a 3D solid first: the graph is drawn through its elements.</p></Dialog>;
  const three = !!vol, dims = three ? 3 : 2;
  const nodes: number[][] = three ? vol!.nodes : pr!.mesh.nodes;
  const lo = [0, 1, 2].map(k => Math.min(...nodes.map(p => p[k] ?? 0))), hi = [0, 1, 2].map(k => Math.max(...nodes.map(p => p[k] ?? 0)));
  const mid = [0, 1, 2].map(k => (lo[k] + hi[k]) / 2), long = [0, 1].concat(three ? [2] : []).reduce((b, k) => hi[k] - lo[k] > hi[b] - lo[b] ? k : b, 0);
  const a0 = [...mid], b0 = [...mid]; a0[long] = lo[long]; b0[long] = hi[long];
  const shown = (p: number[]) => (three ? toD(p as P3) : p.slice(0, 2)).map(x => +num(toU("coord", x), 6));
  const [pts, setPts] = createSignal<number[][]>([shown(a0), shown(b0)]);
  const vs = three ? vol!.v[Math.max(0, sr!.fields.findIndex(f => f.key === fd.key))] ?? [] : (pr!.fields.find(f => f.key === fd.key)?.v ?? []);
  const N = 160;
  const graph = (): Graph | null => {
    const P = pts().map(p => { const q = p.map(x => x / toU("coord", 1)); return three ? fromD(q as P3) : [q[0], q[1], 0]; });
    const seg = P.slice(1).map((b, i) => Math.hypot(b[0] - P[i][0], b[1] - P[i][1], b[2] - P[i][2])), total = seg.reduce((a, x) => a + x, 0);
    if (!(total > 0)) return null;
    const xs: number[] = [], ys: number[] = [];
    let s0 = 0;
    seg.forEach((len, i) => { const n = Math.max(2, Math.round(N * len / total)); for (let j = i ? 1 : 0; j <= n; j++) { const t = j / n, p = [0, 1, 2].map(k => P[i][k] + (P[i + 1][k] - P[i][k]) * t); const v = three ? sampleAt(vol!.nodes, vol!.tets, vs, p as P3) : sampleAt2(pr!.mesh.nodes, pr!.draw, vs, p); xs.push(s0 + len * t); ys.push(v ?? NaN); } s0 += len; });
    if (ys.filter(Number.isFinite).length < 2) return null;
    return { title: `${fd.name} along a path`, x: { name: "Distance along the path", q: "len", v: xs }, y: { name: fd.short, q: fd.q }, lines: [{ name: fd.short, ys }] };
  };
  const AX = ["X", "Y", "Z"].slice(0, dims);
  return <Dialog title={`${fd.name} along a path`} wide help="results" cancel="Close">
    <table class="kv pathpts"><tbody><For each={pts()}>{(p, i) => <tr><td>{i() === 0 ? "From" : i() === pts().length - 1 ? "To" : `Through ${i()}`}</td>
      <td><span class="xrow">{AX.map((_, k) => <input class="mono" style={{ width: "78px" }} type="number" value={p[k]} onChange={e => setPts(pts().map((q, j) => j === i() ? q.map((x, kk) => kk === k ? +e.currentTarget.value : x) : q))} />)}</span></td>
      <td class="muted">{AX.join(", ")} {unit("coord")}</td>
      <td><Show when={pts().length > 2}><button class="x" title="Take this point out" onClick={() => setPts(pts().filter((_, j) => j !== i()))}>×</button></Show></td></tr>}</For></tbody></table>
    <p><button class="btn sm" onClick={() => { const q = pts(); const a = q[q.length - 2], b = q[q.length - 1]; setPts([...q.slice(0, -1), a.map((x, k) => +num((x + b[k]) / 2, 6)), b]); }}>Add a Point</button> <span class="muted small">A new point goes halfway along the last stretch: type where it should be.</span></p>
    <Show when={graph()} fallback={<p class="muted">The path does not pass through the {three ? "solid" : "part"}: move its points.</p>}>{g => <><Chart g={g()} /><Tools gs={() => [g()]} /></>}</Show>
    <p class="muted small">{fd.name} at points along the path, read inside the element each lies in (straight between its corners); where the path is outside the {three ? "solid" : "part"} it is left out. Pick another result in Results to graph it.</p>
  </Dialog>;
});

// ---------- at a point, through the increments or the time history ----------
type Frames = { what: "load" | "time"; field: string; at: number[]; disp: number[][][]; v: number[][]; more?: { key: string; v: number[][] }[] };
/** A result at one point through every increment or time solved (Results › At a Point). */
export const pointDialog = () => openDialog(() => {
  const r = rawResults() as unknown as { kind: string; frames?: Frames; surface?: { nodes: P3[] }; mesh?: { nodes: number[][] } } | null, F = r?.frames;
  const pts: number[][] | undefined = r?.surface?.nodes ?? r?.mesh?.nodes;
  if (!F || F.at.length < 2 || !pts || F.disp[0]?.length !== pts.length) return <Dialog title="At a point" help="results"><p class="muted">Solve a part or a solid through increments (yielding, large movement) or in time first: a linear solve has only its one result.</p></Dialog>;
  const d = F.field ? fieldDef(F.field) : null, three = pts[0].length === 3;
  // Start where the shown value is largest at the end (or where it moves most).
  const last = F.at.length - 1, mag = (k: number, i: number) => Math.hypot(...F.disp[k][i]);
  let best = 0; pts.forEach((_, i) => { const a = d ? F.v[last][i] : mag(last, i), b = d ? F.v[last][best] : mag(last, best); if (Math.abs(a) > Math.abs(b)) best = i; });
  const shown = (p: number[]) => (three ? toD(p as P3) : p.slice(0, 2)).map(x => +num(toU("coord", x), 6));
  const [at, setAt] = createSignal(shown(pts[best]));
  const node = () => { const q = at().map(x => x / toU("coord", 1)), e = three ? fromD(q as P3) : [q[0], q[1]]; let k = 0, dk = Infinity; pts.forEach((p, i) => { const dd = p.reduce((s, c, j) => s + (c - e[j]) ** 2, 0); if (dd < dk) { dk = dd; k = i; } }); return k; };
  const x = { name: F.what === "time" ? "Time" : "Load factor", q: (F.what === "time" ? "time" : "") as Q | "", v: F.at };
  // 0.11.10: heat in time has no movement; heat and stress together keeps the temperature too.
  const heat = r!.kind === "heat" || r!.kind === "solidheat";
  const by = (key: string, w: number[][], k: number): Graph[] => { const q = fieldDef(key); return [{ title: `${q.name} at a point`, x, y: { name: q.short, q: q.q }, lines: [{ name: q.short, ys: F.at.map((_, j) => w[j][k]) }], dots: F.at.length <= 40 }]; };
  const gs = (): Graph[] => { const k = node(); return [
    ...(heat ? [] : [{ title: "Movement at a point", x, y: { name: "Movement", q: "len" as Q }, lines: [{ name: "|u|", ys: F.at.map((_, j) => mag(j, k)) }], dots: F.at.length <= 40 }]),
    ...(d ? by(F.field, F.v, k) : []),
    ...(F.more ?? []).flatMap(m => by(m.key, m.v, k)),
  ]; };
  const AX = ["X", "Y", "Z"].slice(0, three ? 3 : 2);
  return <Dialog title="At a point, through the solve" wide help="results" cancel="Close">
    <table class="kv"><tbody><tr><td>Near</td><td><span class="xrow">{AX.map((_, k) => <input class="mono" style={{ width: "78px" }} type="number" value={at()[k]} onChange={e => setAt(at().map((v, j) => j === k ? +e.currentTarget.value : v))} />)}</span></td><td class="muted">{AX.join(", ")} {unit("coord")}</td></tr>
      <tr><td>Node</td><td colspan="2" class="mono small">at ({shown(pts[node()]).join(", ")}) {unit("coord")}, the drawn point nearest</td></tr></tbody></table>
    <For each={gs()}>{g => <Chart g={g} h={220} />}</For><Tools gs={gs} />
    <p class="muted small">{F.at.length} {F.what === "time" ? "times" : "increments"} as the engine kept them{d ? `; ${d.name.toLowerCase()} is the result the solve kept for each` : ""}. It starts where {d ? "that result" : "the movement"} is largest at the end.</p>
  </Dialog>;
});

// ---------- natural frequencies ----------
export const freqDialog = () => openDialog(() => {
  const md = modes();
  if (!md || !md.modes.length) return <Dialog title="By mode" help="modes"><p class="muted">Find the natural frequencies or the buckling first.</p></Dialog>;
  const b = isBuckle(md), g: Graph = { title: b ? "Buckling load factors" : "Natural frequencies", x: { name: "Mode", q: "", v: md.modes.map((_, i) => i + 1) }, y: { name: b ? "Load factor λ" : "Frequency (Hz)", q: "" }, lines: [{ name: b ? "λ" : "f", ys: md.modes.map(m => ("lambda" in m ? m.lambda : m.f)) }], dots: true };
  return <Dialog title={g.title} wide help="modes" cancel="Close"><Chart g={g} /><Tools gs={() => [g]} /></Dialog>;
});

// ---------- explicit dynamics ----------
/** Explicit dynamics (0.9.0): the largest movement and the energies through time. */
export const timeDialog = () => openDialog(() => {
  const r = solidRes() as unknown as { history?: { t: number[]; umax: number[]; kinetic: number[]; strain: number[]; work: number[]; dt: number; dt_stable: number; steps: number; peak: number } } | null, h = r?.history;
  if (!h) return <Dialog title="In time" help="explicit"><p class="muted">Solve an explicit-dynamics step first (Solve › Analysis › Explicit dynamics (elastic)).</p></Dialog>;
  const k = h.t.length - 1, kept = (h.kinetic[k] + h.strain[k]) / Math.max(h.work[k] + h.kinetic[0], 1e-300), x = { name: "Time", q: "time" as Q, v: h.t };
  const gs: Graph[] = [
    { title: "Largest movement against time", x, y: { name: "Largest movement", q: "len" }, lines: [{ name: "Largest movement", ys: h.umax }] },
    { title: "Energies against time", x, y: { name: "Energy (J)", q: "" }, lines: [{ name: "Moving", ys: h.kinetic, style: "dash" }, { name: "Stored", ys: h.strain, style: "green" }, { name: "Together", ys: h.kinetic.map((v, i) => v + h.strain[i]), style: "ink" }, { name: "Work of the loads", ys: h.work }] },
  ];
  return <Dialog title="In time" wide help="explicit" cancel="Close">
    <p class="small">{h.steps.toLocaleString()} steps of {num(h.dt * 1e6, 3)} µs (the largest stable is {num(h.dt_stable * 1e6, 3)} µs). It moves most, {fmt("len", Math.max(...h.umax), 4)}, at {num(h.peak * 1e3, 4)} ms: the stresses shown are then.</p>
    <For each={gs}>{g => <Chart g={g} h={220} />}</For><Tools gs={() => gs} />
    <p class="muted small">Energies: moving (dashed), stored (green), the two together (dark) and the work of the loads (blue). With no damping, the energy moving and stored together stays what the loads put in (and the starting motion): {num(kept * 100, 4)} % of it at the end. A falling total means the time step is too large for the mesh; a growing one, an unstable contact or load.</p>
  </Dialog>;
});
