// Analysis steps (0.4.0): the dialog that lists them (Solve › Steps), and the load–deflection
// curve of a large-deflection solution (Results › Load–Deflection). The engine runs the steps and
// follows the path (crates/core/src/steps.rs, engine/path.rs, frames/corot.rs).
import { Step, StepKind, Which, DynInfo, num, parseNum } from "./api";
import { act, model, frameRes, spaceRes } from "./store";

export const KINDS: [StepKind, string][] = [["linear", "Linear (small deflections)"], ["newton", "Large deflection (P-delta)"], ["arc", "Large deflection, past limit loads"], ["spectrum", "Response spectrum (dynamics)"], ["history", "Time history (dynamics)"]];
export const isDyn = (k: StepKind) => k === "spectrum" || k === "history";
/** A table typed as lines of two numbers ("0.5, 2.5"), and back. */
export const toTable = (t: string): [number, number][] | null => { const rows = t.split(/\n+/).map(l => l.trim()).filter(Boolean).map(l => l.split(/[\s,;]+/).map(x => parseNum(x))); return rows.every(r => r.length === 2 && r[0] !== null && r[1] !== null) && rows.length ? rows.map(r => [r[0]!, r[1]!]) : null; };
export const fromTable = (t: [number, number][]) => t.map(p => `${num(p[0], 6)}, ${num(p[1], 6)}`).join("\n");
/** The dynamic results shown, if any. */
export const dynOf = (): DynInfo | undefined => frameRes()?.dynamic ?? spaceRes()?.dynamic;
export const key = (w: Which | null) => w ? `${w.on}:${w.id}` : "";
export const unkey = (k: string): Which | null => { const [on, id] = k.split(":"); return on === "case" || on === "combo" ? { on, id: +id } as Which : null; };

/** Does the model have large-deflection steps? */
export const isNonlinear = () => (model()?.steps ?? []).some(s => s.kind !== "linear");


/** A new step of a kind, with the usual settings. */
/** A crushing step in time for a 2D part (0.10.7): 0.02 s, a 0.2 µs step made stable by mass scaling. */
const crush2d = (a?: string) => ["axi", "strain"].includes(a ?? "");
export const stepOf = (kind: StepKind, analysis?: string): Step => kind === "explicit" && crush2d(analysis) ? { ...stepOf0(kind), duration: 0.02, dt: 2e-7, time: [] } : stepOf0(kind);
const stepOf0 = (kind: StepKind, ht = kind === "heattime" || kind === "coupled"): Step => ({ theta: 1, id: 0, name: "", kind, load: null, factor: 1, increments: 10, pieces: isDyn(kind) ? 4 : 10, monitor: null, along: [1, 0, 0], spectrum: [[0, 2.5], [0.5, 2.5], [4, 0.3125]], damping: 0.05, modes: 12, cqc: true, time: kind === "history" ? [[0, 0], [0.1, 1], [0.2, -1], [0.3, 0]] : kind === "explicit" ? [] : [[0, 1], [10, 1]], ground: kind === "history", dt: kind === "explicit" ? 0 : ht ? 5 : 0.005, duration: kind === "explicit" ? 0.001 : ht ? 600 : 2 });

/** The analyses each kind of model offers (the Analysis stage, 0.6.0): a step kind, its name, what it is for. */
/** How each kind of step is solved (0.10.17, the user): implicit (balance found at each step or
 *  increment; large steps), explicit (small time steps, for fast events), or modal (from the
 *  modes, for the response spectrum). */
