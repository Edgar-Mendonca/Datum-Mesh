// The tree's Results tab (0.9.1; a tree from 0.10.2, the approved mock-ups): what was solved at its
// head, then each result with its largest value (click one to show it in the view), the checks
// (the balance, the smallest safety factor), and the ways into the tables, graphs and report.
// Nothing here calculates: the values are the engine's, only picked out for the rows.
// 0.10.21: where each result is largest and smallest, the moments solved (increments or times, to go
// to any of them), the modes, the load cases, and a menu on each result (show, colours, graph, export).
import { For, Show, JSX } from "solid-js";
import { Model, num, isFrame, isBuckle, Results } from "./api";
import { results, stale, show, setShow, setView, solidRes, partRes, solvedFor, frameRes, spaceRes, rawResults, modes, modeSel, setModeSel, modeOn, setModeOn, openMenu, active, setActive, Item } from "./store";
import { toD } from "./axes";
import { fieldsFor, curField, allShown, shownSet, flowWord } from "./parts";
import { fmt, Q } from "./units";
import { dur } from "./console";
import { Q3S, q3, setQ3, vals, Q3 } from "./space3";

const Ic = (p: { n: string }) => <svg class="tic"><use href={`#i-${p.n}`} /></svg>;
/** A branch of the results tree, open. */
const Br = (p: { t: string; icon: string; n?: number; children: JSX.Element }) =>
  <details class="tgrp" open><summary><Ic n={p.icon} /><span class="tt">{p.t}</span><Show when={p.n !== undefined}><span class="pill">{p.n}</span></Show></summary><div class="tlist">{p.children}</div></details>;
/** A result row: its name, its largest value; on when it is the one shown. */
const Row = (p: { icon: string; label: string; value?: string; on?: boolean; title?: string; run?: (e: MouseEvent) => void; cls?: string; menu?: () => Item[] }) =>
  <button class={`ti ${p.cls ?? ""}`} classList={{ on: !!p.on }} title={p.title} onClick={e => p.run?.(e)} onContextMenu={e => { if (p.menu) { e.preventDefault(); openMenu(e, p.menu()); } }}><Ic n={p.icon} /><span>{p.label}</span><Show when={p.value}><small>{p.value}</small></Show></button>;

type Frames = { what: "load" | "time"; at: number[] };
/** At most 24 rows of moments: every one up to 24, else evenly spaced, always with the last. */
const momentsOf = (r: Results | null): { k: number; n: number; at: number; what: "load" | "time" }[] => {
  const f = (r as { frames?: Frames } | null)?.frames; if (!f || f.at.length < 2) return [];
  const n = f.at.length, step = Math.max(1, Math.ceil(n / 24)), ks = [...new Set([...Array.from({ length: Math.ceil(n / step) }, (_, i) => i * step), n - 1])].filter(k => k < n);
  return ks.map(k => ({ k, n, at: f.at[k], what: f.what }));
};
/** Go to a moment: the player stands there, paused (the legend says which; Result Tools › Animate moves on). */
const goTo = (k: number, n: number) => { setModeOn(false); import("./player").then(p => { p.setPlaying(false); p.setPos(k / (n - 1)); }); };
/** Where a result is largest and smallest: the node and its place, as drawn. */
const extremes = (key: string) => {
  const pr = partRes(), sr = solidRes();
  const f = ((sr ?? pr)?.fields as { key: string; v: number[] }[] | undefined)?.find(x => x.key === key);
  const nodes: number[][] | undefined = sr ? (sr.surface?.nodes as number[][]) : (pr?.mesh.nodes as number[][] | undefined);
  if (!f || !nodes || f.v.length !== nodes.length) return null;
  let a = 0, b = 0; f.v.forEach((v, i) => { if (v > f.v[a]) a = i; if (v < f.v[b]) b = i; });
  const at = (i: number) => { const p = nodes[i], q = p.length === 3 ? toD(p as [number, number, number]) : p; return `(${q.map(c => fmt("coord", c).split(" ")[0]).join(", ")})`; };
  return { max: f.v[a], maxAt: at(a), min: f.v[b], minAt: at(b) };
};

