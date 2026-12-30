// The analysis-steps dialogs (split from steps.tsx in 0.9.0, loaded on demand).
import { For, Show, createSignal } from "solid-js";
import { Step, StepKind, Curve, num } from "./api";
import { openDialog, act, model, frameRes, spaceRes, results, stale } from "./store";
import { numIn } from "./panels";
import { Dialog } from "./ui";
import { Help } from "./help";
import { fmt, unit, toU, fromU } from "./units";
import { KINDS, isDyn, toTable, fromTable, key, unkey, stepOf, dynOf, METHOD, METHOD_TIP, ELEC } from "./steps";

/** Results › Dynamics: a spectrum's modes, or a time history's record of a node. */
export const dynDialog = () => openDialog(() => {
  const [comp, setComp] = createSignal<"ux" | "uy" | "uz">("ux");
  const d = () => dynOf();
  const nodeName = (id: number) => `Node ${(model()?.nodes.findIndex(n => n.id === id) ?? -1) + 1}`;
  const W = 560, H = 260, P = 48;
  const plot = () => {
    const x = d(); if (!x || x.kind !== "history") return null;
    const ys = x[comp()].map(v => toU("len", v)), ts = x.t;
    const [y0, y1] = [Math.min(0, ...ys), Math.max(0, ...ys)], t1 = Math.max(...ts, 1e-9);
    const sx = (t: number) => P + t / t1 * (W - 2 * P), sy = (v: number) => H - P - (v - y0) / ((y1 - y0) || 1) * (H - 2 * P);
    return { d: ys.map((y, i) => `${i ? "L" : "M"}${sx(ts[i]).toFixed(1)} ${sy(y).toFixed(1)}`).join(""), sx, sy, y0, y1, t1 };
  };
  const top = () => { const x = d(), m = model(); if (!x || !m) return []; return x.peak.map((p, i) => [i, p] as [number, number]).sort((a, b) => b[1] - a[1]).slice(0, 8).map(([i, p]) => [m.nodes[i]?.id ?? 0, p] as [number, number]); };
  return <Dialog title="Dynamics" wide help="dynamics">
    <Show when={d()} fallback={<p class="muted">No dynamic results: add a response spectrum or a time history step (Solve › Steps) and solve.</p>}>{x => <>
      <Show when={x().kind === "spectrum"}>
        <p class="small">{x().modes.length} modes, combined by <b>{x().combined}</b>. Together they move <b>{num(x().share * 100, 3)} %</b> of the mass along the shaking ({fmt("mass", x().total_mass)}); aim for 90 % or more.</p>
        <table class="tbl"><thead><tr><th>Mode</th><th class="r">Frequency (Hz)</th><th class="r">Period (s)</th><th class="r">Sa (m/s²)</th><th class="r">Participation Γ</th><th class="r">Effective mass ({unit("mass")})</th><th class="r">Share</th></tr></thead><tbody>
          <For each={x().modes}>{(r, i) => { const tiny = r.share < 1e-6; return <tr><td>{i() + 1}</td><td class="r">{num(r.f, 4)}</td><td class="r">{num(r.period, 4)}</td><td class="r">{num(r.sa, 4)}</td><td class="r">{tiny ? "0" : num(r.gamma, 4)}</td><td class="r">{tiny ? "0" : num(toU("mass", r.mass), 4)}</td><td class="r">{tiny ? "0" : num(r.share * 100, 3)} %</td></tr>; }}</For>
        </tbody></table>
      </Show>
      <Show when={x().kind === "history"}>
        <p class="small">{x().steps.toLocaleString()} steps (Newmark, average acceleration). Following {nodeName(x().node)}; the results shown on the model are at <b>t = {num(x().peak_t, 4)} s</b>, when it moves most.</p>
        <p class="ibtns"><For each={[["ux", "x"], ["uy", "y"], ...(model()?.analysis === "space" ? [["uz", "z"]] : [])] as [("ux" | "uy" | "uz"), string][]}>{([k, l]) => <button class="btn sm" classList={{ on: comp() === k }} onClick={() => setComp(k)}>Movement in {l}</button>}</For></p>
        <Show when={plot()}>{p => <svg class="curve" viewBox={`0 0 ${W} ${H}`} width={W} height={H} role="img" aria-label="Movement against time">
          <line class="ax" x1={P} y1={p().sy(0)} x2={W - P} y2={p().sy(0)} /><line class="ax" x1={P} y1={P} x2={P} y2={H - P} />
          <line class="ax" x1={p().sx(x().peak_t)} y1={P} x2={p().sx(x().peak_t)} y2={H - P} stroke-dasharray="3 3" />
          <path class="line" d={p().d} fill="none" />
          <text x={W - P} y={H - P + 28} text-anchor="end" class="lbl">Time (s)</text><text x={W - P} y={H - P + 14} text-anchor="end" class="lbl">{num(p().t1, 3)}</text>
          <text x={P - 6} y={P - 10} class="lbl">Movement ({unit("len")})</text>
          <text x={P - 6} y={p().sy(p().y1) + 4} text-anchor="end" class="lbl">{num(p().y1, 3)}</text>
          <Show when={p().y0 < 0}><text x={P - 6} y={p().sy(p().y0) + 4} text-anchor="end" class="lbl">{num(p().y0, 3)}</text></Show>
        </svg>}</Show>
        <h4>Largest movements over the whole history</h4>
        <table class="tbl"><thead><tr><th>Node</th><th class="r">Largest movement</th></tr></thead><tbody><For each={top()}>{([id, v]) => <tr><td>{nodeName(id)}</td><td class="r">{fmt("len", v)}</td></tr>}</For></tbody></table>
      </Show>
      <For each={x().notes}>{n => <p class="muted small">{n}</p>}</For>
    </>}</Show>
  </Dialog>;
});

