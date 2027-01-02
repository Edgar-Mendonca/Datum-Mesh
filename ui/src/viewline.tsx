// The line above the view (0.11.15, the user): where you are on the left (the model, then what is
// picked or shown), the next step on the right with one button; after a solve, the balance and the
// safety factor of the result on screen; while sketching, the dimensions and the freedom left.
// It replaces the hint cards that popped up over the model. Also the legend's header (the result,
// its unit, the step and case) and the card a max or min marker opens. Only figures the engine and
// the sketcher report are shown: nothing here calculates.
import { JSX, Show } from "solid-js";
import { num, isFrame, isSolidA } from "./api";
import { model, results, stale, sel, solidRes, partRes, solvedFor, legendMoment, markPick, setMarkPick, view, marksOn, showMarks } from "./store";
import { flowSteps, goStep, itemName, tabStep, STEP_NAME } from "./panels";
import { selFeature } from "./history";
import { cad, activeSketch, openOutline, newSketch, setPlanePick, finishSketch } from "./cad";
import { curField, flowWord } from "./parts";
import { PlaneBar, placingNow } from "./space3";
import { plane, solid } from "./plane3";
import { C } from "./cmds";
import { fmt } from "./units";

/** The step and case a result is for: "Static, linear · all loads together". */
export const stepCase = () => {
  const m = model(), st = m?.steps ?? [], heat = m?.analysis === "heat" || m?.analysis === "solidheat";
  const s = st[st.length - 1];
  const step = !s ? (heat ? "Steady heat conduction" : isFrame(m?.analysis) ? "Static, linear" : "Static, linear") : s.kind === "linear" ? (s.name && !/^step/i.test(s.name) ? s.name : "Static, linear") : s.name || STEP_NAME[s.kind] || s.kind;
  return heat && !solvedFor() ? step : `${step} · ${solvedFor() || "all loads together"}`;
};

/** The legend's header (0.11.15): the result and its unit, then the step and case; a line for the
 *  animation's moment when the animation panel sets one (`legendMoment` in store.ts). */
export const LegendHead = (p: { name: string; unit?: string }) => <div class="lhead">
  <b>{p.name}{p.unit ? ` · ${p.unit}` : ""}</b><span class="lcase">{stepCase()}</span>
  <Show when={legendMoment()}>{t => <span class="lmoment">{t()}</span>}</Show>
</div>;

/** The card a max or min marker opens: its node (or element), where it is, its value. */
export const MarkCard = () => <Show when={markPick()}>{k => <div class="markcard" style={{ left: `${k().x + 14}px`, top: `${k().y + 10}px` }} onPointerDown={e => e.stopPropagation()} onPointerUp={e => e.stopPropagation()}>
  <header><b>{k().k === "max" ? "Largest" : "Smallest"} {fmt(k().q as never, k().v, 4)}</b><button class="x" title="Close" onClick={() => setMarkPick(null)}>×</button></header>
  <span>{k().what}</span><span class="mono">{k().at}</span></div>}</Show>;

/** The smallest safety factor the engine reports on the result (as the tree's Checks show it). */
const safety = () => { const f = ((solidRes()?.fields ?? partRes()?.fields ?? []) as { key: string; v: number[] }[]).find(x => x.key === "sf"); const pos = f?.v.filter(v => v > 0) ?? []; return pos.length ? Math.min(...pos) : null; };

type Next = { text: string; title?: string; btn: string; run: () => void };
/** The next thing to do, from the steps' own state (the same as the rail and the tree). */
const next = (): Next | null => {
  const m = model(); if (!m) return null;
  const fs = flowSteps(), frame = isFrame(m.analysis), empty = !fs[0]?.done;
  if (empty) {
    // The hint cards' words (0.10.11), now one line with its button; the rest is in the tooltip.
    if (m.analysis === "space") return { text: "Next: sketch the frame on a plane at the origin", title: "New Sketch, then click one of the three planes at the origin: the view turns to it. Draw the frame with lines (and arcs), sized with dimensions as for a part; Finish Sketch makes them beams (or truss bars), joined where they meet. Or draw members one by one with Beam and Truss Bar.", btn: "New Sketch", run: () => setPlanePick(true) };
    if (isSolidA(m.analysis)) return { text: "Next: click a plane at the origin and choose New Sketch", title: "Click one of the three planes at the origin and choose New Sketch: the view turns to face it. Draw a closed shape (shapes inside it become holes), then Finish Sketch and extrude it.", btn: "New Sketch", run: () => setPlanePick(true) };
    if (frame) return { text: "Next: sketch the members", title: "Sketch Members (Geometry) draws the frame with the sketcher, with dimensions and constraints; Beam and Truss draw members one by one. Supports and loads are on the Loads tab.", btn: "Sketch Members", run: () => { newSketch("XY"); } };
    return { text: "Next: sketch the part's outline", title: "Sketch the Outline (Geometry) draws the part with the sketcher: sizes typed as you draw, dimensions and constraints; circles and outlines inside become holes. Supports and loads go on its edges.", btn: "Sketch the Outline", run: () => { openOutline(); } };
  }
  // Materials, then supports and loads; the mesh is made when you solve, so it never holds you up.
  for (const i of [1, 2]) { const f = fs[i]; if (f && !f.done && !f.skip) return { text: `Next: ${(f.why ?? f.t).replace(/^./, c => c.toLowerCase())}`, btn: `${f.short} →`, run: () => goStep(i) }; }
  return { text: results() && stale() ? "The model changed since it was solved" : "Next: Solve (F5)", btn: results() && stale() ? "Solve again" : "Solve", run: () => C.solve() };
};