const big = (v: number[]) => v.reduce((a, x) => (Math.abs(x) > Math.abs(a) ? x : a), 0);

/** A result's menu in the tree. */
const fieldMenu = (key: string): Item[] => [
  { label: "Show", run: () => setShow({ ...show(), field: key }) },
  { label: "Colour Bands…", run: () => { setShow({ ...show(), field: key }); import("./bands").then(k => k.bandsDialog()); } },
  ...(solidRes()?.volume || partRes() ? [{ label: "Graph Along a Path…", run: () => { setShow({ ...show(), field: key }); import("./graphs").then(k => k.lineDialog()); } }] : []),
  { label: "Display Groups…", run: () => import("./groups").then(k => k.groupsDialog()) },
  { label: "Export", sub: [{ label: "Results as CSV", run: () => import("./export").then(k => k.exportFile("csv")) }, { label: "Results as VTU", run: () => import("./export").then(k => k.exportFile("vtu")) }, { label: "Picture of the View (PNG)", run: () => { setShow({ ...show(), field: key }); import("./export").then(k => k.exportPicture()); } }] },
  { label: "Tables", run: () => setView("results") },
];

export const ResultsInsp = (p: { m: Model }) => {
  const r = () => results()!;
  const fields = () => {
    const pr = partRes(), sr = solidRes(), a = pr?.kind === "heat" ? "heat" : sr ? sr.kind : p.m.analysis;
    const list = (sr?.fields ?? pr?.fields ?? []) as { key: string; min: number; max: number }[];
    return fieldsFor(a).map(d => ({ d, f: list.find(x => x.key === d.key) })).filter(x => x.f && x.d.key !== "sf");
  };
  const imb = () => (r() as { imbalance: number }).imbalance || 0;
  const bad = () => imb() > 1e-6;
  /** 0.10.22: a balance that was not checked (an explicit crush) says so instead of 0 %. */
  const unchecked = () => (r() as { unchecked?: string }).unchecked;
  const heat = () => r().kind === "heat" || r().kind === "solidheat";
  const sf = () => { const f = ((solidRes()?.fields ?? partRes()?.fields ?? []) as { key: string; v: number[] }[]).find(x => x.key === "sf"); const pos = f?.v.filter(v => v > 0) ?? []; return pos.length ? Math.min(...pos) : null; };
  // A 2D frame: its diagrams, deflection, reactions and utilisation, each with its largest value.
  const frameRows = () => {
    const fr = frameRes(); if (!fr) return [];
    const all = (k: "m" | "v" | "n") => fr.members.flatMap(x => x[k]);
    const d = Math.max(0, ...fr.members.flatMap(x => x.d.map(q => Math.hypot(q[0], q[1]))));
    return [
      { icon: "dmoment", label: "Bending moment", q: "moment" as Q, v: big(all("m")), on: () => show().diagram === "m", run: () => setShow({ ...show(), diagram: "m" }) },
      { icon: "dshear", label: "Shear force", q: "force" as Q, v: big(all("v")), on: () => show().diagram === "v", run: () => setShow({ ...show(), diagram: "v" }) },
      { icon: "daxial", label: "Axial force", q: "force" as Q, v: big(all("n")), on: () => show().diagram === "n", run: () => setShow({ ...show(), diagram: "n" }) },
      { icon: "deform", label: "Deflection", q: "len" as Q, v: d, on: () => show().deformed, run: () => setShow({ ...show(), deformed: !show().deformed }) },
      { icon: "reactions", label: "Reactions", q: "force" as Q, v: big(fr.reactions.flatMap(x => [x.fx, x.fy])), on: () => show().reactions, run: () => setShow({ ...show(), reactions: !show().reactions }) },
      { icon: "util", label: "Utilisation", q: "ratio" as Q, v: Math.max(0, ...fr.members.map(x => x.util)), on: () => show().util, run: () => setShow({ ...show(), util: !show().util }) },
    ];
  };
  // A 3D frame: what the members can be coloured by, each with its largest value.
  const spaceRows = () => {
    const sr = spaceRes(); if (!sr) return [];
    return Q3S.filter(([k]) => k !== "none").map(([k, l, q]) => ({ k, l, q, v: big(sr.members.flatMap(x => vals(x, k as Q3))) }));
  };
  return <div class="rinsp rtree">
    <div class="troot rhead" title="What was solved"><Ic n="solve" /><b title={`${r().stats.equations.toLocaleString()} equations · ${dur(r().stats.ms)}`}>{p.m.name} · {stale() ? "out of date" : "solved"}</b></div>
    <Show when={stale()}><p class="stalebar small">The model changed since this solve: Solve (F5) again for results that match it.</p></Show>
    <Show when={solvedFor()}><p class="small muted rcase">{solvedFor()}</p></Show>
    <Show when={frameRows().length}>
      <Br t="Members" icon="frame" n={p.m.members.length}><For each={frameRows()}>{x =>
        <Row icon={x.icon} label={x.label} value={x.q === "ratio" ? `${num(x.v * 100, 3)} %` : fmt(x.q, x.v, 3)} on={x.on()} run={x.run} title={`Show the ${x.label.toLowerCase()}`} />}</For></Br>
    </Show>
    <Show when={spaceRows().length}>
      <Br t="Members" icon="frame" n={p.m.members.length}><For each={spaceRows()}>{x =>
        <Row icon={x.k === "util" ? "util" : x.k === "d" ? "deform" : x.k === "n" ? "daxial" : x.k.startsWith("v") ? "dshear" : "dmoment"} label={x.l.split(" (")[0]} value={x.k === "util" ? `${num(x.v * 100, 3)} %` : fmt(x.q, x.v, 3)} on={q3() === x.k} run={() => setQ3(x.k)} title={`Colour the members by ${x.l.toLowerCase()}`} />}</For></Br>
    </Show>
    <Show when={fields().length}>
      <Br t={heat() ? (flowWord(r()) === "Heat" ? "Temperatures and flux" : "Electric fields") : isFrame(p.m.analysis) ? "Results" : "Contours"} icon="contour" n={fields().length}><For each={fields()}>{x => <>
        <Row icon="contour" label={x.d.name} value={fmt(x.d.q, Math.abs(x.f!.max) >= Math.abs(x.f!.min) ? x.f!.max : x.f!.min, 3)} on={curField().key === x.d.key} run={() => setShow({ ...show(), field: x.d.key })} title={`Show ${x.d.name}: from ${fmt(x.d.q, x.f!.min, 3)} to ${fmt(x.d.q, x.f!.max, 3)}. Right-click for more.`} menu={() => fieldMenu(x.d.key)} />
        <Show when={curField().key === x.d.key && extremes(x.d.key)}>{e => <p class="rwhere small"><span>max {fmt(x.d.q, e().max, 4)} at {e().maxAt}</span><span>min {fmt(x.d.q, e().min, 4)} at {e().minAt}</span></p>}</Show></>}</For></Br>
    </Show>
    <Show when={momentsOf(rawResults()).length}>
      <Br t={momentsOf(rawResults())[0].what === "time" ? "Times" : "Increments"} icon="play" n={(rawResults() as unknown as { frames: Frames }).frames.at.length}><For each={momentsOf(rawResults())}>{x =>
        <Row icon="play" label={x.what === "time" ? `t = ${fmt("time", x.at, 4)}` : `${x.k === x.n - 1 ? "Last" : `Increment ${x.k}`} · load factor ${num(x.at, 3)}`} run={() => goTo(x.k, x.n)} title="Go to this moment: the view stands there, paused (Result Tools › Animate plays on)" />}</For></Br>
    </Show>
    <Show when={modes()}>{md => <Br t={isBuckle(md()) ? "Buckling" : "Natural frequencies"} icon={isBuckle(md()) ? "buckle" : "modes"} n={md().modes.length}><For each={md().modes}>{(x, i) =>
      <Row icon={isBuckle(md()) ? "buckle" : "modes"} label={`Mode ${i() + 1}`} value={"lambda" in x ? `λ ${num(x.lambda, 4)}` : `${num(x.f, 4)} Hz`} on={modeOn() && modeSel() === i()} run={() => { setModeSel(i()); setModeOn(true); setView("model"); }} title="Show this mode on the drawing" />}</For></Br>}</Show>
    <Show when={p.m.cases?.length}>
      <Br t="Load cases" icon="list" n={(p.m.cases?.length ?? 0) + (p.m.combos?.length ?? 0)}>
        <For each={[...(p.m.cases ?? []).map(c => ({ on: "case" as const, id: c.id, name: c.name })), ...(p.m.combos ?? []).map(c => ({ on: "combo" as const, id: c.id, name: c.name }))]}>{c =>
          <Row icon={c.on === "case" ? "list" : "copy"} label={c.name} on={active()?.on === c.on && active()?.id === c.id} run={() => { setActive({ on: c.on, id: c.id }); import("./cmds").then(k => k.C.solve()); }} title={`Solve and show ${c.name}`} />}</For></Br>
    </Show>
    <Show when={p.m.display_groups?.length}>
      <Br t="Display groups" icon="view" n={p.m.display_groups!.length}>
        <Row icon="view" label="Everything" on={allShown()} run={() => import("./groups").then(k => k.useGroup(null))} title="Show every piece" />
        <For each={p.m.display_groups!}>{g => <Row icon="view" label={g.name} on={shownSet().name === g.name} run={() => import("./groups").then(k => k.useGroup(g))} title="Show this group" />}</For></Br>
    </Show>
    <Br t="Checks" icon="check">
      <Show when={!unchecked()} fallback={<Row icon="info" label="Equilibrium · not checked" title={unchecked()} />}>
      <Row icon={bad() ? "info" : "check"} cls={bad() ? "badline" : "okline"} label={heat() ? flowWord(r()) + (bad() ? " does not balance" : " balance") : bad() ? "Equilibrium · out of balance" : "Equilibrium · balanced"} value={imb() < 5e-4 ? "0.0 %" : `${num(imb() * 100, 2)} %`} title="The reactions against the loads (heat in against heat out): see Tables and equilibrium" run={() => setView("results")} /></Show>
      <Show when={(r() as { time?: { energy: number; steps: number; dt: number } }).time}>{t => <Row icon="heat" label="Heat stored since the start" value={`${num(t().energy / 1e3, 4)} kJ`} title={`Heat in time: ${t().steps} time steps of ${fmt("time", t().dt)}; the flows in Tables are over the last one, with the heat going into storage`} />}</Show>
      <Show when={sf() !== null}><Row icon="verify" cls={sf()! < 1 ? "badline" : ""} label={`Safety factor against yield${sf()! < 1 ? " · it yields" : ""}`} value={num(sf()!, 3)} /></Show>
    </Br>
    <Br t="Graphs and tables" icon="curve">
      <Row icon="table" label="Tables and equilibrium" run={() => setView("results")} />
      <Show when={solidRes()?.volume || partRes()}><Row icon="curve" label="Graph along a path" run={() => import("./graphs").then(k => k.lineDialog())} /></Show>
      <Show when={momentsOf(rawResults()).length}><Row icon="curve" label="Graph at a point, through the solve" run={() => import("./graphs").then(k => k.pointDialog())} /></Show>
      <Show when={modes()?.modes.length}><Row icon="curve" label={modes() && isBuckle(modes()!) ? "Graph the load factors" : "Graph the frequencies"} run={() => import("./graphs").then(k => k.freqDialog())} /></Show>
      <Show when={(solidRes() as { history?: unknown } | null)?.history}><Row icon="curve" label="Movement and energy in time" run={() => import("./graphs").then(k => k.timeDialog())} /></Show>
      <Row icon="export" label="Export the results" run={e => import("./export").then(k => openMenu(e, k.exportItems()))} title="CSV or VTU, written by the engine, or a picture of the view" />
      <Row icon="doc" label="Report" run={() => setView("report")} />
    </Br>
  </div>;
};