/** Solve › Steps: the analysis steps, run in order. */
export const stepsDialog = () => openDialog(() => {
  const m = () => model()!;
  const sts = () => m().steps ?? [];
  const set = (s: Step, ch: Partial<Step>) => act({ Set: { item: { Step: { ...s, ...ch } } } });
  const add = (kind: StepKind) => act({ Add: { item: { Step: stepOf(kind, m().analysis) } } });
  const plane = () => m().analysis === "frame";
  /** Parts (0.5.0) and 3D solids (0.5.1): a nonlinear step is elastic-plastic; no arc length or dynamics yet. */
  const part = () => ["stress", "strain", "axi", "solid"].includes(m().analysis);
  const solid = () => m().analysis === "solid";
  const crushes = () => ["axi", "strain"].includes(m().analysis);
  /** 0.11.10: heat models (2D and 3D) step in time; parts and solids take heat and stress together. */
  const heat = () => ["heat", "solidheat"].includes(m().analysis);
  const timed = (k: StepKind) => k === "heattime" || k === "coupled";
  const kinds = (): [StepKind, string][] => heat() ? [["linear", "Steady (linear)"], ["heattime", "Heat in time"], ...ELEC as any] : part() ? [["linear", "Linear (elastic)"], ["newton", "Elastic-plastic (yielding, in increments)"], ...(crushes() ? [["large", "Large deformation (rubber, in increments)"] as [StepKind, string], ["explicit", "Crushing in time (folds, contact)"] as [StepKind, string]] : []), ...(solid() ? [["largeplastic", "Crushing and collapse (yielding with large movements)"] as [StepKind, string], ["large", "Large deformation (rubber, large movements)"] as [StepKind, string], ["explicit", "Explicit dynamics (elastic)"] as [StepKind, string]] : []), ["coupled", "Heat and stress together (in time, elastic)"], ...ELEC as any] : KINDS;
  return <Dialog title="Analysis steps" wide help="steps">
    <Show when={sts().length} fallback={<p class="muted small">No steps: the model is solved as one linear step, small deflections, for the load case or combination picked on the Loads tab. Add a large-deflection step to take second-order (P-delta) effects, large rotations and snap-through into account.</p>}>
      {/* 0.10.2 (the mock-ups): the step manager: the starting state, then each step in order with its status; every cell typed into in place. */}
      <table class="tbl cases steps smgr"><thead><tr><th class="r">#</th><th>Name</th><th>How</th><th>Load</th><th class="r">Factor</th><th class="r">Increments</th><th class="r">Pieces</th><th>Curve follows</th><th>Status</th><th /></tr></thead><tbody>
        <tr class="sinit"><td class="r">—</td><td>Initial</td><td colspan="6" class="muted">Supports{(m().contacts?.length ?? 0) ? " and contact" : ""}, as set on the model</td><td>Ready</td><td /></tr>
        <For each={sts()}>{(s, i) => <tr>
          <td class="r mono">{i() + 1}</td>
          <td><input value={s.name} onChange={e => e.currentTarget.value.trim() && set(s, { name: e.currentTarget.value.trim() })} /></td>
          <td><select value={s.kind} onChange={e => { const k = e.currentTarget.value as StepKind, d = stepOf(k, m().analysis); set(s, (k === "explicit") !== (s.kind === "explicit") || timed(k) !== timed(s.kind) ? { kind: k, duration: d.duration, dt: d.dt, time: d.time } : { kind: k }); }}><For each={(["implicit", "modal", "explicit"] as const).filter(g => kinds().some(([k]) => (METHOD[k] ?? "implicit") === g))}>{g => <optgroup label={g === "implicit" ? "Implicit" : g === "explicit" ? "Explicit" : "Modal"}><For each={kinds().filter(([k]) => (METHOD[k] ?? "implicit") === g)}>{([k, l]) => <option value={k} selected={s.kind === k} title={METHOD_TIP[g]}>{l}</option>}</For></optgroup>}</For></select></td>
          <td><select value={key(s.load)} onChange={e => set(s, { load: unkey(e.currentTarget.value) })}>
            <option value="" selected={!s.load}>As picked on the Loads tab</option>
            <For each={m().cases ?? []}>{c => <option value={key({ on: "case", id: c.id })} selected={key(s.load) === key({ on: "case", id: c.id })}>{c.name}</option>}</For>
            <For each={m().combos ?? []}>{c => <option value={key({ on: "combo", id: c.id })} selected={key(s.load) === key({ on: "combo", id: c.id })}>{c.name}</option>}</For>
          </select></td>
          <td class="r"><input class="mono fac" value={num(s.factor, 6)} onChange={numIn(v => set(s, { factor: v }), () => num(s.factor, 6))} /></td>
          <td class="r"><input class="mono fac" value={s.increments} onChange={numIn(v => set(s, { increments: Math.round(v) }), () => String(s.increments))} /></td>
          <td class="r"><input class="mono fac" value={s.pieces} title="Pieces each beam is cut into, so it can bend and turn along its length (the first step's count is used)" onChange={numIn(v => set(s, { pieces: Math.round(v) }), () => String(s.pieces))} /></td>
          <td><select value={s.monitor ?? ""} onChange={e => set(s, { monitor: e.currentTarget.value ? +e.currentTarget.value : null })}>
            <option value="" selected={s.monitor === null}>The node that moves most</option>
            <For each={m().nodes}>{(n, i) => <option value={n.id} selected={s.monitor === n.id}>Node {i() + 1}</option>}</For>
          </select></td>
          <td class="sstat">{results() && !stale() ? "Solved" : "Ready"}</td>
          <td><button class="x" title="Delete this step" onClick={() => act({ Delete: { ids: [s.id] } })}>×</button></td>
        </tr>}</For></tbody></table>
    </Show>
    {/* 0.10.3: solver settings of each large-deflection step (frames), typed by the user. */}
    <For each={sts().filter(s => !part() && (s.kind === "newton" || s.kind === "arc"))}>{s => {
      const S = { tol: 1e-8, max_iter: 30, max_increments: 400, min_step: 1e-4, grow: true };
      const cur = () => s.solver ?? S;
      const put = (ch: Partial<typeof S>) => set(s, { solver: { ...cur(), ...ch } });
      return <div class="dynset solverset" data-step={s.id}>
        <h4>{s.name}: solver settings <Show when={s.solver}><button class="lnk small" onClick={() => set(s, { solver: null })}>back to the usual ones</button></Show></h4>
        <div class="dyngrid">
          <label title="An increment has converged when the out-of-balance force is this share of the load">Tolerance<input class="mono fac" value={String(cur().tol)} onChange={numIn(v => v > 0 && v < 1 && put({ tol: v }), () => String(cur().tol))} /></label>
          <label title="If an increment has not converged after this many iterations, it is halved">Iterations per increment<input class="mono fac" value={cur().max_iter} onChange={numIn(v => v >= 1 && v <= 1000 && put({ max_iter: Math.round(v) }), () => String(cur().max_iter))} /></label>
          <label title="The smallest increment, as a share of the first, before the solve stops and says where">Smallest increment<input class="mono fac" value={String(cur().min_step)} onChange={numIn(v => v > 0 && v <= 1 && put({ min_step: v }), () => String(cur().min_step))} /><span class="unit">of the first</span></label>
          <Show when={s.kind === "arc"}><label title="Past limit loads: the most increments before giving up on reaching the full load">Most increments<input class="mono fac" value={cur().max_increments} onChange={numIn(v => v >= 1 && put({ max_increments: Math.round(v) }), () => String(cur().max_increments))} /></label></Show>
          <label class="chk"><input type="checkbox" checked={cur().grow} onChange={e => put({ grow: e.currentTarget.checked })} />Grow the increment again after an easy one</label>
        </div>
        <p class="muted small">{s.solver ? "Your own settings." : "The usual settings, which suit most frames."} Elastic-plastic and large-deformation steps of parts and solids keep their own for now.</p>
      </div>;
    }}</For>
    {/* 0.11.10: heat in time, and heat and stress together: the time, the rule, the start. */}
    <For each={sts().filter(s => timed(s.kind))}>{s => <div class="dynset" data-t="heattime">
      <h4>{s.name}: {s.kind === "coupled" ? "heat and stress together" : "heat in time"} <Help k={s.kind === "coupled" ? "coupled" : "heattime"} /></h4>
      <div class="dyngrid">
        <label>Length of time<input class="mono fac" value={num(s.duration, 6)} onChange={numIn(v => v > 0 && set(s, { duration: v }), () => num(s.duration, 6))} /><span class="unit">s</span></label>
        <label>Time step<input class="mono fac" value={num(s.dt, 6)} onChange={numIn(v => v > 0 && set(s, { dt: v }), () => num(s.dt, 6))} /><span class="unit">s</span></label>
        <label title="Each time step's end weighed by θ: backward Euler (θ = 1) never oscillates; Crank–Nicolson (θ = ½) is more accurate for a smooth change">Stepping<select onChange={e => set(s, { theta: +e.currentTarget.value })}><option value="1" selected={(s.theta ?? 1) === 1}>Backward Euler (θ = 1)</option><option value="0.5" selected={s.theta === 0.5}>Crank–Nicolson (θ = ½)</option></select></label>
        <label title="Every temperature at the start (empty: the stress-free temperature, Home › Model)">Starting temperature<input class="mono fac" value={s.start == null ? "" : num(toU("temp", s.start), 6)} onChange={e => { const t = e.currentTarget.value.trim(); if (!t) { set(s, { start: null }); return; } const v = +t; if (Number.isFinite(v)) set(s, { start: fromU("temp", v) }); else e.currentTarget.value = s.start == null ? "" : num(toU("temp", s.start), 6); }} /><span class="unit">{unit("temp")}</span></label>
        <label title="The times kept for the results, evenly through the length of time (the start too)">Times kept<input class="mono fac" value={s.increments} onChange={numIn(v => v >= 1 && v <= 59 && set(s, { increments: Math.round(v) }), () => String(s.increments))} /></label>
      </div>
      <label class="tbl2">Factor on the heat loads and fixed temperatures against time (s): one “time, factor” a line, straight between; empty: on at once and held. A fixed temperature at factor f is the starting one plus f of its change<textarea class="mono" rows={3} value={fromTable(s.time)} onChange={e => { const v = e.currentTarget.value.trim(); if (!v) { set(s, { time: [] }); return; } const t = toTable(v); if (t) set(s, { time: t }); else e.currentTarget.value = fromTable(s.time); }} /></label>
      <p class="muted small">{s.kind === "coupled" ? "The temperatures are stepped in time on the mesh, the heat stored by each material's density and specific heat; at each time kept the stress is solved with those temperatures (linear and elastic; the loads that are not heat are on, held, at every time). The movements do not change the heat. Results › Times goes to any time kept." : "The temperatures are stepped in time on the mesh, the heat stored by each material's density and specific heat (Home › Materials). Results › Times goes to any time kept; the flows shown are over the last time step, with the heat going into storage."}</p>
    </div>}</For>
    <For each={sts().filter(s => s.kind === "explicit")}>{s => <div class="dynset">
      <h4>{s.name}: explicit dynamics</h4>
      <div class="dyngrid">
        <label>Length<input class="mono fac" value={num(s.duration, 6)} onChange={numIn(v => v > 0 && set(s, { duration: v }), () => num(s.duration, 6))} /><span class="unit">s</span></label>
        <label>Time step<input class="mono fac" value={num(s.dt, 6)} title="0: the largest stable step, found from the mesh (a step larger than that is cut to it)" onChange={numIn(v => v >= 0 && set(s, { dt: v }), () => num(s.dt, 6))} /><span class="unit">s (0: the largest stable)</span></label>
      </div>
      <label class="tbl2">Factor on the step's load against time (s): one “time, factor” a line, straight between; empty: the load on at once and held<textarea class="mono" rows={4} value={fromTable(s.time)} onChange={e => { const v = e.currentTarget.value.trim(); if (!v) { set(s, { time: [] }); return; } const t = toTable(v); if (t) set(s, { time: t }); else e.currentTarget.value = fromTable(s.time); }} /></label>
      <p class="muted small">Stepped in time by central differences with lumped masses: no equations to solve each step, but the step must be shorter than the time a wave takes to cross the smallest element (a few microseconds in steel), so keep events short (milliseconds). Give solids a starting velocity with Supports & Loads › Velocity. The results shown are at the moment the solid moves most; Results › In Time graphs the movement and the energies.</p>
    </div>}</For>
    <For each={sts().filter(s => isDyn(s.kind))}>{s => <div class="dynset">
      <h4>{s.name}: {s.kind === "spectrum" ? "response spectrum" : "time history"}</h4>
      <div class="dyngrid">
        <label>Shaking along<select value={s.along.findIndex(v => v !== 0)} onChange={e => set(s, { along: [0, 1, 2].map(k => k === +e.currentTarget.value ? 1 : 0) as [number, number, number] })}><For each={[["0", "x"], ["1", "y"], ...(m().analysis === "space" ? [["2", "z"]] : [])]}>{([k, l]) => <option value={k} selected={String(s.along.findIndex(v => v !== 0)) === k}>{l}</option>}</For></select></label>
        <label>Damping<input class="mono fac" value={num(s.damping * 100, 4)} onChange={numIn(v => v >= 0 && v < 100 && set(s, { damping: v / 100 }), () => num(s.damping * 100, 4))} /><span class="unit">%</span></label>
        <Show when={s.kind === "spectrum"}>
          <label>Modes<input class="mono fac" value={s.modes} onChange={numIn(v => set(s, { modes: Math.round(v) }), () => String(s.modes))} /></label>
          <label>Combined by<select value={s.cqc ? "cqc" : "srss"} onChange={e => set(s, { cqc: e.currentTarget.value === "cqc" })}><option value="cqc" selected={s.cqc}>CQC</option><option value="srss" selected={!s.cqc}>SRSS</option></select></label>
        </Show>
        <Show when={s.kind === "history"}>
          <label class="chk"><input type="checkbox" checked={s.ground} onChange={e => set(s, { ground: e.currentTarget.checked })} />The ground shakes (the record is its acceleration)</label>
          <label>Time step<input class="mono fac" value={num(s.dt, 6)} onChange={numIn(v => v > 0 && set(s, { dt: v }), () => num(s.dt, 6))} /><span class="unit">s</span></label>
          <label>Length<input class="mono fac" value={num(s.duration, 6)} onChange={numIn(v => v > 0 && set(s, { duration: v }), () => num(s.duration, 6))} /><span class="unit">s</span></label>
        </Show>
      </div>
      <Show when={s.kind === "spectrum"} fallback={<label class="tbl2">{s.ground ? "Ground acceleration (m/s²) against time (s)" : "Factor on the step's load against time (s)"}: one “time, value” a line, straight between<textarea class="mono" rows={5} value={fromTable(s.time)} onChange={e => { const t = toTable(e.currentTarget.value); if (t) set(s, { time: t }); else e.currentTarget.value = fromTable(s.time); }} /></label>}>
        <label class="tbl2">Spectral acceleration (m/s²) against period (s): one “period, acceleration” a line, straight between, flat beyond the ends<textarea class="mono" rows={5} value={fromTable(s.spectrum)} onChange={e => { const t = toTable(e.currentTarget.value); if (t) set(s, { spectrum: t }); else e.currentTarget.value = fromTable(s.spectrum); }} /></label>
      </Show>
    </div>}</For>
    {/* 0.10.17 (the user): the kinds of step under how they are solved. */}
    <Show when={part()}><div class="stepadd"><b title={METHOD_TIP.implicit}>Implicit</b><p class="ibtns"><button class="btn sm" onClick={() => add("linear")}>Add a linear step</button> <button class="btn sm" onClick={() => add("newton")}>Add an elastic-plastic step</button> <Show when={solid()}><button class="btn sm" onClick={() => add("largeplastic")}>Add a crushing step</button> <button class="btn sm" onClick={() => add("large")}>Add a large-deformation step</button></Show></p>
      <Show when={solid() || crushes()}><b title={METHOD_TIP.explicit}>Explicit</b><p class="ibtns"><Show when={solid()}><button class="btn sm" onClick={() => add("explicit")}>Add an explicit-dynamics step</button></Show><Show when={crushes()}><button class="btn sm" title="Crush the part in time: an edge moved by a set amount, the part folding and its folds pressing on each other" onClick={() => add("explicit")}>Add a crushing step (in time)</button></Show></p></Show></div>
      <Show when={solid()}><p class="muted small">A large-deformation step follows the solid through large movements and strains: every material is a neo-Hookean solid with its own E and ν (rubber: a few MPa, ν 0.49 or so; steel stays elastic, however far it bends). The loads keep their size and direction as it moves. The shape is drawn true to size.</p></Show>
      <p class="muted small">An elastic-plastic step puts the load on in increments; where the von Mises stress reaches a material's yield strength it yields, hardening as its Hardening says (0 for perfectly plastic). If the part cannot carry the whole load it collapses, and the solve says at what share of it. Small strains.</p></Show>
    <Show when={heat()}><div class="stepadd"><b title={METHOD_TIP.implicit}>Implicit</b><p class="ibtns"><button class="btn sm" onClick={() => add("heattime")}>Add a heat-in-time step</button></p></div></Show>
    <Show when={part()}><p class="ibtns"><button class="btn sm" data-t="addcoupled" title="Temperatures in time and the thermal stress at each time kept (elastic)" onClick={() => add("coupled")}>Add a heat-and-stress step (in time)</button></p></Show>
    <Show when={!part() && !heat()}><div class="stepadd"><b title={METHOD_TIP.implicit}>Implicit</b><p class="ibtns"><button class="btn sm" onClick={() => add("linear")}>Add a linear step</button> <button class="btn sm" onClick={() => add("newton")}>Add a large-deflection step</button> <button class="btn sm" onClick={() => add("arc")}>Add a step past limit loads</button> <button class="btn sm" onClick={() => add("history")}>Add a time history</button></p>
      <b title={METHOD_TIP.modal}>Modal</b><p class="ibtns"><button class="btn sm" onClick={() => add("spectrum")}>Add a response spectrum</button></p></div></Show>
    <Show when={sts().some(s => isDyn(s.kind)) && sts().length > 1}><p class="warn small">A dynamic step stands on its own: make it the only step to solve it.</p></Show>
    <Show when={part() && sts().length > 1 && sts().some(s => s.kind !== "linear")}><p class="warn small" data-t="step-alone">A nonlinear step of a part or solid stands on its own: make it the only step to solve it (steps that follow one another are for frames for now).</p></Show>
    <Show when={m().analysis === "space" && sts().some(s => s.kind === "newton" || s.kind === "arc")}><p class="muted small">{(m().shapes ?? []).some(s => s.plate) ? "With plates, a large-deflection step in a 3D frame is second order (P-delta): the axial forces' geometric stiffness, found again until it settles. Arc length and large rotations are for 3D frames without plates." : "In a 3D frame a large-deflection step follows large rotations in space: every beam is cut into pieces that turn as rigid bodies and bend a little on their own (corotational). Twist, bending both ways and their coupling are all taken in."}</p></Show>
    <Show when={!plane() && !part() && m().analysis !== "space" && sts().some(s => s.kind === "newton" || s.kind === "arc")}><p class="warn small">Large-deflection steps are for frames; parts come later.</p></Show>
    <p class="muted small">Each large-deflection step starts where the one before ended and takes the loads to its own: its case or combination times its factor. <b>Large deflection</b> applies the load in increments, each corrected until the frame is in balance in its deflected shape (second-order and P-delta effects, large rotations). <b>Past limit loads</b> follows the path by arc length, so it goes on past the largest load a frame can carry (snap-through) and shows the load falling. Loads keep their directions as the frame deflects.</p>
  </Dialog>;
});