/** After a solve: the balance and the safety factor, as the engine reported them. */
const Checks = () => {
  const r = () => results() as { kind: string; imbalance: number; unchecked?: string; dynamic?: { kind: string } } | null;
  const heat = () => r()?.kind === "heat" || r()?.kind === "solidheat";
  const imb = () => r()?.imbalance ?? 0;
  const bal = () => r()!.unchecked ? "Balance not checked" : r()!.dynamic?.kind === "spectrum" ? "Peak values of the modes: no balance to check" : `${heat() ? flowWord(r()) + " balance" : imb() > 1e-6 ? "Out of balance" : "Balanced"} · ${imb() < 5e-4 ? "0.0 %" : `${num(imb() * 100, 2)} %`}`;
  return <span class="vlchecks" classList={{ bad: imb() > 1e-6 }} title="The reactions against the loads (heat in against heat out), and the smallest safety factor against yield, as the engine reported them: see Tables and equilibrium">
    {bal()}<Show when={safety() !== null}>{` · safety factor ${num(safety()!, 3)}`}</Show></span>;
};

/** While a sketch is open: its dimensions and the freedom left, as the sketcher reports them. */
const SketchState = () => {
  const sk = () => activeSketch()!;
  const dims = () => sk().marks.filter(k => k.value !== null).length;
  const over = () => (sk().conflicts ?? []).length;
  const dof = () => sk().dof ?? 0;
  return <><span class="vlsketch" classList={{ bad: over() > 0, ok: !over() && dof() === 0 && sk().curves.length > 0 }}>
    {`${dims()} ${dims() === 1 ? "dimension" : "dimensions"} · `}{over() ? `over-defined: ${over()} ${over() === 1 ? "constraint" : "constraints"} cannot be met` : dof() === 0 && sk().curves.length ? "fully defined" : `${dof()} ${dof() === 1 ? "degree" : "degrees"} of freedom left`}</span>
    <button class="vlbtn" onClick={() => finishSketch()}>Finish Sketch</button></>;
};

/** What is picked (or the result shown), after the model's name. */
const here = (): string | null => {
  const m = model(); if (!m) return null;
  const sk = activeSketch(); if (sk) return sk.name;
  if (sel().length === 1) { const n = itemName(m, sel()[0]); if (n) return n; }
  if (sel().length > 1) return `${sel().length} selected`;
  const f = cad()?.features.find(x => x.id === selFeature()); if (f) return f.name;
  if (tabStep() === 5 && results() && (solidRes() || partRes())) return curField().name;
  return null;
};

/** The line above the view. */
export const ViewLine = () => {
  const placing = () => solid() && placingNow();
  const right = (): JSX.Element => {
    if (activeSketch()) return <SketchState />;
    if (results() && !stale() && view() !== "mesh") return <Checks />;
    const n = next(); if (!n) return null;
    return <><span class="vlnext" title={n.title}>{n.text}</span><button class="vlbtn" title={n.title} onClick={n.run}>{n.btn}</button></>;
  };
  return <Show when={model()}>{m => <div class="planebar viewline">
    <span class="vlwhere"><b>{m().name}</b><Show when={here()}>{h => <><i class="vlsep">›</i><span class="vlhere">{h()}</span></>}</Show></span>
    <Show when={!activeSketch()}><PlaneBar /></Show>
    <span class="grow" />
    <Show when={!placing() && !(solid() && plane() !== "3d")}>{right()}</Show>
  </div>}</Show>;
};

/** The view toolbar's own icons for the mouse modes (drawn here, in the line style of the others). */
const MODE_ICON: Record<string, string> = {
  rotate: "M19 12a7 7 0 1 1-2.1-5M19 4v4h-4",
  pan: "M12 3v18M3 12h18M12 3l-3 3M12 3l3 3M12 21l-3-3M12 21l3-3M3 12l3-3M3 12l3 3M21 12l-3-3M21 12l-3 3",
  zoom: "M10 4a6 6 0 1 1 0 12a6 6 0 1 1 0-12M14.5 14.5L20 20",
};
export const ModeIcon = (p: { n: "rotate" | "pan" | "zoom" }) => <svg viewBox="0 0 24 24"><path d={MODE_ICON[p.n]} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" /></svg>;

/** In the legend: the square max and min markers on or off (also View, where the ribbon offers it). */
export const MarksToggle = () => <label class="chk lmarks" title="Square markers at the largest and smallest values, with the values; click one for its node and where it is"><input type="checkbox" checked={marksOn()} onChange={e => showMarks(e.currentTarget.checked)} />Max and min markers</label>;
