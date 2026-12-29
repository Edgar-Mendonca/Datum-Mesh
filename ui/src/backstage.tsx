// File (backstage): home with examples and recent models, export, print, options, roadmap, updates.
import { For, Show, createSignal, createResource, onMount, JSX, lazy, Suspense } from "solid-js";
// Printing loads on demand (0.5.5: the startup budget).
const PrintPage = lazy(() => import("./print").then(m => ({ default: m.PrintPage })));
const PAPER_NAMES = ["A4", "A3", "A2", "Letter", "Legal", "Tabloid"];
// 0.11.12: the roadmap (with docs/site.json) too, freeing startup room for the job queue and Python.
const RoadmapPage = lazy(() => import("./roadmap").then(m => ({ default: m.RoadmapPage })));
import { Options, Out, Example, listen, invoke } from "./api";
import { backstage, setBackstage, call, out, setOut, model, opts, setOpts, toast, setThemeRaw, applyTheme, results } from "./store";
import { C } from "./cmds";
import * as D from "./dialogs";
import { Icon, Text, Pick, Check } from "./ui";
// File › New loads only when opened (0.5.3: it put the startup code over its budget).
// The Examples page and its pictures load when opened (0.11.4: the startup budget).
const ExamplesPage = lazy(() => import("./examplespage").then(m => ({ default: m.ExamplesPage })));
const NewStudy = lazy(() => import("./newstudy").then(m => ({ default: m.NewStudy })));

type Info = { current: string; latest: string | null; beta: boolean; available: boolean; notes: string; published: string; url: string | null; sums: string | null; size: number; page: string };
export const [update, setUpdate] = createSignal<Info | null>(null);
export const [checking, setChecking] = createSignal(false), [checkedAt, setCheckedAt] = createSignal("");
export const checkUpdate = async (quiet: boolean) => {
  setChecking(true);
  try { setUpdate(await invoke<Info>("check_update")); setCheckedAt(new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })); if (!quiet) toast(update()?.available ? `Version ${update()!.latest} is available.` : "You have the latest version.", true); }
  catch (e) { if (!quiet) toast(`Could not check for updates: ${e}`); }
  finally { setChecking(false); }
};
const GH = "https://github.com/Edgar-Mendonca/Datum-Mesh";
export const GitHubLinks = () => (
  <div class="ghlinks">
    <For each={[["", "GitHub", "The project and its code"], ["/releases", "Releases", "Every version and its change log"], ["/issues/new", "Report an issue", "Tell us about a bug or an idea"]]}>{([path, l, t]) =>
      <button class="btn" title={t} onClick={() => call("open_url", { url: GH + path })}><svg class="ic"><use href={path === "/issues/new" ? "#i-bug" : path ? "#i-tag" : "#i-github"} /></svg>{l}</button>}</For>
  </div>
);
const md = (s: string) => {
  const esc = (l: string) => l.replace(/[&<>]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]!).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>").replace(/`(.+?)`/g, "<code>$1</code>");
  let out = "", rows: string[] = [];
  const flush = () => {
    if (rows.length) out += `<table>${rows.map((r, i) => `<tr>${r.split("|").slice(1, -1).map(c => i ? `<td>${esc(c.trim())}</td>` : `<th>${esc(c.trim())}</th>`).join("")}</tr>`).join("")}</table>`;
    rows = [];
  };
  for (const raw of s.split("\n")) {
    const l = raw.trim();
    if (l.startsWith("|")) { if (!/^\|[\s|:-]+\|$/.test(l)) rows.push(l); continue; }
    flush();
    const e = esc(l), sub = /^\s{2,}- /.test(raw);
    out += l.startsWith("## ") ? `<h3>${e.slice(3)}</h3>` : l.startsWith("- ") ? `<li${sub ? ' class="sub"' : ""}>${e.slice(2)}</li>` : l ? `<p>${e}</p>` : "";
  }
  flush();
  return out;
};