/** Results › Load–Deflection for a part (0.5.0): the load factor against the largest movement,
 * and the largest plastic strain. */
export const partPathDialog = () => openDialog(() => {
  const p = () => { const r = results(); return r?.kind === "plane" || r?.kind === "solid" ? r.path : undefined; };
  const W = 520, H = 280, P = 48;
  const plot = () => {
    const x = p(); if (!x) return null;
    // Faces moved by set amounts (0.7.4): the force they take against their movement.
    const xs = x.umax.map(v => toU("len", v)), ys = x.force?.length ? x.force.map(v => toU("force", v)) : x.load;
    const x1 = Math.max(...xs, 1e-12), y1 = Math.max(...ys, 1e-12);
    const sx = (v: number) => P + v / x1 * (W - 2 * P), sy = (v: number) => H - P - v / y1 * (H - 2 * P);
    return { d: xs.map((v, i) => `${i ? "L" : "M"}${sx(v).toFixed(1)} ${sy(ys[i]).toFixed(1)}`).join(""), sx, sy, x1, y1, xs, ys };
  };
  return <Dialog title="Load–deflection curve" wide help={(results() as any)?.path?.force?.length ? "crushing" : "plasticity"}>
    <Show when={p()} fallback={<p class="muted">No curve: add an elastic-plastic step (Solve › Steps) and solve.</p>}>{x => <>
      <Show when={x().force?.length} fallback={<p class="small">{x().load.length - 1} increments, {x().iterations} Newton iterations. {(results() as any)?.large ? "Large deformation (neo-Hookean)" : x().first_yield !== null ? <>It first yields at <b>{num(x().first_yield! * 100, 3)} %</b> of the load</> : "Nothing yields"}{x().reached ? "; it carries the whole load." : <>; it <b>collapses</b> at about {num(x().load[x().load.length - 1] * 100, 3)} % of it.</>}</p>}>{(() => {
        // Crushing (0.7.3): the force on the moved face, its peak and where it ends.
        const f = x().force!, i = f.reduce((b, v, k) => v > f[b] ? k : b, 0), last = f[f.length - 1];
        // Crushed in time (0.10.7): no Newton iterations; the first peak and the mean force after it.
        if (x().iterations === 0) {
          const u = x().umax, top = u[u.length - 1], first = f.findIndex((v, k) => k > 0 && u[k] < 0.05 * top && v >= Math.max(...f.filter((_, j) => u[j] < 0.05 * top)) - 1e-9);
          const after = f.filter((_, k) => u[k] > 0.1 * top), mean = after.reduce((a, b) => a + b, 0) / (after.length || 1);
          return <p class="small" data-crush>Crushed in time ({u.length - 1} points recorded). The first peak is <b>{num(toU("force", f[Math.max(first, 0)]), 4)} {unit("force")}</b>, the squash load of the wall; after it the force swings round a mean of <b>{num(toU("force", mean), 4)} {unit("force")}</b> as fold after fold forms over {num(toU("len", top), 3)} {unit("len")}.</p>;
        }
        return <p class="small">{x().load.length - 1} increments, {x().iterations} Newton iterations. Yielding with large movements: the force peaks at <b>{num(toU("force", f[i]), 4)} {unit("force")}</b> at {num(toU("len", x().umax[i]), 3)} {unit("len")}{last < 0.95 * f[i] ? <> and falls to {num(toU("force", last), 4)} {unit("force")} at {num(toU("len", x().umax[x().umax.length - 1]), 3)} {unit("len")}: it has <b>collapsed</b></> : ""}{x().reached ? "." : <>; the solve stopped at {num(x().load[x().load.length - 1] * 100, 3)} % of the movement.</>}</p>;
      })()}</Show>
      <Show when={plot()}>{q => <svg class="curve" viewBox={`0 0 ${W} ${H}`} width={W} height={H} role="img" aria-label="Load against the largest movement">
        <line class="ax" x1={P} y1={H - P} x2={W - P} y2={H - P} /><line class="ax" x1={P} y1={P} x2={P} y2={H - P} />
        <path class="line" d={q().d} fill="none" />
        <For each={q().xs}>{(v, i) => <circle class="pt" classList={{ unstable: x().peeq[i()] > 0 }} cx={q().sx(v)} cy={q().sy(q().ys[i()])} r="3"><title>{`${x().force?.length ? `${num(q().ys[i()], 4)} ${unit("force")}` : `Load × ${num(q().ys[i()], 4)}`}, ${num(v, 4)} ${unit("len")}, plastic strain ${num(x().peeq[i()], 3)}`}</title></circle>}</For>
        <text x={W - P} y={H - P + 28} text-anchor="end" class="lbl">{x().force?.length ? "Movement of the moved face" : "Largest movement"} ({unit("len")})</text><text x={W - P} y={H - P + 14} text-anchor="end" class="lbl">{num(q().x1, 3)}</text>
        <text x={P - 6} y={P - 10} class="lbl">{x().force?.length ? `Force it takes (${unit("force")})` : "Load factor"}</text><text x={P - 6} y={q().sy(q().y1) + 4} text-anchor="end" class="lbl">{num(q().y1, 3)}</text>
      </svg>}</Show>
      <Show when={x().force?.length && x().iterations === 0}><p class="muted small">Each rise is a new fold starting: the wall bends out (or in) and the force falls as the fold grows, then rises again as the fold closes onto the last one and the next begins. Hollow points: the part has yielded somewhere.</p></Show>
      <Show when={x().force?.length && x().iterations > 0}><p class="muted small">The peak is the collapse load: before it the part yields and stiffens less and less; after it, it folds and carries less while the platen keeps moving. Hollow points: the part has yielded somewhere.</p></Show>
      <Show when={!x().force?.length && (results() as any)?.large} fallback={!x().force?.length && <p class="muted small">Hollow points: the part has yielded somewhere. As it yields it softens, and the curve bends over; at collapse it would run flat.</p>}><p class="muted small">A stiffening curve (bending up) is the solid carrying load by stretching, as rubber and slender parts do once they move far; a softening one (bending over) is heading for buckling or snap-through.</p></Show>
    </>}</Show>
  </Dialog>;
});

