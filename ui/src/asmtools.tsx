// The assembly tools on the Geometry tab of a modelled solid (0.10.19; their own tab until 0.11.15): reference planes, axes and
// points; a face split, deleted or replaced; overlaps between solids, the exploded view; and
// repairing an imported solid. Loaded when the tab is opened (the window's startup stays small).
import { For, Show, createSignal } from "solid-js";
import { B, G, S, MmNum, offsetPlaneDialog } from "./ribbon";
import { Dialog, Row } from "./ui";
import { toast, openDialog, openMenu } from "./store";
import { cad, cadRun, cadQuery, cad3Tool, pick3, CadHit, planeOff, setPlaneOff, exploded, setExploded } from "./cad";

type Tool = { label: string; hint: string; needs: "face" | "edge"; two?: string; menu?: (h: CadHit, plane: unknown) => [string, object]; run?: (h: CadHit, first: CadHit | null) => [string, object] | null };
// A face is named by its point, its solid and its index (the engine needs all three for an exact pick).
const ref = (h: CadHit, k: "face" | "edge") => k === "face" ? { face: h.face!.at, body: h.face!.body, index: h.face!.index } : { edge: h.edge!.at, body: h.edge!.body };
export const GEO3: Record<string, Tool> = {
  "g:planeoff": { label: "Plane off a face", hint: "Click a flat face: a plane parallel to it, set off by the offset (Sizes)", needs: "face", run: h => ["construct.plane.offset", { base: ref(h, "face"), offset: planeOff() }] },
  "g:planemid": { label: "Plane midway", hint: "Click the first of two faces: the plane goes halfway between them", two: "Now click the second face", needs: "face", run: (h, f) => f?.face ? ["construct.plane.midplane", { a: ref(f, "face"), b: ref(h, "face") }] : null },
  "g:axisedge": { label: "Axis along an edge", hint: "Click a straight edge: an axis along it", needs: "edge", run: h => ["construct.axis.edge", { edge: ref(h, "edge") }] },
  "g:axiscyl": { label: "Axis through a hole", hint: "Click the face of a hole or a round boss: an axis down its middle", needs: "face", run: h => ["construct.axis.through_cylinder", { face: ref(h, "face") }] },
  "g:pointctr": { label: "Point at a centre", hint: "Click a round edge: a point at its centre", needs: "edge", run: h => ["construct.point.center", { of: ref(h, "edge") }] },
  "g:splitface": { label: "Split a face", hint: "Click the face to split, then choose the plane that splits it", needs: "face", menu: (h, pl) => ["solid.split_face", { faces: [h.face!.at], body: h.face!.body, plane: pl }] },
  "g:deleteface": { label: "Delete a face", hint: "Click a face to take away (a rounded edge, a boss, a blind hole): the faces around it close the gap", needs: "face", run: h => ["face.delete", { faces: [h.face!.at], body: h.face!.body }] },
  "g:replaceface": { label: "Replace a face", hint: "Click a flat face, then choose the plane it moves to (the solid follows)", needs: "face", menu: (h, pl) => ["solid.replace_face", { faces: [h.face!.at], body: h.face!.body, target: pl }] },
};

/** The first of two clicks (Plane midway), for the tool it was made with. */
let first: { tool: string; hit: CadHit } | null = null, lastXY = { x: 200, y: 200 };
window.addEventListener("pointerup", e => { lastXY = { x: e.clientX, y: e.clientY }; }, true);
/** A click in the 3D view with one of these tools. */
export const geoClick = async (h: CadHit, t: string) => {
  const T = GEO3[t]; if (!T) return;
  if ((T.needs === "face" && !h.face) || (T.needs === "edge" && !h.edge)) return toast(T.hint);
  if (T.menu) {
    const at = h.face!.at, go = (pl: unknown) => { const [c, p] = T.menu!(h, pl); cadRun(c, p); };
    return openMenu(lastXY, [
      ...([["XY", "the floor (XY)"], ["XZ", "the front (XZ)"], ["YZ", "the side (YZ)"]] as const).map(([k, l]) => ({ label: `By ${l}`, run: () => go(k) })),
      ...(cad()?.planes ?? []).map(p => ({ label: `By ${p.name}`, run: () => go(p.name) })),
      ...([["X", [1, 0, 0]], ["Y", [0, 1, 0]], ["Z", [0, 0, 1]]] as const).map(([k, n]) => ({ label: `Through the point clicked, square to ${k}`, run: () => go({ origin: at, normal: n }) })),
    ]);
  }
  if (T.two && first?.tool !== t) { first = { tool: t, hit: h }; return toast(T.two, true); }
  const c = T.run!(h, first?.hit ?? null); first = null;
  if (c) await cadRun(c[0], c[1]);
};

