// Sketch Tools › Sketch (0.11.15, the mock-ups the user approved): the tool tab shown while a sketch
// is open. In the sketcher: the shapes, each with its ways of drawing under ▾ (the way last used
// stays on the button), Modify, Pattern, Constrain, the sizes of the tool in use, Inspect, and the way
// out last (Finish, Cancel). In a plane sketch of a part or a frame (0.6.2): its shapes or members.
// Loaded when a sketch opens (the Geometry tab used to swap its contents for these).
import { For, Show, createSignal } from "solid-js";
import { B, G, S, T, MmNum, SketchDraw, FramePlates } from "./ribbon";
import { Dialog } from "./ui";
import { openMenu, openDialog, closeDialog, toast, sketch } from "./store";
import { parseNum } from "./api";
import * as D from "./dialogs";
import { cad, cadRun, cadQuery, activeSketch, cadTool, pickTool, ways, setWays, TOOLS, FAMILIES, sides, setSides, slotW, setSlotW, roundR, setRoundR, EDITS, CONSTRAINTS, pickEdit, pickDim, dimWay, DIM_WAYS, tanR, setTanR, showOpen, setShowOpen, toggleConstruction, deleteSelected, rectPattern, sel as cadSel, filletR, setFilletR, chamferD, setChamferD, offsetD, setOffsetD, patN, setPatN, patA, setPatA, rowN, setRowN, rowS, setRowS, colN, setColN, colS, setColS, finishSketch, cancelSketch } from "./cad";

const NumIn = (p: { l: string; v: () => number; set: (v: number) => void; u?: string }) => (
  <label class="fld">{p.l}<input class="mono" value={p.v()} onChange={e => { const v = parseNum(e.currentTarget.value); if (v !== null) p.set(v); else e.currentTarget.value = String(p.v()); }} /><span class="unit">{p.u ?? "mm"}</span></label>
);
/** The constraint the Constrain button applies (the last one picked from its ▾). */
const [conWay, setConWay] = createSignal("coincident");
type Field = [string, string, boolean, () => number, (v: number) => void];
/** The sizes the tool in use takes, shown under Sizes (and only those). */
const sizeFields = (): Field[] => {
  const t = cadTool() ?? "";
  if (t.startsWith("poly")) return [["Sides", "", true, sides, setSides]];
  if (t.startsWith("slot")) return [["Slot width", "mm", false, slotW, setSlotW]];
  if (t === "rectr") return [["Corner radius", "mm", false, roundR, setRoundR]];
  if (t === "fillet") return [["Radius", "mm", false, filletR, setFilletR]];
  if (t === "tancircle") return [["Radius", "mm", false, tanR, setTanR]];
  if (t === "chamfer") return [["Distance", "mm", false, chamferD, setChamferD]];
  if (t === "offset") return [["Distance", "mm", false, offsetD, setOffsetD]];
  if (t === "cpattern") return [["Copies", "", true, patN, setPatN], ["Angle", "°", false, patA, v => setPatA(Math.min(360, v))]];
  return [];
};
/** Pattern › Rectangular (0.10.12): its counts and spacings in a dialog, not on the ribbon (the
 *  ribbon used to change whenever something was selected). */
