// Proof on every result (0.11.9), loaded when a result has its card: the legend's line, the card
// on the results page and the Refine to a Target Error menu. The engine computes every number
// (crates/core/src/solids/accuracy.rs: Zienkiewicz–Zhu patch recovery); this shows them and stores
// the setting.
import { For, Show } from "solid-js";
import { Accuracy, num } from "./api";
import { model, setShow, show, setView, openMenu } from "./store";
import { C } from "./cmds";
import { fmt } from "./units";
import { toD } from "./axes";
import { Help } from "./help";
import { Icon } from "./ui";

const V = { good: "good", acceptable: "acceptable", refine: "refine the mesh", unloaded: "" };
const pct = (a: Accuracy) => `${num(a.eta * 100, 2)} %`;
const showErr = () => setShow({ ...show(), field: "err", elem: true });

/** Under the balance in the legend: the estimated error and its verdict. */
export const AccLine = (p: { a: Accuracy }) => <div class="eqline accline" classList={{ bad: p.a.verdict === "refine" }} title={p.a.words}><Icon n={p.a.verdict === "refine" ? "info" : "check"} />
  <span>{p.a.verdict === "unloaded" ? "Nothing stressed: no error to estimate" : `Estimated error ${pct(p.a)}: ${V[p.a.verdict]}${p.a.passes?.length ? `, ${p.a.passes.length} passes` : ""}`}</span>
  <button class="lnk" onClick={showErr} title="Colour each element by its estimated error">Show</button><button class="lnk" onClick={() => setView("results")}>Details</button></div>;

/** The card on the results page: verdict, η, where the error is largest, the balance, the passes. */
export const AccuracyCard = (p: { a: Accuracy; solid?: boolean }) => {
  const a = () => p.a, at = () => (p.solid ? toD(a().at) : a().at.slice(0, 2)).map(c => fmt("coord", c)).join(", ");
  return <div class="acccard">
    <h2>How far to trust this result <Help k="accuracy" /></h2>
    <Show when={a().verdict !== "unloaded"} fallback={<p class="muted">Nothing is stressed: no error to estimate.</p>}>
      <p classList={{ okline: a().verdict !== "refine", badline: a().verdict === "refine" }}><Icon n={a().verdict === "refine" ? "info" : "check"} /> Estimated error η <b>{pct(a())}</b> (energy norm): {a().verdict === "good" ? "good, 5 % or less" : a().verdict === "acceptable" ? "acceptable, 5 to 10 %" : "over 10 %: refine where it is largest"}.</p>
      <table class="tbl"><tbody>
        <tr><td>Largest near</td><td class="r">{at()}</td></tr>
        <tr><td>Share in a tenth of the elements</td><td class="r">{num(a().share * 100, 3)} %</td></tr>
        <tr><td>Equilibrium</td><td class="r">{a().balanced ? "the reactions balance the loads" : `off by ${num(a().imbalance * 100, 2)} %`}</td></tr>
      </tbody></table>
      <p class="small"><button class="btn sm" onClick={() => { showErr(); setView("model"); }}>Show the error on the part</button> <Show when={!p.solid}><button class="btn sm" onClick={e => { const r = e.currentTarget.getBoundingClientRect(); refineMenu({ x: r.left, y: r.bottom + 2 }); }}>Refine to a Target Error</button></Show></p>
    </Show>
    <Show when={a().passes?.length}>
      <p classList={{ okline: !!a().reached, badline: !a().reached }}><Icon n={a().reached ? "check" : "info"} /> Refinement to {num((a().target ?? 0) * 100, 3)} %: {a().reached ? "reached" : "not reached"}.</p>
      <table class="tbl"><thead><tr><th>Pass</th><th class="r">Elements</th><th class="r">Error</th></tr></thead><tbody>
        <For each={a().passes}>{(x, i) => <tr><td>{i() + 1}</td><td class="r">{x.elements.toLocaleString()}</td><td class="r">{num(x.eta * 100, 3)} %</td></tr>}</For></tbody></table>
    </Show>
    <p class="muted small">{a().note ? a().note + " " : ""}{a().method}; stresses recovered within each material.</p>
  </div>;
};

/** Mesh › Refine to a Target Error (2D parts): the target and the most solves, kept in the model. */
export const refineMenu = (at: MouseEvent | { x: number; y: number }) => {
  const a = model()?.mesh.adapt, set = (target: number, passes: number) => C.meshSettings({ adapt: { target, passes } });
  openMenu(at, [{ label: "Off: mesh once", on: !a, run: () => C.meshSettings({ adapt: null }) }, "-",
    ...[0.1, 0.05, 0.02, 0.01].map(t => ({ label: `Target ${t * 100} %`, on: a?.target === t, run: () => set(t, a?.passes ?? 5) })), "-",
    ...[3, 5, 8].map(n => ({ label: `At most ${n} solves`, on: a?.passes === n, run: () => set(a?.target ?? 0.05, n) }))]);
};