/** A small drawing for each example tile. */
/** The blank models' pictures; the examples' own are in examplespage.tsx, loaded with that page (0.11.4: the startup budget). */
const BLANK_ART: Record<string, string> = {
    "blank-frame": "M20 50V22H80V50M20 22L50 10L80 22",
    "blank-stress": "M18 48V14H82V48z",
    "blank-space": "M30 48V22L50 12L70 22V48M30 22L50 32L70 22M50 32V58M30 48L50 58L70 48",
    "blank-solid": "M14 30H66L84 18H32zM14 30V50H66V30M66 50L84 38V18",
};
export const ExampleArt = (p: { id: string; pics?: Record<string, string> }) => {
  const s = { fill: "none", stroke: "var(--blue)", "stroke-width": 2, "stroke-linecap": "round" as const, "stroke-linejoin": "round" as const };
  return <svg viewBox="0 0 100 60" class="exart"><path d={p.pics?.[p.id] ?? BLANK_ART[p.id] ?? BLANK_ART["blank-frame"]} {...s} /></svg>;
};

const Home = () => {
  const [ex] = createResource(() => call<Example[]>("examples_list"));
  const [recent] = createResource(() => call<{ path: string; name: string; modified: string }[]>("recent"));
  return (
    <div class="home">
      <div>
        <h1>Good {new Date().getHours() < 12 ? "morning" : new Date().getHours() < 18 ? "afternoon" : "evening"}</h1>
        <button class="startnew" onClick={() => setBackstage("new")}><Icon n="new" size={28} /><span><b>Start a new study</b><small>Choose what you are analysing (a truss, a frame, a part, a 3D solid or heat) and what you want to know: the model is set up for it.</small></span></button>
        <h2>Or start from a blank model</h2>
        <div class="tiles blanks">
          {/* 0.10.3: four starting points; the 2D part offers stress or heat (the user). */}
          <For each={(ex() ?? []).filter(t => (t.group ?? "Blank") === "Blank")}>{t => <div class="tile blank" data-blank={t.id}><button class="tmain" onClick={() => C.newModel(t.id)}><div class="pic"><ExampleArt id={t.id} /></div><b>{t.name}</b><span>{t.what}</span></button>
            <Show when={t.id === "blank-stress"}><div class="tchoice"><button onClick={() => C.newModel(t.id)} title="Stresses and deflections: plane stress (change to plane strain or axisymmetric on Home)">Stress</button><button data-heat onClick={() => C.newModel(null, "heat")} title="Temperatures and heat flow: fins, walls, plates">Heat</button></div></Show></div>}</For>
        </div>
        <div class="tiles links">
          <button class="tile wide" onClick={() => setBackstage("examples")}><svg class="ic"><use href="#i-folder" /></svg><div><b>Examples</b><span>{(ex() ?? []).filter(t => t.group && t.group !== "Blank").length} worked examples, by kind: frames, 3D frames, parts, 3D solids and assemblies, nonlinear, dynamics.</span></div></button>
          <button class="tile wide" onClick={() => setBackstage("roadmap")}><svg class="ic"><use href="#i-roadmap" /></svg><div><b>Roadmap</b><span>What each release adds and what comes next; the planned features are already in the window, dimmed.</span></div></button>
        </div>
        <h2>Recent</h2>
        <Show when={(recent() ?? []).length} fallback={<p class="recentnone muted">Models you open or save appear here.</p>}>
          <div class="recentc"><For each={recent() ?? []}>{r => <button class="rcard" title={r.path} onClick={() => C.openPath(r.path)}><span class="rpic"><img src="logo.svg" alt="" /></span><span class="rname"><b>{r.name}</b><small>{r.path}</small></span><small class="rwhen">{r.modified}</small></button>}</For></div>
        </Show>
      </div>
      <UpdateCard />
    </div>
  );
};

/** File › Examples (0.10.0): the worked examples in folders (one per kind), each from simple to
 *  harder, a search across them all, and the verification benchmarks. */

