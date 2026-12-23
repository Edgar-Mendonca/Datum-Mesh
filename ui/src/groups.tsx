// Display Groups (0.10.21), loaded when first opened: which pieces of a solved model are drawn
// (its solids, or its materials), a box the drawing is limited to, and named groups saved with the
// model. The colours and the legend then span what is shown. Only how the results are looked at:
// nothing is solved again, and the results stay up to date.
import { For, Show, createSignal } from "solid-js";
import { Dialog, Row } from "./ui";
import { openDialog, closeDialog, model, partRes, solidRes, act, toast } from "./store";
import { shownSet, setShownSet } from "./parts";
import { DisplayGroup, P3, num } from "./api";
import { toD, fromD, zUp } from "./axes";
import { toU, fromU, unit } from "./units";

/** The pieces a solved model has, by their key ("Body1", "#12") and the name shown. */
export const piecesOf = (): { key: string; name: string }[] => {
  const m = model(), sr = solidRes(), pr = partRes();
  const keys: string[] = sr ? (sr.surface as { pieces?: string[] }).pieces ?? [] : pr ? [...new Set(pr.mesh.mat.map(x => `#${x}`))] : [];
  return keys.map(key => ({ key, name: key.startsWith("#") ? m?.materials.find(x => x.id === +key.slice(1))?.name ?? `Material ${key.slice(1)}` : key }));
};
/** The box around the whole solved model (engine axes). */
const extent = (): [P3, P3] | null => {
  const sr = solidRes(), pr = partRes();
  const pts: number[][] = sr ? sr.surface.nodes : pr ? pr.mesh.nodes.map(p => [p[0], p[1], 0]) : [];
  if (!pts.length) return null;
  const lo: P3 = [Infinity, Infinity, Infinity], hi: P3 = [-Infinity, -Infinity, -Infinity];
  for (const p of pts) for (let i = 0; i < 3; i++) { lo[i] = Math.min(lo[i], p[i]); hi[i] = Math.max(hi[i], p[i]); }
  return [lo, hi];
};
/** Show a saved group, or everything. */
export const useGroup = (g: DisplayGroup | null) => setShownSet(g ? { show: g.show.length ? g.show : null, within: g.within ?? null, name: g.name } : { show: null, within: null, name: null });

export const groupsDialog = () => {
  const pieces = piecesOf(), ext = extent(), dims = zUp() ? 3 : 2, cur = shownSet();
  const [on, setOn] = createSignal<Set<string>>(new Set(cur.show ?? pieces.map(p => p.key)));
  // The box as shown (display axes and units), by its lowest and highest corner.
  const shownBox = (b: [P3, P3]) => { const a = toD(b[0]), c = toD(b[1]); return [0, 1, 2].map(i => [Math.min(a[i], c[i]), Math.max(a[i], c[i])].map(v => num(toU("coord", v), 5))); };
  const [boxOn, setBoxOn] = createSignal(!!cur.within), [box, setBox] = createSignal<string[][]>(shownBox(cur.within ?? ext ?? [[0, 0, 0], [0, 0, 0]]));
  const [name, setName] = createSignal(cur.name ?? "");
  const read = (): Omit<DisplayGroup, "name"> | null => {
    const show = pieces.length > 1 && on().size < pieces.length ? [...on()] : [];
    if (pieces.length > 1 && !on().size) { toast("Show at least one piece."); return null; }
    if (!boxOn()) return { show };
    const v = box().map(r => r.map(x => +x.replace("−", "-").replace(",", ".")));
    if (v.slice(0, dims).flat().some(x => !Number.isFinite(x))) { toast("The box takes numbers."); return null; }
    const lo = fromD(v.map(r => fromU("coord", r[0])) as P3), hi = fromD(v.map(r => fromU("coord", r[1])) as P3);
    // A plane part has no depth: its box spans any z.
    if (dims === 2) { lo[2] = -1e9; hi[2] = 1e9; }
    return { show, within: [lo, hi] };
  };
  const apply = () => { const g = read(); if (!g) return false; setShownSet({ show: g.show.length ? g.show : null, within: g.within ?? null, name: name().trim() || null }); };
  const save = async () => {
    const g = read(), n = name().trim(); if (!g) return;
    if (!n) { toast("Name the group to save it."); return; }
    const all = (model()?.display_groups ?? []).filter(x => x.name !== n);
    if (await act({ SetDisplayGroups: { groups: [...all, { name: n, ...g }] } })) { setShownSet({ show: g.show.length ? g.show : null, within: g.within ?? null, name: n }); toast(`Saved the group ${n} with the model.`, true); }
  };
  const remove = (n: string) => act({ SetDisplayGroups: { groups: (model()?.display_groups ?? []).filter(x => x.name !== n) } });
  const AX = ["X", "Y", "Z"];
  openDialog(() => <Dialog title="Display Groups" help="results" okText="Show" ok={apply} extra={<button class="btn" onClick={() => { useGroup(null); closeDialog(); }}>Show All</button>}>
    <p class="muted small">Which pieces of the result are drawn, and a box to look inside. The colours and the legend span only what is shown. Saved groups are kept in the model file.</p>
    <div class="form">
      <Show when={pieces.length > 1} fallback={<Row label="Pieces"><span class="muted small">One piece: limit the drawing with a box below.</span></Row>}>
        <Row label="Pieces"><div class="gpieces"><For each={pieces}>{p =>
          <span class="gpiece"><label class="chk"><input type="checkbox" checked={on().has(p.key)} onChange={e => { const s = new Set(on()); if (e.currentTarget.checked) s.add(p.key); else s.delete(p.key); setOn(s); }} />{p.name}</label><button class="lnk" title={`Show ${p.name} alone`} onClick={() => setOn(new Set([p.key]))}>only</button></span>}</For>
          <span class="gbtns"><button class="lnk" onClick={() => setOn(new Set(pieces.map(p => p.key)))}>All</button><button class="lnk" onClick={() => setOn(new Set())}>None</button></span></div></Row>
      </Show>
      <Row label="Box"><label class="chk"><input type="checkbox" checked={boxOn()} onChange={e => setBoxOn(e.currentTarget.checked)} />Only inside a box</label></Row>
      <Show when={boxOn()}><For each={AX.slice(0, dims)}>{(a, i) =>
        <Row label={`${a} from, to (${unit("coord")})`}><span class="gbox"><input class="mono" value={box()[i()][0]} onInput={e => setBox(box().map((r, k) => k === i() ? [e.currentTarget.value, r[1]] : r))} /><input class="mono" value={box()[i()][1]} onInput={e => setBox(box().map((r, k) => k === i() ? [r[0], e.currentTarget.value] : r))} /></span></Row>}</For></Show>
      <Row label="Name"><span class="gsave"><input value={name()} placeholder="e.g. Bracket only" onInput={e => setName(e.currentTarget.value)} /><button class="btn sm" onClick={save} title="Keep this group in the model file">Save Group</button></span></Row>
    </div>
    <Show when={model()?.display_groups?.length}>
      <h4>Saved groups</h4>
      <div class="glist"><For each={model()!.display_groups!}>{g =>
        <div class="grow2"><button class="lnk" onClick={() => { useGroup(g); closeDialog(); }} title="Show this group">{g.name}</button><span class="muted small">{g.show.length ? `${g.show.length} of ${pieces.length} pieces` : "every piece"}{g.within ? ", in a box" : ""}</span><button class="x" title={`Delete the group ${g.name}`} onClick={() => remove(g.name)}>×</button></div>}</For></div>
    </Show>
  </Dialog>);
};
