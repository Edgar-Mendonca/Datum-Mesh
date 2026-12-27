// Mesh › Seeds (0.11.4, loaded on demand): a count of elements, or an element size, on edges of
// the modelled solids, for Datum Mesh's hex mesher. Each seed is kept in the mesh settings by the
// edge's lasting name, so it holds when the solids are meshed again; a count is kept as it is, a
// size is a target. The engine works out every count (opposite sides equal, the layers of a
// sweep alike) and refuses counts that cannot all hold, naming the edges.
import { createSignal, For, Show } from "solid-js";
import { Dialog } from "./ui";
import { openDialog, call, act, model, toast } from "./store";
import { num, Seed } from "./api";
import { toU, fromU, unit } from "./units";
import { setMeshOld } from "./cad";
import { meshSolids } from "./study";

type EdgeRow = { name: string; length: number; at: number[]; count: number | null };
type Kind = "" | "count" | "size";

/** The edge's name without its solid, for a table. */
const short = (n: string) => n.slice(n.indexOf("/") + 1);

export const seedsDialog = async () => {
  const edges = await call<EdgeRow[]>("cad_edges");
  if (!edges) return;
  if (!edges.length) { toast("There are no edges to seed yet: model a solid first (Geometry › New Sketch, then Extrude)."); return; }
  const had = new Map((model()?.mesh.seeds ?? []).map(s => [s.edge, s]));
  const rows = edges.map(e => {
    const s = had.get(e.name);
    const [kind, setKind] = createSignal<Kind>(s?.count != null ? "count" : s?.size != null ? "size" : "");
    const [val, setVal] = createSignal(s?.count != null ? String(s.count) : s?.size != null ? num(toU("len", s.size), 4) : "");
    return { e, kind, setKind, val, setVal };
  });
  const [filter, setFilter] = createSignal("");
  const lost = [...had.keys()].filter(n => !edges.some(e => e.name === n));
  const ok = async () => {
    const seeds: Seed[] = [];
    for (const r of rows) {
      const k = r.kind(), v = Number(r.val().trim().replace(",", "."));
      if (!k) { if (had.has(r.e.name)) seeds.push({ edge: r.e.name }); continue; }
      if (!Number.isFinite(v) || v <= 0) { toast(`The seed on ${short(r.e.name)} needs a number above zero.`); return false; }
      if (k === "count") { if (!Number.isInteger(v)) { toast(`A count is a whole number (${short(r.e.name)}).`); return false; } seeds.push({ edge: r.e.name, count: v }); }
      else seeds.push({ edge: r.e.name, size: fromU("len", v) });
    }
    if (!seeds.length) return;
    const o = await act({ Seed: { seeds } });
    if (!o) return false;
    setMeshOld(true);
    if (model()?.mesh.hex) await meshSolids();
  };
  openDialog(() => <Dialog title="Seeds" help="seeds" okText="Apply" ok={ok}>
    <p class="muted small">A count of elements (kept as it is) or an element size (a target) on edges of the solids, for hexahedra. Opposite sides of each mapped face, and every layer of a sweep, take one count; counts that cannot all hold are refused with the edges named. Seeds are kept by the edge's name, so they hold when the solids are meshed again.</p>
    <Show when={lost.length}><p class="warn small" data-seeds-lost>{lost.length} seed{lost.length === 1 ? " is" : "s are"} on edges the solid no longer has: kept, not used.</p></Show>
    <input class="seedfind" placeholder="Find an edge by its faces' names" value={filter()} onInput={e => setFilter(e.currentTarget.value)} />
    <div class="seedlist"><table class="tbl ttab" data-table="seeds"><thead><tr><th>Edge (between faces)</th><th class="r">Length ({unit("len")})</th><th class="r">Now</th><th>Seed</th><th>Value</th></tr></thead><tbody>
      <For each={rows.filter(r => !filter() || r.e.name.toLowerCase().includes(filter().toLowerCase()))}>{r => <tr data-edge={r.e.name}>
        <td class="mono small" title={r.e.name}>{short(r.e.name)}</td>
        <td class="r mono">{num(toU("len", r.e.length * 1e-3), 4)}</td>
        <td class="r mono">{r.e.count ?? "—"}</td>
        <td><select value={r.kind()} onChange={ev => r.setKind(ev.currentTarget.value as Kind)}><option value="">none</option><option value="count">count</option><option value="size">size</option></select></td>
        <td><input class="mono seedval" disabled={!r.kind()} value={r.val()} placeholder={r.kind() === "size" ? unit("len") : r.kind() === "count" ? "elements" : ""} onInput={ev => r.setVal(ev.currentTarget.value)} /></td>
      </tr>}</For>
    </tbody></table></div>
  </Dialog>);
};