const UpdateCard = () => {
  const [pct, setPct] = createSignal<number | null>(null);
  const [ver] = createResource(() => call<string>("version"));
  onMount(() => { listen("update-progress", (p: number) => setPct(p)); if (!update()) checkUpdate(true); });
  const install = async () => { const u = update(); if (!u?.url) return; setPct(0); await call("install_update", { url: u.url, sums: u.sums }); setPct(null); };
  return (
    <div class="card">
      <div class="brand"><img src="logo.svg" alt="" /><div><b>Datum Mesh</b><span class="muted">Version {ver()}{opts().beta ? " · beta channel" : ""}</span></div></div>
      <Show when={update()} fallback={<><span class="pill">{checking() ? "Checking for updates…" : "Not checked yet"}</span><button class="btn wide" disabled={checking()} onClick={() => checkUpdate(false)}>{checking() ? <><i class="spin" /> Checking…</> : "Check for updates"}</button><GitHubLinks /></>}>{u => <>
        <Show when={u().available} fallback={<span class="pill ok">You have the latest version</span>}><span class="pill warn">Version {u().latest}{u().beta ? " (beta)" : ""} is ready</span></Show>
        <Show when={u().available && u().url}><button class="btn pri wide" disabled={pct() !== null} onClick={install}>{pct() === null ? `Update now (${Math.round(u().size / 1048576)} MB)` : `Downloading… ${pct()}%`}</button></Show>
        <Show when={pct() !== null}><div class="prog"><i style={{ width: `${pct()}%` }} /></div></Show>
        <button class="btn wide" disabled={checking()} onClick={() => checkUpdate(false)}>{checking() ? <><i class="spin" /> Checking…</> : "Check again"}</button>
        <Show when={checkedAt() && !checking()}><span class="muted small">Checked at {checkedAt()}</span></Show>
        <GitHubLinks />
        <div class="notes"><h4>What's new{u().latest ? ` in ${u().latest}` : ""}</h4><div innerHTML={md(u().notes || "Release notes will appear here.")} /></div>
      </>}</Show>
    </div>
  );
};

const Export = () => (
  <div><h1>Export</h1>
    <div class="tiles">
      <button class="tile" onClick={() => setBackstage("print")}><div class="pic"><svg class="ic"><use href="#i-print" /></svg></div><b>Print or save as PDF</b><span>The model drawn to scale, with its materials, sections, supports and loads.</span></button>
      <button class="tile" disabled={!model()?.shapes.length} onClick={() => import("./sketch").then(k => k.exportDxf())}><div class="pic"><svg class="ic"><use href="#i-export" /></svg></div><b>Section as DXF</b><span>The part's outline and holes as an ASCII DXF in millimetres, for CAD.</span></button>
      <button class="tile" disabled={!results()} onClick={() => import("./link").then(k => { const t = k.plotTables(); if (t.length && t[0] !== "-") t[0].run?.(); else toast("Solve with a nonlinear step, a time history or natural frequencies first: those give curves and lists to plot."); })}><div class="pic"><svg class="ic"><use href="#i-csv" /></svg></div><b>Send to Datum Plot</b><span>A load–deflection curve, a time history or the natural frequencies, as a table for graphs.</span></button>
      <button class="tile" disabled={!results()} onClick={() => import("./link").then(k => k.sendCalc())}><div class="pic"><svg class="ic"><use href="#i-calc" /></svg></div><b>Send to Datum Calc</b><span>The largest stress, movement, safety factor or frequency, as values with units for a hand check.</span></button>
    </div>
  </div>
);

const Opt = (p: { l: string; hint?: string; children: JSX.Element }) => <div class="opt"><div><b>{p.l}</b>{p.hint && <small>{p.hint}</small>}</div><div class="ctl">{p.children}</div></div>;
const Sec = (p: { t: string; about: string; children: JSX.Element }) => <section class="osec"><h3>{p.t}</h3><p class="muted">{p.about}</p>{p.children}</section>;

