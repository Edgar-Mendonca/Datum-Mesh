// Materials › Elastic (0.11.7, loaded on demand): the material's elastic model. Isotropic (E, ν),
// orthotropic (nine constants on the model's axes: 1 = x, 2 = y, 3 = z), or a rubber model for
// large-deformation steps: neo-Hookean, Mooney–Rivlin, Yeoh or Ogden, with Poisson's ratio for its
// bulk modulus. The engine checks the constants (a positive strain energy for every strain) and
// keeps a rubber material's E at 2μ0(1 + ν), the stiffness it has at rest, for linear steps.
import { For, Show } from "solid-js";
import { Elastic, Material, num } from "./api";
import { numIn } from "./panels";
import { F } from "./dialogs";
import { toU, unit } from "./units";

type Kind = "isotropic" | Elastic["model"];
const KINDS: [Kind, string][] = [
  ["isotropic", "Isotropic"], ["orthotropic", "Orthotropic"], ["neo-hookean", "Neo-Hookean (rubber)"],
  ["mooney-rivlin", "Mooney–Rivlin (rubber)"], ["yeoh", "Yeoh (rubber)"], ["ogden", "Ogden (rubber)"],
];

/** Starting constants when the model is changed: what the isotropic E and ν give (the engine checks
 *  and keeps them; any can be typed over). */
const start = (k: Kind, m: Material): Elastic | null => {
  const g = m.e / (2 * (1 + m.nu)), c = g / 2;
  switch (k) {
    case "isotropic": return null;
    case "orthotropic": return { model: "orthotropic", e1: m.e, e2: m.e, e3: m.e, nu12: m.nu, nu13: m.nu, nu23: m.nu, g12: g, g13: g, g23: g };
    case "neo-hookean": return { model: "neo-hookean", c10: c };
    case "mooney-rivlin": return { model: "mooney-rivlin", c10: c, c01: 0 };
    case "yeoh": return { model: "yeoh", c10: c, c20: 0, c30: 0 };
    case "ogden": return { model: "ogden", mu: [g], alpha: [2] };
  }
};

/** A plain number (a ratio or an exponent) in the form. */
const R = (p: { l: string; v: number; set: (v: number) => void; k?: string }) => (
  <><label>{p.l}</label><input class="mono" data-el={p.k} value={num(p.v, 6).replace("−", "-")} onChange={numIn(p.set, () => num(p.v, 6).replace("−", "-"))} /></>
);

export const ElasticTab = (p: { m: Material; put: (x: Partial<Material>) => void }) => {
  const x = () => p.m.elastic ?? null;
  const kind = (): Kind => x()?.model ?? "isotropic";
  // Isotropic sends no model (the key is left out of the file).
  const set = (e: Elastic | null) => p.put({ elastic: e ?? undefined });
  const upd = (patch: Record<string, number | number[]>) => { const e = x(); if (e) set({ ...e, ...patch } as Elastic); };
  const rubber = () => !["isotropic", "orthotropic"].includes(kind());
  return <>
    <label>Model</label>
    <select data-elastic-model value={kind()} onChange={e => set(start(e.currentTarget.value as Kind, p.m))}>
      <For each={KINDS}>{([k, l]) => <option value={k}>{l}</option>}</For>
    </select>
    <Show when={kind() === "isotropic"}>
      <F l="Young's modulus E" q="modulus" v={p.m.e} set={e => p.put({ e })} />
      <R l="Poisson's ratio ν" v={p.m.nu} set={nu => p.put({ nu })} />
    </Show>
    <Show when={x()?.model === "orthotropic" ? (x() as Extract<Elastic, { model: "orthotropic" }>) : null}>{o => <>
      <span /><p class="muted small">Material axes 1, 2, 3 are the model's x, y, z (in a 2D part, 3 is across the plane, or round the hoop when turned). ν12 is the contraction along 2 under a pull along 1. Linear static and natural-frequency solves of solids and parts; other steps refuse it.</p>
      <F l="E1" q="modulus" v={o().e1} set={v => upd({ e1: v })} />
      <F l="E2" q="modulus" v={o().e2} set={v => upd({ e2: v })} />
      <F l="E3" q="modulus" v={o().e3} set={v => upd({ e3: v })} />
      <R l="ν12" k="nu12" v={o().nu12} set={v => upd({ nu12: v })} />
      <R l="ν13" k="nu13" v={o().nu13} set={v => upd({ nu13: v })} />
      <R l="ν23" k="nu23" v={o().nu23} set={v => upd({ nu23: v })} />
      <F l="G12" q="modulus" v={o().g12} set={v => upd({ g12: v })} />
      <F l="G13" q="modulus" v={o().g13} set={v => upd({ g13: v })} />
      <F l="G23" q="modulus" v={o().g23} set={v => upd({ g23: v })} />
    </>}</Show>
    <Show when={x()?.model === "neo-hookean" ? (x() as Extract<Elastic, { model: "neo-hookean" }>) : null}>{o => <>
      <F l="C10" q="stress" v={o().c10} set={v => upd({ c10: v })} />
    </>}</Show>
    <Show when={x()?.model === "mooney-rivlin" ? (x() as Extract<Elastic, { model: "mooney-rivlin" }>) : null}>{o => <>
      <F l="C10" q="stress" v={o().c10} set={v => upd({ c10: v })} />
      <F l="C01" q="stress" v={o().c01} set={v => upd({ c01: v })} />
    </>}</Show>
    <Show when={x()?.model === "yeoh" ? (x() as Extract<Elastic, { model: "yeoh" }>) : null}>{o => <>
      <F l="C10" q="stress" v={o().c10} set={v => upd({ c10: v })} />
      <F l="C20" q="stress" v={o().c20} set={v => upd({ c20: v })} />
      <F l="C30" q="stress" v={o().c30} set={v => upd({ c30: v })} />
    </>}</Show>
    <Show when={x()?.model === "ogden" ? (x() as Extract<Elastic, { model: "ogden" }>) : null}>{o => <>
      <For each={o().mu}>{(mu, i) => <>
        <F l={`μ${i() + 1}`} q="stress" v={mu} set={v => upd({ mu: o().mu.map((w, j) => j === i() ? v : w) })} />
        <R l={`α${i() + 1}`} k={`alpha${i() + 1}`} v={o().alpha[i()]} set={v => upd({ alpha: o().alpha.map((w, j) => j === i() ? v : w) })} />
      </>}</For>
      <span /><p class="ibtns"><button class="btn sm" data-ogden-add disabled={o().mu.length >= 6} onClick={() => upd({ mu: [...o().mu, o().mu[0]], alpha: [...o().alpha, -2] })}>Add a term</button><button class="btn sm" disabled={o().mu.length < 2} onClick={() => upd({ mu: o().mu.slice(0, -1), alpha: o().alpha.slice(0, -1) })}>Remove the last</button></p>
    </>}</Show>
    <Show when={rubber()}>
      <R l="Poisson's ratio ν" k="nu" v={p.m.nu} set={nu => p.put({ nu })} />
      <label>Young's modulus at rest</label><span class="mono" data-rubber-e>{num(toU("stress", p.m.e), 4)} {unit("stress")}</span>
      <span /><p class="muted small">Used by large-deformation steps of solids and parts. ν sets the bulk modulus, κ = 2μ0(1 + ν)/3(1 − 2ν) (rubber: 0.49 to 0.4999); linear steps use E = 2μ0(1 + ν), the stiffness at rest, μ0 the initial shear modulus.</p>
    </Show>
  </>;
};
