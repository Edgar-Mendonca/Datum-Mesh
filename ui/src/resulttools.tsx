// Result Tools › Results (0.11.15, the mock-ups the user approved): the tool tab shown once there
// are results. Contours, what is shown, inspecting and reporting; a frame's diagrams, dynamics,
// design members and envelope; the mode shapes. Loaded with the first results (the window starts
// smaller).
import { Show } from "solid-js";
import { B, G, S } from "./ribbon";
import { model, results, show, partRes, solidRes, modes, modeOn, setModeOn, openMenu, toast, frameRes, spaceRes } from "./store";
import { fieldsFor, curField, flowWord } from "./parts";
import { C } from "./cmds";
import { envelope, hasEnvelope } from "./cases";
import { partPathDialog, pathDialog, dynDialog, dynOf } from "./steps";
import { isFrame, isBuckle, isSolidA } from "./api";
import { q3, setQ3, Q3 } from "./space3";
import { setPlane } from "./plane3";

/** Contour results of a part, 2D or 3D. */
const pres = () => !!partRes() || !!solidRes();
/** A contour field button: shows that result on the part (each with its own picture). */
const FIELD_ICON: Record<string, string> = { vm: "f-vm", umag: "f-disp", s1: "f-s1", sf: "f-sf", t: "f-temp", qmag: "f-flux", qx: "f-fluxx", qy: "f-fluxy", v: "f-volt", emag: "f-efield" };
const F = (p: { k: string; l: string; big?: boolean }) => <B i={FIELD_ICON[p.k] ?? "contour"} l={p.l} big={p.big} on={pres() && curField().key === p.k} off={!pres()} run={() => C.show({ field: p.k })} />;