const OptionsPage = () => {
  const [o, setO] = createSignal<Options>({ ...opts() });
  const save = async () => { const r = await call<Out>("set_options", { opts: o() }); if (r) { setOpts(o()); setOut(r); toast("Options saved.", true); } };
  const put = <K extends keyof Options>(k: K, v: Options[K]) => setO({ ...o(), [k]: v });
  return (
    <div class="options"><h1>Options</h1>
      <p class="muted">Settings for Datum Mesh on this computer. Defaults for new models apply when a model is created; the settings of an open model are in the Inspector when nothing is selected.</p>
      <Sec t="General" about="How the window looks.">
        <Opt l="Theme" hint="Auto follows the Windows light or dark setting."><Pick value={o().theme || "auto"} set={v => { put("theme", v); setThemeRaw(v); applyTheme(); }} options={[["auto", "Auto (follow Windows)"], ["light", "Light"], ["dark", "Dark"]]} /></Opt>
        <Opt l="Canvas" hint="The grid, snapping to it, and the rulers along the edges."><span class="inline"><Check label="Show the grid" value={o().grid} set={v => put("grid", v)} /><Check label="Snap to the grid" value={o().snap} set={v => put("snap", v)} /><Check label="Rulers" value={o().rulers} set={v => put("rulers", v)} /></span></Opt>
        <Opt l="Contour colours" hint="Blue (low) to red (high); viridis, which people with colour-blindness read as well as anyone; or cool to warm, for values either side of zero. Results › Colour Bands sets the number of bands."><Pick value={o().contours} set={v => put("contours", v as any)} options={[["rainbow", "Blue to red"], ["viridis", "Viridis (colour-blind safe)"], ["coolwarm", "Cool to warm"]]} /></Opt>
      </Sec>
      <Sec t="Start-up and saving" about="What happens when Datum Mesh starts, and how your work is protected.">
        <Opt l="When Datum Mesh starts" hint="Show the File page, or reopen the model you used last."><Pick value={o().openLast ? "last" : "home"} set={v => put("openLast", v === "last")} options={[["home", "Show the File page"], ["last", "Reopen the last model"]]} /></Opt>
        <Opt l="Recovery copy every" hint="A copy is kept while you work, so a crash or power cut loses little. 0 turns it off."><span class="inline"><input type="number" min="0" style={{ width: "70px" }} value={o().autosave} onChange={e => put("autosave", +e.currentTarget.value)} /> minutes</span></Opt>
      </Sec>
      <Sec t="New models" about="Defaults given to every new model. Each model keeps its own settings afterwards.">
        <Opt l="Units" hint="How values are shown and typed. Files always keep SI units."><Pick value={o().units} set={v => put("units", v as any)} options={[["SI", "SI: mm, kN, MPa, °C"], ["US", "US: in, kip, ksi, °F"]]} /></Opt>
      </Sec>
      <Sec t="Printing" about="Defaults for File › Print.">
        <Opt l="Paper" hint="Default paper for printouts."><span class="inline"><Pick value={o().paper || "A4"} set={v => put("paper", v)} options={PAPER_NAMES} /><Pick value={o().landscape === false ? "0" : "1"} set={v => put("landscape", v === "1")} options={[["1", "Landscape"], ["0", "Portrait"]]} /></span></Opt>
        <Opt l="Company" hint="Shown in the header of printouts."><Text value={o().company} set={v => put("company", v)} /></Opt>
      </Sec>
      <Sec t="Updates" about="Datum Mesh checks GitHub for new versions when it starts. Updates install from File › Updates.">
        <Opt l="Beta versions" hint="Get new features early. They may have bugs."><Check label="Get beta versions" value={o().beta} set={v => put("beta", v)} /></Opt>
      </Sec>
      <p class="osave"><button class="btn pri" onClick={save}>Save options</button><span class="muted">Datum Mesh keeps everything on this computer. Its only connection is the update check to GitHub.</span></p>
    </div>
  );
};

export const Backstage = () => (
  <div class="bs">
    <aside>
      <button class="back" onClick={() => out() && setBackstage(null)} title="Back">←</button>
      <For each={[["home", "home", "Home"], ["new", "new", "New"], ["examples", "folder", "Examples"], ["open", "open", "Open"], ["save", "save", "Save"], ["saveas", "save", "Save As"], ["export", "export", "Export"], ["print", "print", "Print"], ["roadmap", "roadmap", "Roadmap"]]}>{([k, i, l]) =>
        <button classList={{ on: backstage() === k }} onClick={() => {
          if (k === "open") C.open(); else if (k === "save") C.save(); else if (k === "saveas") C.save(true);
          else setBackstage(k);
        }}><Icon n={i} size={22} />{l}</button>}</For>
      <span class="grow" />
      <button classList={{ on: backstage() === "options" }} onClick={() => setBackstage("options")}><Icon n="opts" size={22} />Options</button>
      <button classList={{ on: backstage() === "about" }} onClick={() => setBackstage("about")}><Icon n="upd" size={22} />Updates</button>
    </aside>
    <section class="bsmain">
      <Show when={backstage() === "home"}><Home /></Show>
      <Show when={backstage() === "new"}><Suspense><NewStudy /></Suspense></Show>
      <Show when={backstage() === "examples"}><Suspense><ExamplesPage /></Suspense></Show>
      <Show when={backstage() === "export"}><Export /></Show>
      <Show when={backstage() === "options"}><OptionsPage /></Show>
      <Show when={backstage() === "print"}><Suspense><PrintPage /></Suspense></Show>
      <Show when={backstage() === "roadmap"}><Suspense><RoadmapPage /></Suspense></Show>
      <Show when={backstage() === "about"}><div class="about"><h1>Updates</h1><UpdateCard /><p><button class="btn" onClick={() => D.shortcuts()}>Keyboard shortcuts</button></p></div></Show>
    </section>
  </div>
);