/** Results › Load–Deflection: the curve of the node a step follows. */
export const pathDialog = () => openDialog(() => {
  const [comp, setComp] = createSignal<"uy" | "ux" | "uz" | "rz">("uy");
  const c = (): Curve | undefined => frameRes()?.path ?? spaceRes()?.path;
  const sp = () => !!spaceRes()?.path;
  const nodeName = (id: number) => `Node ${(model()?.nodes.findIndex(n => n.id === id) ?? -1) + 1}`;
  const W = 520, H = 300, P = 44;
  const plot = () => {
    const cv = c(); if (!cv) return null;
    const q = comp() === "rz" ? "rad" : "len";
    const xs = (cv[comp()] ?? []).map(v => toU(q, v)), ys = cv.load;
    const [x0, x1] = [Math.min(0, ...xs), Math.max(0, ...xs)], [y0, y1] = [Math.min(0, ...ys), Math.max(0, ...ys)];
    const sx = (v: number) => P + (v - x0) / ((x1 - x0) || 1) * (W - 2 * P), sy = (v: number) => H - P - (v - y0) / ((y1 - y0) || 1) * (H - 2 * P);
    const d = xs.map((x, i) => `${i ? "L" : "M"}${sx(x).toFixed(1)} ${sy(ys[i]).toFixed(1)}`).join("");
    return { d, sx, sy, xs, ys, x0, x1, y0, y1, q };
  };
  return <Dialog title="Load–deflection curve" wide help="steps">
    <Show when={c()} fallback={<p class="muted">No curve: add a large-deflection step (Solve › Steps) and solve.</p>}>{cv => <>
      <p class="small">Following {nodeName(cv().node)}: {cv().load.length - 1} increments, {cv().iterations} iterations. The first limit (largest load before it falls): <b>{num(cv().peak, 5)}</b> times the load{(model()?.steps?.length ?? 0) > 1 ? `, in step ${cv().peak_step}` : ""}.</p>
      <p class="ibtns"><For each={(sp() ? [["uy", "Movement in y"], ["ux", "Movement in x"], ["uz", "Movement in z"], ["rz", "Turn"]] : [["uy", "Movement in y"], ["ux", "Movement in x"], ["rz", "Rotation"]]) as ["uy" | "ux" | "uz" | "rz", string][]}>{([k, l]) => <button class="btn sm" classList={{ on: comp() === k }} onClick={() => setComp(k)}>{l}</button>}</For></p>
      <Show when={plot()}>{p => <svg class="curve" viewBox={`0 0 ${W} ${H}`} width={W} height={H} role="img" aria-label="Load against movement">
        <line class="ax" x1={P} y1={p().sy(0)} x2={W - P} y2={p().sy(0)} /><line class="ax" x1={p().sx(0)} y1={P} x2={p().sx(0)} y2={H - P} />
        <path class="line" d={p().d} fill="none" />
        <For each={p().xs}>{(x, i) => <circle class="pt" classList={{ unstable: !cv().stable[i()] }} cx={p().sx(x)} cy={p().sy(p().ys[i()])} r="3"><title>{`Load × ${num(p().ys[i()], 5)}, ${num(x, 4)} ${unit(p().q as any)}`}</title></circle>}</For>
        <text x={W - P} y={H - P + 28} text-anchor="end" class="lbl">{comp() === "rz" ? (sp() ? "Turn (angle of the rotation)" : "Rotation") : `Movement in ${comp().slice(1)}`} ({unit(p().q as any)})</text>
        <text x={P - 6} y={P - 10} class="lbl">Load factor</text>
        <text x={P - 6} y={p().sy(p().y1) + 4} text-anchor="end" class="lbl">{num(p().y1, 3)}</text>
        <Show when={p().y0 < 0}><text x={P - 6} y={p().sy(p().y0) + 4} text-anchor="end" class="lbl">{num(p().y0, 3)}</text></Show>
        <text x={p().sx(p().x1)} y={H - P + 18} text-anchor="end" class="lbl">{num(p().x1, 3)}</text>
        <Show when={p().x0 < 0}><text x={p().sx(p().x0)} y={H - P + 18} class="lbl">{num(p().x0, 3)}</text></Show>
      </svg>}</Show>
      <p class="muted small">Hollow points are where the frame is not stable (its stiffness is not positive): past a limit load, on the way down. The load factor is how many times the step's case or combination is on the frame. Last point: {fmt("len", Math.hypot(cv().ux[cv().ux.length - 1], cv().uy[cv().uy.length - 1], cv().uz?.[cv().uz!.length - 1] ?? 0))} from where the node started.</p>
    </>}</Show>
  </Dialog>;
});