/** The Assembly tab's groups for a modelled solid. */
const AsmGroups = () => {
  const on = (...ks: string[]) => ks.includes(cad3Tool() ?? "");
  const two = () => (cad()?.bodies.length ?? 0) < 2;
  return <>
    <G l="Assembly" h="parts"><B big i="plane" l="Plane" on={on("g:planeoff", "g:planemid")} dd={e => openMenu(e, [{ label: "Off a face…", run: () => pick3("g:planeoff") }, { label: "Midway between two faces…", run: () => pick3("g:planemid") }, { label: "Off the floor, front or side…", run: () => offsetPlaneDialog() }])} title="A reference plane to sketch on, split by or cut with" />
      <S><B i="axis" l="Axis" on={on("g:axisedge", "g:axiscyl")} dd={e => openMenu(e, [{ label: "Along an edge", run: () => pick3("g:axisedge") }, { label: "Through a hole or cylinder", run: () => pick3("g:axiscyl") }])} title="A reference axis: along an edge, or down the middle of a hole" />
        <B i="point" l="Point" on={on("g:pointctr")} run={() => pick3("g:pointctr")} title={GEO3["g:pointctr"].hint} />
        <B i="offplane" l="Offset Plane" run={() => offsetPlaneDialog()} title="A plane parallel to the floor, front or side, set off by a distance: sketch on it" /></S>
      <S><For each={[["g:splitface", "splitface", "Split a Face"], ["g:deleteface", "delface", "Delete a Face"], ["g:replaceface", "replaceface", "Replace a Face"]] as const}>{([k, i, l]) => <B i={i} l={l} on={on(k)} run={() => pick3(k)} title={GEO3[k].hint} />}</For></S>
      <S><B i="overlaps" l="Overlaps" off={two()} run={overlapsDialog} title="Find solids that overlap one another, and by how much (needs two solids or more)" />
      <B i="exploded" l="Exploded" on={exploded() > 0} off={two()} run={() => setExploded(exploded() ? 0 : 1)} dd={e => openMenu(e, ([["Together", 0], ["A little apart", 0.4], ["Apart", 1], ["Far apart", 2]] as const).map(([l, v]) => ({ label: l, on: exploded() === v, run: () => setExploded(v) })))} title="Draw the solids apart from one another, to see how they fit (the view only; the model is not moved)" />
      <B i="repair" l="Repair" off={!(cad()?.bodies.length)} run={repairDialog} title="Repair an imported solid: sew its gaps, and patch its holes if asked" /></S></G>
    <Show when={cad3Tool() === "g:planeoff"}><G l="Sizes"><S><MmNum l="Offset" title="Offset" v={planeOff} set={setPlaneOff} /></S></G></Show>
  </>;
};
export default AsmGroups;

type Overlap = { a: string; b: string; volume_mm3?: number };
/** Solids that overlap one another, and by how much (the engine intersects each pair). */
export const overlapsDialog = async () => {
  const r = await cadQuery<{ interferences?: Overlap[]; unchecked?: { a: string; b: string | null; reason: string }[] }>("inspect.interference", {});
  if (!r) return;
  const list = r.interferences ?? [], skipped = r.unchecked ?? [];
  openDialog(() => <Dialog title="Overlaps" help="modelling">
    <Show when={list.length} fallback={<p>No two solids overlap{skipped.length ? " among those checked" : ""}.</p>}>
      <table class="tbl"><thead><tr><th>Solid</th><th>With</th><th class="r">Overlap (mm³)</th></tr></thead>
        <tbody><For each={list}>{o => <tr><td>{o.a}</td><td>{o.b}</td><td class="r mono">{o.volume_mm3 !== undefined ? (+o.volume_mm3.toPrecision(4)).toLocaleString() : "—"}</td></tr>}</For></tbody></table>
      <p class="muted small">Where solids overlap they are joined when meshed; to keep them apart, move one, or cut one with the other (Combine).</p>
    </Show>
    <Show when={skipped.length}><p class="muted small">Not checked: {skipped.map(u => `${u.a}${u.b ? ` and ${u.b}` : ""} (${u.reason})`).join("; ")}.</p></Show>
  </Dialog>);
};

/** Repair an imported solid: its gaps sewn (within a gap), and its holes patched if asked. */
export const repairDialog = () => {
  const bodies = (cad()?.bodies ?? []).map(b => b.name);
  if (!bodies.length) return toast("There is no solid to repair.");
  const [body, setBody] = createSignal(bodies[0]), [gap, setGap] = createSignal("0.2"), [patch, setPatch] = createSignal(false);
  openDialog(() => <Dialog title="Repair a solid" help="modelling" okText="Repair" ok={async () => { if (!(await cadRun("body.repair", { body: body(), gap: +gap() || 0.2, patch_holes: patch() }))) return false; toast(`${body()} repaired: one step to undo.`, true); }}>
    <p class="muted small">For a solid imported from a STEP file that does not close: free edges that pair up within the gap are sewn together; holes left can be patched.</p>
    <div class="form">
      <Row label="Solid"><select value={body()} onChange={e => setBody(e.currentTarget.value)}><For each={bodies}>{b => <option value={b}>{b}</option>}</For></select></Row>
      <Row label="Gap to sew (mm, at most 1)"><input class="mono" value={gap()} onInput={e => setGap(e.currentTarget.value)} /></Row>
      <Row label="Holes left"><label class="chk"><input type="checkbox" checked={patch()} onChange={e => setPatch(e.currentTarget.checked)} /> Patch them</label></Row>
    </div>
  </Dialog>);
};