export const METHOD: Record<string, "implicit" | "explicit" | "modal"> = { linear: "implicit", newton: "implicit", arc: "implicit", large: "implicit", largeplastic: "implicit", history: "implicit", spectrum: "modal", explicit: "explicit", heattime: "implicit", coupled: "implicit" };
export const METHOD_TIP: Record<string, string> = { implicit: "Implicit: the balance is found at each step or increment (Newton iterations); large steps", explicit: "Explicit: stepped in small time steps without iterations (central differences); for fast events", modal: "Modal: from the natural modes, their peak responses combined" };
/** 0.11.13: the electric steps, for 2D and 3D heat models, parts and meshed solids. */
export const ELEC: [StepKind, string, string][] = [["current", "Current flow", "Voltages and currents: current density, power, resistance between two voltages"], ["electrostatic", "Electrostatics", "Potential, field and charge between conductors: capacitance and energy"], ["joule", "Joule heating", "Current flow, then the temperatures from the heat it makes (and in a part, the thermal stress)"]];
export const analysesFor = (a: string): [StepKind, string, string][] => {
  const lin: [StepKind, string, string] = ["linear", "Static, linear", "Small movements, elastic materials: most design checks"];
  // 0.11.10: heat in time, and heat and stress together (elastic, sequential).
  const cp: [StepKind, string, string] = ["coupled", "Heat and stress together", "Temperatures in time from a starting one, and the thermal stress at each time (elastic)"];
  if (a === "heat" || a === "solidheat") return [["linear", "Steady", "The temperatures once they have settled"], ["heattime", "Heat in time", "Warming up or cooling down from a starting temperature, the heat stored by the mass"], ...ELEC];
  if (a === "frame") return [lin, ["newton", "Large deflection", "Second-order (P-delta) effects and large rotations, in increments"], ["arc", "Past limit loads", "Follows snap-through past the largest load, by arc length"], ["spectrum", "Earthquake (spectrum)", "Peak response to a design spectrum, modes combined by CQC"], ["history", "Time history", "Response to a record of ground shaking or a load in time"]];
  if (a === "space") return [lin, ["newton", "Large deflection", "Large rotations and second-order effects, in increments (P-delta with plates)"], ["arc", "Past limit loads", "Follows snap-through past the largest load, by arc length (no plates)"], ["spectrum", "Earthquake (spectrum)", "Peak response to a design spectrum, modes combined by CQC"], ["history", "Time history", "Response to a record of ground shaking or a load in time"]];
  if (a === "solid") return [lin, ["newton", "Elastic-plastic", "Yielding (von Mises) up to collapse, in increments"], ["largeplastic", "Crushing and collapse", "Yielding with large movements: a tube crushed, a part bent until it folds (meshed solids)"], ["large", "Large deformation", "Rubber, and parts that move or stretch far"], ["explicit", "Explicit dynamics (elastic)", "Fast events in time, linear and elastic: a sudden load, or a solid set moving; no yielding or contact (meshed solids)"], cp, ...ELEC];
  if (["strain", "axi"].includes(a)) return [lin, ["newton", "Elastic-plastic", "Yielding (von Mises) up to collapse, in increments"], ["large", "Large deformation", "Rubber and parts that stretch far, pressure turning with the surface, in increments (0.10.10)"], ["explicit", "Crushing in time", "An edge moved by a set amount: the part yields, folds and its folds press on each other, stepped in time (0.10.7)"], cp, ...ELEC];
  if (["stress", "strain", "axi"].includes(a)) return [lin, ["newton", "Elastic-plastic", "Yielding (von Mises) up to collapse, in increments"], cp, ...ELEC];
  return [];
};
/** The analysis the model is set to (the last step's kind; linear without steps). */
export const curAnalysis = (): StepKind => { const st = model()?.steps ?? []; return st.length ? st[st.length - 1].kind : "linear"; };
/** Set the analysis: one step of that kind (none for static, linear), keeping a step's load and factor. */
export const setAnalysis = (kind: StepKind) => {
  const m = model(); if (!m || curAnalysis() === kind && (m.steps ?? []).length <= 1) return;
  const st = m.steps ?? [], keep = st[st.length - 1];
  act({ Batch: [...(st.length ? [{ Delete: { ids: st.map(s => s.id) } }] : []), ...(kind === "linear" ? [] : [{ Add: { item: { Step: { ...stepOf(kind, m.analysis), load: keep?.load ?? null, factor: keep?.factor ?? 1 } } } }])] });
};

// The dialogs live in stepdialogs.tsx, loaded when first opened (0.9.0: the window's startup
// code stays within its budget).
export const dynDialog = () => { import("./stepdialogs").then(k => k.dynDialog()); };
export const stepsDialog = () => { import("./stepdialogs").then(k => k.stepsDialog()); };
export const partPathDialog = () => { import("./stepdialogs").then(k => k.partPathDialog()); };
export const pathDialog = () => { import("./stepdialogs").then(k => k.pathDialog()); };
