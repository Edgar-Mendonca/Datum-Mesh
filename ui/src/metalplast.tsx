// Materials › Yielding (0.11.7, loaded on demand): the metal plasticity models the engine has
// beyond the straight hardening line. Isotropic: the straight line (yield strength + hardening)
// or Johnson–Cook's flow stress (A + B εᵖⁿ)(1 + C ln ε̇*)(1 − T*ᵐ). Kinematic: none, linear
// (Prager), one nonlinear back stress (Armstrong–Frederick) or several summed (Chaboche). The
// values go to the engine in SI (`Material.metal`); the window shows them in the user's units and
// calculates nothing.
import { For, Show } from "solid-js";
import { Material, num } from "./api";
import { numIn } from "./panels";
import { F } from "./dialogs";
import { Help } from "./help";

export type JohnsonCook = { a: number; b: number; n: number; c: number; rate0: number; m: number; t_room: number; t_melt: number };
export type BackStress = { c: number; gamma: number };
export type Metal = { johnson_cook?: JohnsonCook; back?: BackStress[] };
type WithMetal = Material & { metal?: Metal };

type Kin = "none" | "prager" | "af" | "chaboche";
const kinOf = (b: BackStress[]): Kin => b.length === 0 ? "none" : b.length > 1 ? "chaboche" : b[0].gamma > 0 ? "af" : "prager";

/** A short word for the material list: what yields and how it hardens. */
export const metalWords = (m: Material) => {
  const me = (m as WithMetal).metal;
  const k = kinOf(me?.back ?? []);
  const parts = [me?.johnson_cook ? "Johnson–Cook" : "", k === "prager" ? "Prager" : k === "af" ? "Armstrong–Frederick" : k === "chaboche" ? "Chaboche" : ""].filter(Boolean);
  return parts.join(", ");
};

/** A plain number field (no unit). */
const Nf = (p: { l: string; v: number; set: (v: number) => void; k: string }) => (
  <><label>{p.l}</label><input class="mono" data-metal={p.k} value={num(p.v, 6).replace("−", "-")} onChange={numIn(v => p.set(v), () => num(p.v, 6).replace("−", "-"))} /></>
);

export const MetalYield = (p: { mm: Material; put: (x: Partial<Material>) => void }) => {
  const me = (): Metal => (p.mm as WithMetal).metal ?? {};
  const jc = () => me().johnson_cook;
  const back = () => me().back ?? [];
  const setMetal = (x: Metal, extra: Partial<Material> = {}) => {
    const next: Metal = { ...me(), ...x };
    if (!next.johnson_cook) delete next.johnson_cook;
    if (!next.back?.length) delete next.back;
    p.put({ ...extra, metal: next.johnson_cook || next.back ? next : undefined } as Partial<Material>);
  };
  const setJc = (x: Partial<JohnsonCook>) => { const j = { ...jc()!, ...x }; setMetal({ johnson_cook: j }, x.a !== undefined ? { fy: x.a } : {}); };
  const iso = (on: boolean) => {
    if (!on) return setMetal({ johnson_cook: undefined });
    const a = p.mm.fy > 0 ? p.mm.fy : 250e6;
    setMetal({ johnson_cook: { a, b: 0, n: 1, c: 0, rate0: 1, m: 1, t_room: 293.15, t_melt: 1773.15 } }, { fy: a });
  };
  const kin = (k: Kin) => {
    const b = back();
    const c0 = b[0]?.c || 10e9;
    setMetal({ back: k === "none" ? [] : k === "prager" ? [{ c: c0, gamma: 0 }] : k === "af" ? [{ c: c0, gamma: b[0]?.gamma || 50 }] : b.length > 1 ? b : [{ c: c0, gamma: b[0]?.gamma || 50 }, { c: c0 / 10, gamma: 0 }] });
  };
  const setBack = (i: number, x: Partial<BackStress>) => setMetal({ back: back().map((b, k) => (k === i ? { ...b, ...x } : b)) });
  return <>
    <label>Isotropic hardening<Help k="metals" /></label>
    <select data-metal="iso" value={jc() ? "jc" : "line"} onChange={e => iso(e.currentTarget.value === "jc")}>
      <option value="line">Straight line (above)</option>
      <option value="jc">Johnson–Cook</option>
    </select>
    <Show when={jc()}>{j => <>
      <F l="A (yield at no plastic strain)" q="stress" v={j().a} set={a => setJc({ a })} />
      <F l="B" q="stress" v={j().b} set={b => setJc({ b })} />
      <Nf k="jc-n" l="n" v={j().n} set={n => setJc({ n })} />
      <Nf k="jc-c" l="C (strain rate)" v={j().c} set={c => setJc({ c })} />
      <><label>Reference rate ε̇₀<span class="unit"> 1/s</span></label><input class="mono" data-metal="jc-rate0" value={num(j().rate0, 6)} onChange={numIn(rate0 => setJc({ rate0 }), () => num(j().rate0, 6))} /></>
      <Nf k="jc-m" l="m (temperature)" v={j().m} set={m => setJc({ m })} />
      <F l="Room temperature" q="temp" v={j().t_room} set={t_room => setJc({ t_room })} />
      <F l="Melting temperature" q="temp" v={j().t_melt} set={t_melt => setJc({ t_melt })} />
      <span /><p class="muted small" data-metal="jc-note">σy = (A + B εᵖⁿ)(1 + C ln ε̇*)(1 − T*ᵐ). A is also the yield strength (safety factor). In a step without time the rate factor is 1 (ε̇* = 1); crushing in time takes each point's plastic strain rate. The temperature term is at the room temperature (T* = 0): no temperature field is solved with the stresses yet. The hardening line above is not used.</p>
    </>}</Show>
    <label>Kinematic hardening</label>
    <select data-metal="kin" value={kinOf(back())} onChange={e => kin(e.currentTarget.value as Kin)}>
      <option value="none">None</option>
      <option value="prager">Linear (Prager)</option>
      <option value="af">Armstrong–Frederick</option>
      <option value="chaboche">Chaboche (2 or 3)</option>
    </select>
    <For each={back()}>{(b, i) => <>
      <F l={back().length > 1 ? `C${i() + 1}` : "C"} q="modulus" v={b.c} set={c => setBack(i(), { c })} />
      <Show when={kinOf(back()) !== "prager"}><Nf k={`gamma${i()}`} l={back().length > 1 ? `γ${i() + 1}` : "γ"} v={b.gamma} set={gamma => setBack(i(), { gamma })} /></Show>
    </>}</For>
    <Show when={kinOf(back()) === "chaboche"}>
      <span /><p class="ibtns"><button class="btn sm" data-metal="add-back" disabled={back().length >= 3} onClick={() => setMetal({ back: [...back(), { c: 1e9, gamma: 0 }] })}>Add a back stress</button><button class="btn sm" disabled={back().length <= 2} onClick={() => setMetal({ back: back().slice(0, -1) })}>Remove the last</button></p>
    </Show>
    <Show when={back().length}>
      <span /><p class="muted small" data-metal="kin-note">Armstrong–Frederick: one nonlinear back stress; Chaboche: several summed. Each back stress β grows by ⅔ C dεᵖ − γ β dεᵖ (γ = 0: linear) and saturates at C/γ; the yield surface moves with their sum (the Bauschinger effect). Up to three. Used by the nonlinear steps of parts and solids; crushing in time refuses back stresses.</p>
    </Show>
  </>;
};
