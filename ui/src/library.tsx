// Home › Materials › Library (0.11.10: moved out of dialogs.tsx into its own chunk, loaded when
// opened): metals and plastics from Datum Atlas, each with its source.
import { For, Show, createSignal, createResource } from "solid-js";
import { LibMaterial, num } from "./api";
import { openDialog, closeDialog, act, call, model } from "./store";
import { Dialog } from "./ui";
import { fmt } from "./units";

/** Home › Materials › Library: metals and plastics from Datum Atlas, with sources. Adds the chosen
 * one to the model (and calls `added` with its id). */
export const library = (added?: (id: number) => void) => openDialog(() => {
  const [lib] = createResource(() => call<LibMaterial[]>("materials_library"));
  const [q, setQ] = createSignal(""), [cur, setCur] = createSignal<string>("al-6061-t6");
  const shown = () => (lib() ?? []).filter(x => `${x.name} ${x.family}`.toLowerCase().includes(q().toLowerCase()));
  const families = () => [...new Set(shown().map(x => x.family))];
  const m = () => (lib() ?? []).find(x => x.id === cur());
  const use = async (forShapes: boolean) => {
    const x = m(), mm = model(); if (!x || !mm) return;
    const have = mm.materials.find(y => y.name === x.name);
    let id = have?.id;
    if (!have) {
      const o = await act({ Add: { item: { Material: { id: 0, name: x.name, e: x.e, nu: x.nu, rho: x.rho, fy: x.fy, k: x.k, alpha: x.alpha, cp: x.cp, sigma: x.sigma, eps_r: x.eps_r, source: x.source } } } });
      id = o?.created[0];
    }
    if (id === undefined) return;
    if (forShapes) {
      const m2 = model()!, ops = m2.shapes.filter(s => !s.hole).map(s => ({ Set: { item: { Shape: { ...s, material: id } } } })).concat(m2.members.map(b => ({ Set: { item: { Member: { ...b, material: id } } } })) as any);
      if (ops.length) await act({ Batch: ops });
    }
    closeDialog();
    added?.(id);
  };
  return (
    <Dialog title="Materials library" wide help="materials">
      <div class="mgr lib">
        <div class="mlist"><input placeholder="Search: steel, 6061, nylon…" value={q()} onInput={e => setQ(e.currentTarget.value)} />
          <Show when={lib()} fallback={<p class="muted">Loading…</p>}>
            <For each={families()}>{f => <><small class="fam">{f}</small><For each={shown().filter(x => x.family === f)}>{x => <button classList={{ on: x.id === cur() }} onClick={() => setCur(x.id)} onDblClick={() => use(false)}>{x.name}</button>}</For></>}</For>
          </Show></div>
        <Show when={m()}>{x => <div class="form">
          <h3>{x().name}</h3><p class="muted small">{x().family}</p>
          <table class="vmini"><tbody>
            <tr><td>Young's modulus E</td><td class="r">{fmt("modulus", x().e)}</td></tr><tr><td>Poisson's ratio ν</td><td class="r">{num(x().nu)}</td></tr>
            <tr><td>Density</td><td class="r">{fmt("density", x().rho)}</td></tr><tr><td>Yield strength</td><td class="r">{x().fy ? fmt("stress", x().fy) : "— (brittle or not given)"}</td></tr>
            <tr><td>Conductivity</td><td class="r">{fmt("cond", x().k)}</td></tr><tr><td>Thermal expansion</td><td class="r">{fmt("expansion", x().alpha)}</td></tr>
            <tr><td>Specific heat</td><td class="r">{fmt("cp", x().cp)}</td></tr></tbody></table>
          <p class="small"><b>Source:</b> {x().source}</p>
          <p class="muted small">Typical values for the grade: E, density, conductivity, expansion and specific heat are the middle of the usual range; the yield strength is its low end. Check them against your supplier's data before relying on a result.</p>
          <p class="ibtns"><button class="btn pri" onClick={() => use(false)}>Add to the model</button><button class="btn" onClick={() => use(true)}>Add and use everywhere</button></p>
        </div>}</Show>
      </div>
    </Dialog>
  );
});