const rectPatternDialog = () => {
  if (!cadSel().length) return toast("Select the curves to copy first (click them; Shift adds), then Rectangular.");
  openDialog(() => <Dialog title="Rectangular pattern" help="sketch">
    <div class="row"><NumIn l="Rows" u="" v={rowN} set={setRowN} /><NumIn l="Row spacing" v={rowS} set={setRowS} /></div>
    <div class="row"><NumIn l="Columns" u="" v={colN} set={v => setColN(Math.max(1, v))} /><NumIn l="Column spacing" v={colS} set={setColS} /></div>
    <div class="row end"><button class="btn pri" onClick={() => { closeDialog(); rectPattern(); }}>Copy</button></div>
  </Dialog>);
};
/** Inspect › Sketch Report: what the engine says of the open sketch. */
const sketchReport = async () => {
  const r = await cadQuery<any>("sketch.inspect"); if (!r) return;
  const sk = activeSketch();
  openDialog(() => <Dialog title={`Sketch report: ${sk?.name ?? ""}`} help="sketchplane">
    <table class="kv"><tbody>
      <tr><td>State</td><td>{sk?.status.replace("Solved, ", "").replace("Solved", "fully defined")}</td></tr>
      <tr><td>Curves</td><td>{(r.curves ?? []).length} ({(r.curves ?? []).filter((c: any) => c.fully_constrained).length} fully defined)</td></tr>
      <tr><td>Points</td><td>{(r.points ?? []).length}</td></tr>
      <tr><td>Closed regions</td><td>{sk?.profiles ?? 0}</td></tr>
      <tr><td>Dimensions</td><td>{(sk?.marks ?? []).filter(m => m.value !== null).map(m => `${m.name} ${+m.value!.toPrecision(5)}`).join(", ") || "none"}</td></tr>
      <tr><td>Constraints</td><td>{(sk?.marks ?? []).filter(m => m.value === null).map(m => m.name).join(", ") || "none"}</td></tr>
    </tbody></table>
    <p class="muted">Blue curves are still free to move; black ones are fixed by dimensions and constraints.</p>
  </Dialog>);
};
/** The shapes with a big button; the others are small (Mock F). */
const BIG = ["Line", "Rectangle", "Circle"];
/** The sketcher's groups. */
const CadSketchGroups = () => {
  const fam = (f: [string, string, string[]], big = true) => {
    const [name, icon, list] = f, cur = () => ways()[name] ?? list[0];
    // 0.10.3 (the user): the button shows the way it will draw; the ▾ lists every way with its own icon.
    return <B big={big} i={TOOLS[cur()].icon || icon} l={name} on={list.includes(cadTool() ?? "")} title={`${TOOLS[cur()].label}${list.length > 1 ? " (▾ for the other ways)" : ""}`} run={() => pickTool(cur())}
      dd={list.length > 1 ? (e: MouseEvent) => openMenu(e, list.map(k => ({ label: TOOLS[k].label, icon: TOOLS[k].icon, on: k === cur(), run: () => { setWays({ ...ways(), [name]: k }); pickTool(k); } }))) : undefined} />;
  };
  return <>
      <G l="Draw" pin><For each={BIG}>{n => fam(FAMILIES.find(f => f[0] === n)!)}</For>
        <S><For each={FAMILIES.filter(f => !BIG.includes(f[0])).slice(0, 3)}>{f => fam(f, false)}</For></S>
        <S><For each={FAMILIES.filter(f => !BIG.includes(f[0])).slice(3)}>{f => fam(f, false)}</For>
          <B i="tanarc" l="Tangent Arc" on={cadTool() === "tanarc"} run={() => pickEdit("tanarc")} title={EDITS.tanarc.hint.join(", then ")} /></S>
        <S><B i="tancircle" l="Tangent Circle" on={cadTool() === "tancircle"} run={() => pickEdit("tancircle")} title={`${EDITS.tancircle.hint.join(", then ")}; its radius under Sizes`} />
          <B i="project" l="Project Solids" off={!(cad()?.bodies.length)} run={() => cadRun("sketch.project", { refs: (cad()?.bodies ?? []).map(b => ({ body: b.name })) })} title="Bring the solids' outlines, as seen square to the sketch, into it: lines to draw on and dimension to" /></S>
        {/* 0.10.20: drawing as construction is the sketch panel's Draw as switch (one place for it). */}</G>
      <G l="Modify"><B big keep i={EDITS.trim.icon} l={EDITS.trim.label} on={cadTool() === "trim"} run={() => pickEdit("trim")} title={EDITS.trim.hint.join(", then ")} />
        <S><For each={["extend", "offset"]}>{k => <B i={EDITS[k].icon} l={EDITS[k].label} on={cadTool() === k} run={() => pickEdit(k)} title={EDITS[k].hint.join(", then ")} />}</For></S>
        <S><For each={["fillet", "chamfer"]}>{k => <B i={EDITS[k].icon} l={EDITS[k].label} on={cadTool() === k} run={() => pickEdit(k)} title={EDITS[k].hint.join(", then ")} />}</For></S></G>
      <G l="Pattern"><S><B i="mirror" l="Mirror" on={cadTool() === "mirror"} run={() => pickEdit("mirror")} title="Mirror the selected curves in a line" />
        <B i="cpattern" l="Circular" on={cadTool() === "cpattern"} run={() => pickEdit("cpattern")} title="Copy the selected curves around a centre" />
        <B i="pattern" l="Rectangular" run={() => { pickEdit(null); rectPatternDialog(); }} title="Copy the selected curves in rows (and columns): counts and spacings in a small dialog" /></S></G>
      <G l="Constrain" pin><B big keep i={DIM_WAYS.find(w => w.k === dimWay())?.icon ?? "dim"} l="Dimension" on={cadTool() === "dimension"} run={() => pickDim()} title={`${DIM_WAYS.find(w => w.k === dimWay())?.label}: ${DIM_WAYS.find(w => w.k === dimWay())?.hint}. Click what to size, move to where the value goes, click, type the size (D; ▾ for the other kinds)`}
          dd={e => openMenu(e, DIM_WAYS.map(w => ({ label: w.k === "measure" ? `${w.label} (does not fix the size)` : w.label, icon: w.icon, on: w.k === dimWay(), run: () => pickDim(w.k) })))} />
        <B big i="constrain" l={EDITS[conWay()].label} on={CONSTRAINTS.includes(cadTool() ?? "")} run={() => pickEdit(conWay())} title={`${EDITS[conWay()].label}: ${EDITS[conWay()].hint.join(", then ")} (▾ for the others)`}
          dd={e => openMenu(e, CONSTRAINTS.map(k => ({ label: EDITS[k].label, on: k === conWay(), run: () => { setConWay(k); pickEdit(k); } })))} />
        <S><B i="construction" l="Make Construction" run={toggleConstruction} title="Turn the selected curves into construction, or back" /><B i="del" l="Delete" run={deleteSelected} title="Delete the selected curves (Delete key)" /></S></G>
      <Show when={sizeFields().length}><G l="Sizes"><S><For each={sizeFields()}>{f => <MmNum l={f[0]} u={f[1]} int={f[2]} title={f[0]} v={f[3]} set={f[4]} />}</For></S></G></Show>
      <G l="Inspect"><S><B i="openends" l="Open Ends" on={showOpen()} run={() => setShowOpen(!showOpen())} title="Show the points where only one curve ends: a shape that is not closed cannot be extruded" /><B i="skreport" l="Sketch Report" run={sketchReport} title="What is still free in the sketch, its dimensions and constraints, loose ends" /><B i="fx" l="Parameters" run={() => import("./solidtools").then(k => k.parametersDialog())} title="Named sizes (W = 40) that dimensions and features can use" /></S></G>
      <G l="Exit"><S><B i="undo" l="Undo" off={!cad()?.undo} run={() => cadRun("edit.undo")} title="Undo the last change to the sketch" /><B i="select" l="Select" on={!cadTool() || cadTool() === "select"} run={() => pickEdit("select")} title="Pick curves, points and dimensions (Esc)" /></S>
        <B big keep i="check" l="Finish Sketch" run={() => finishSketch()} title="Keep the sketch and leave it (then Extrude or Revolve)" /><B big i="clear" l="Cancel" run={() => cancelSketch()} title="Leave the sketch without keeping it" /></G>
  </>;
};

/** A plane sketch of a part or a frame (0.6.2): its shapes or members, then the way out. */
const PlaneSketchGroups = () => <Show when={sketch()}>{sk => <>
        <Show when={sk().kind === "part"} fallback={<G l="Draw" h="members"><T big i="beam" l="Line (Beam)" t="beam" title="Draw beams: click two points; it goes on from the last" /><T big i="truss" l="Truss Bar" t="truss" /><S><T i="node" l="Node" t="node" /><B i="nodeat" l="Node at…" run={() => D.nodeAt()} /></S></G>}><SketchDraw /></Show>
        <Show when={sk().kind === "frame"}><FramePlates /></Show>
        <G l="Exit" h="sketchplane"><B big i="check" l="Finish Sketch" run={() => import("./sketchmode").then(k => k.finishSketch())} title="Keep the sketch" /><B big i="clear" l="Cancel" run={() => import("./sketchmode").then(k => k.cancelSketch())} title="Throw the sketch away" /></G>
      </>}</Show>;

export const SketchGroups = () => <Show when={sketch()} fallback={<Show when={activeSketch()}><CadSketchGroups /></Show>}><PlaneSketchGroups /></Show>;
export default SketchGroups;