export const ResultsGroups = () => {
  const m = () => model();
  const frame = () => isFrame(m()?.analysis), heat = () => m()?.analysis === "heat" || m()?.analysis === "solidheat", sp = () => m()?.analysis === "space", solid3 = () => isSolidA(m()?.analysis);
  return <>
        <Show when={frame()} fallback={<>
          <G l="Contours" h="contours"><Show when={!heat()} fallback={flowWord(partRes() ?? solidRes() ?? {}) === "Heat" ? <><F big k="t" l="Temperature" /><S><F k="qmag" l="Heat Flux" /><F k="qx" l="Flux in x" /><F k="qy" l="Flux in y" /></S></> : <><F big k="v" l="Voltage" /><S><F k="emag" l="Electric Field" /></S></>}>
            <F big k="vm" l="Von Mises" /><S><F k="umag" l="Displacement" /><F k="s1" l="Principal σ1" /><F k="sf" l="Safety Factor" /></S></Show>
            <S><B i="contour" l="More Results" dd={e => openMenu(e, fieldsFor(m()!.analysis).map(f => ({ label: f.name, on: curField().key === f.key, run: () => C.show({ field: f.key }) })))} off={!pres()} /><B i="bands" l="Colour Bands" run={() => import("./bands").then(k => k.bandsDialog())} off={!pres()} title="How many bands, smooth or banded, the colours and a fixed range" /><B i="groups" l="Display Groups" run={() => import("./groups").then(k => k.groupsDialog())} off={!pres()} title="Show some pieces only, or what lies inside a box; save groups with the model" /></S></G>
          <G l="Show" h="contours"><S><Show when={!heat()}><B i="deform" l="Deformed Shape" on={show().deformed} run={() => C.show({ deformed: !show().deformed })} off={!pres()} /></Show><B i="meshlines" l="Mesh Lines" on={show().mesh} run={() => C.show({ mesh: !show().mesh })} off={!pres()} /><Show when={!solid3()}><B i="perelem" l="Per Element" on={show().elem} run={() => C.show({ elem: !show().elem })} off={!partRes()} /></Show></S></G>
          <G l="Inspect" h="results"><S><B i="restable" l="Tables and Equilibrium" run={() => C.view("results")} off={!pres()} /><Show when={(solidRes() as any)?.history}><B i="intime" l="In Time" run={() => import("./graphs").then(k => k.timeDialog())} title="The largest movement and the energies through the explicit-dynamics step" /></Show><Show when={solidRes()?.volume || partRes()}><B i="path" l="Along a Path" run={() => import("./graphs").then(k => k.lineDialog())} title="The result shown, graphed along a path of points through the part or the solid" /></Show><Show when={((results() as any)?.frames?.at?.length ?? 0) > 1}><B i="atpoint" l="At a Point" run={() => import("./graphs").then(k => k.pointDialog())} title="A result at one point through every increment or time solved" /></Show></S></G>
          <Show when={!heat()}><G l="Path" h="plasticity"><B big i="curve" l="Load–Deflection" run={partPathDialog} off={!((results() as any)?.path?.umax)} title="The load against the largest movement, through an elastic-plastic solve" /></G></Show>
        </>}>
          <G l="Shape" h="results"><B big i="deform" l="Deflected Shape" on={show().deformed} run={() => C.show({ deformed: !show().deformed })} off={!results()} /></G>
          <Show when={sp()}>{(() => { const Q = (p: { k: Q3; l: string; big?: boolean }) => <B big={p.big} i={({ util: "util", d: "deflc", n: "daxial", t: "torque", mz: "dmoment", my: "dmy", vy: "dshear" } as Record<string, string>)[p.k] ?? "diagram"} l={p.l} on={q3() === p.k} run={() => { setQ3(q3() === p.k ? "none" : p.k); setPlane("3d"); }} off={!results()} />; return <>
            <G l="Colour By" h="space"><Q big k="util" l="Utilisation" /><S><Q k="n" l="Axial Force" /><Q k="t" l="Torque" /><Q k="d" l="Deflection" /></S><S><Q k="mz" l="Moment Mz" /><Q k="my" l="Moment My" /><Q k="vy" l="Shear Vy" /></S></G>
            <G l="Inspect" h="results"><S><B i="restable" l="Tables and Equilibrium" run={() => C.view("results")} off={!results()} /></S></G></>; })()}</Show>
          <Show when={!sp()}><G l="Diagrams" h="diagrams"><B big i="dmoment" l="Bending Moment" on={show().diagram === "m"} run={() => C.show({ diagram: show().diagram === "m" ? "none" : "m" })} off={!results()} />
            <S><B i="dshear" l="Shear Force" on={show().diagram === "v"} run={() => C.show({ diagram: show().diagram === "v" ? "none" : "v" })} off={!results()} /><B i="daxial" l="Axial Force" on={show().diagram === "n"} run={() => C.show({ diagram: show().diagram === "n" ? "none" : "n" })} off={!results()} /></S></G>
          <G l="Inspect" h="results"><S><B i="reactions" l="Reactions" on={show().reactions} run={() => C.show({ reactions: !show().reactions })} off={!results()} /><B i="util" l="Utilisation" on={show().util} run={() => C.show({ util: !show().util })} off={!results()} /><B i="restable" l="Tables and Equilibrium" run={() => C.view("results")} off={!results()} /></S></G></Show>
          <G l="Dynamics" h="dynamics"><B big i="wave" l="Dynamics" run={dynDialog} off={!dynOf()} title="A dynamic solve's modes (response spectrum) or its record over time (time history)" /></G>
          <G l="Path" h="steps"><B big i="curve" l="Load–Deflection" run={pathDialog} off={!(frameRes()?.path ?? spaceRes()?.path)} title="The load against the movement of a node, through a large-deflection solution" /></G>
          <G l="Design Members" h="design"><B big i="checks" l="Mechanics Checks" run={() => import("./design").then(k => k.checksDialog())} title="Stress against yield, the Euler load and deflection of every design member, with the formulas and values; from mechanics, not a design code" />
            <S><B i="probe" l="Values Along" run={() => import("./design").then(k => k.valuesDialog())} off={!(m()?.design_members ?? []).length} title="Axial force, shear, moment and deflection at any distance along a design member, both sides of a jump" /><B i="drift" l="Storey Drift" run={() => import("./design").then(k => k.checksDialog("drift"))} title="Each storey's movement against the one below, over its height, against your limit" /></S></G>
          <G l="Combinations" h="cases"><B big i="envelope" l="Envelope" run={envelope} off={!hasEnvelope()} title="The largest and smallest member forces and reactions over every combination" /></G>
        </Show>
        <Show when={modes()}>{r => <Show when={isBuckle(r())} fallback={<G l="Vibration" h="modes"><B big i="modeshapes" l="Mode Shapes" on={modeOn()} run={() => setModeOn(!modeOn())} title="Show the natural modes on the drawing instead of the static results" /></G>}><G l="Buckling" h="buckle"><B big i="buckshapes" l="Buckled Shapes" on={modeOn()} run={() => setModeOn(!modeOn())} title="Show the buckled shapes on the drawing instead of the static results" /></G></Show>}</Show>
        <G l="Report" h="report"><B big i="print" l="Print" run={C.print} /><S><B i="doc" l="Results Report" run={() => C.view("report")} /><B i="report" l="Report Builder" run={() => import("./print").then(k => { k.openBuilder(); C.print(); })} title="Choose the report's sections and their order, add your notes and the view as shown, then print or save as PDF" /><B i="export" l="Export" off={!results()} dd={e => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); import("./export").then(k => openMenu({ x: r.left, y: r.bottom + 2 }, k.exportItems())); }} title="The results as CSV or a VTU file, written by the engine, or a picture of the view" /></S><S><B i="csv" l="Send to Datum Plot" off={!results()} dd={e => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); import("./link").then(k => { const t = k.plotTables(); if (t.length) openMenu({ x: r.left, y: r.bottom + 2 }, t); else toast("Nothing to plot yet: a nonlinear step, a time history or natural frequencies give curves and lists."); }); }} title="A curve or list from this solve, as a table for Datum Plot (graphs)" /><B i="calc" l="Send to Datum Calc" off={!results()} run={() => import("./link").then(k => k.sendCalc())} title="The largest stress, movement, safety factor or frequency, as values with units for a hand check in Datum Calc" /></S></G>
  </>;
};
export default ResultsGroups;
