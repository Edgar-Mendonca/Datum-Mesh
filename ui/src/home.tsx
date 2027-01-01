// File › Home (0.11.14, laid out as Home in Datum Plot and Datum Plan): New (the guided study, then
// the blank models with their pictures), Examples (chips by kind, headed groups, each card with a
// picture of its solved result) and Recent (name, folder and date). Loaded after startup; it
// replaces the separate Examples page (File › Examples now opens Home at its examples).
import { For, Show, createSignal, createResource, onMount, JSX } from "solid-js";
import { Example, invoke } from "./api";
import { call, setBackstage, backstage, toast } from "./store";
import type { Analysis } from "./api";
import { C } from "./cmds";
import { Icon } from "./ui";
import { UpdateCard } from "./backstage";

/** The blank models' pictures, drawn as Datum Plot draws its new tables: outline, shaded faces, supports and loads. */
const BLANKS: Record<string, () => JSX.Element> = {
  "blank-frame": () => <svg viewBox="0 0 100 60">
    <path d="M22 50V24L50 12L78 24V50" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" />
    <path d="M18 56l4-6 4 6zM74 56l4-6 4 6" fill="currentColor" fill-opacity=".25" stroke="currentColor" stroke-width="1" />
    <path d="M12 57H88" stroke="currentColor" stroke-width=".6" opacity=".5" />
    <path d="M22 6v12M36 0v12M50 -2v10M64 0v12M78 6v12" stroke="#E69F00" stroke-width="1" transform="translate(0 2)" />
    <path d="M20 17l2 3 2-3M34 11l2 3 2-3M48 7l2 3 2-3M62 11l2 3 2-3M76 17l2 3 2-3" fill="none" stroke="#E69F00" stroke-width="1" />
    <circle cx="22" cy="24" r="1.6" fill="currentColor" /><circle cx="78" cy="24" r="1.6" fill="currentColor" /><circle cx="50" cy="12" r="1.6" fill="currentColor" />
  </svg>,
  "blank-space": () => <svg viewBox="0 0 100 60">
    <path d="M26 22L50 12L78 20L54 31z" fill="currentColor" fill-opacity=".14" stroke="currentColor" stroke-width="1.2" />
    <path d="M26 22V48M50 12V38M78 20V46M54 31V57" fill="none" stroke="currentColor" stroke-width="1.6" />
    <path d="M26 35L54 44L78 33M26 35L50 25L78 33" fill="none" stroke="currentColor" stroke-width=".9" opacity=".7" />
    <path d="M26 48L54 57M26 48L50 38M50 38L78 46" fill="none" stroke="currentColor" stroke-width=".6" stroke-dasharray="2 2" opacity=".6" />
    <path d="M23 52l3-4 3 4zM51 60l3-3 3 3zM75 50l3-4 3 4z" fill="currentColor" fill-opacity=".25" stroke="currentColor" stroke-width=".8" />
  </svg>,
  "blank-stress": () => <svg viewBox="0 0 100 60">
    <path d="M24 12H84V48H24z" fill="currentColor" fill-opacity=".14" stroke="currentColor" stroke-width="1.6" />
    <circle cx="58" cy="30" r="8" fill="var(--panel, #fff)" stroke="currentColor" stroke-width="1.4" />
    <path d="M24 12L36 30L24 48M36 30H50M66 30H84M58 12V22M58 38V48M24 12L46 12L36 30M36 30L46 48" fill="none" stroke="currentColor" stroke-width=".5" opacity=".55" />
    <path d="M20 10V50M20 14l-4 4M20 22l-4 4M20 30l-4 4M20 38l-4 4M20 46l-4 4" fill="none" stroke="currentColor" stroke-width="1" />
    <path d="M86 30h10M92 26l4 4-4 4" fill="none" stroke="#E69F00" stroke-width="1.4" />
  </svg>,
  "blank-solid": () => <svg viewBox="0 0 100 60">
    <path d="M16 26L34 14H84L66 26z" fill="currentColor" fill-opacity=".22" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
    <path d="M16 26H66V50H16z" fill="currentColor" fill-opacity=".1" stroke="currentColor" stroke-width="1.4" />
    <path d="M66 26L84 14V38L66 50z" fill="currentColor" fill-opacity=".32" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
    <ellipse cx="50" cy="20" rx="8" ry="3.4" fill="var(--panel, #fff)" stroke="currentColor" stroke-width="1.2" />
    <path d="M16 38H66M34 14V26M41 26V50" fill="none" stroke="currentColor" stroke-width=".5" opacity=".5" />
  </svg>,
};

/** Each example's outline, drawn when its picture is missing (from the old Examples page). */
const LINES: Record<string, string> = {
  "m-bracket": "M14 44L30 52H86L70 44zM14 44V36L30 44M30 52V44H86M70 44V36H14M62 40a6 3 0 1 0 0.1 0",
  "m-shaft": "M12 22H44V42H12zM44 26H88V38H44M12 22a3 10 0 0 0 0 20M88 26a2 6 0 0 1 0 12",
  "m-tubecrush": "M30 14a20 5 0 1 0 40 0a20 5 0 1 0 -40 0M30 14v12l6 6-6 6v12M70 14v12l-6 6 6 6v12M30 50a20 5 0 0 0 40 0M50 2v8M46 6l4 4 4-4",
  "m-tuning": "M10 18V46M10 28H86V34H10M86 22c4 0 4 4 0 4M86 36c4 0 4 4 0 4",
  "m-tubehex": "M30 14a20 5 0 1 0 40 0a20 5 0 1 0-40 0M40 14a10 2 0 1 0 20 0a10 2 0 1 0-20 0M30 14v36M70 14v36M30 50a20 5 0 0 0 40 0M50 19v36M36 18v36M64 18v36",
  "m-heatsink": "M12 50H88V42H12zM18 42V12h6v30M34 42V12h6v30M50 42V12h6v30M66 42V12h6v30M80 42V12h6v30",
  portal: "M18 52V24L50 12L82 24V52M12 52h12M76 52h12",
  braced: "M14 54V10M50 54V10M86 54V10M14 32H86M14 10H86M14 54L50 32M8 54h12M44 54h12M80 54h12",
  quake: "M30 56V8M70 56V8M30 24H70M30 40H70M30 8H70M24 56h12M64 56h12M8 30q4-6 8 0t8 0",
  xbrace: "M30 56V8M70 56V8M30 32H70M30 8H70M30 56L70 32M70 56L30 32M30 32L70 8M70 32L30 8",
  building: "M20 54V14M50 58V18M80 54V14M20 14L50 18L80 14M20 28L50 32L80 28M20 41L50 45L80 41M20 14L40 8L70 6L80 14M40 8V48M70 6V46",
  slab: "M14 28L46 18L88 26L56 38zM18 29V54M46 19V40M84 27V50M56 38V58",
  lee: "M28 54V14H82M24 58L28 54L32 58zM82 14L86 18H78zM40 2V11M37 8L40 11L43 8",
  truss: "M10 46H90L74 30H26zM26 30V46M42 30V46M58 30V46M74 30V46M26 30L42 46M74 30L58 46M42 30H58",
  lug: "M30 54V30A20 20 0 0 1 70 30V54zM42 30a8 8 0 1 0 16 0a8 8 0 1 0 -16 0",
  bracket: "M24 8H38V40Q38 46 44 46H84V56H24z",
  flange: "M28 30a22 22 0 1 0 44 0a22 22 0 1 0 -44 0M42 30a8 8 0 1 0 16 0a8 8 0 1 0 -16 0M47 14a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M47 46a3 3 0 1 0 6 0a3 3 0 1 0 -6 0",
  fin: "M14 52H86V44H80V10H76V44H62V10H58V44H44V10H40V44H26V10H22V44H14z",
  fin3d: "M14 52H86V44H80V10H76V44H62V10H58V44H44V10H40V44H26V10H22V44H14zM86 52l8-8V36l-8 8M80 10l6-6h-4l-6 6",
  vessel: "M50 54V14M58 54V24A20 20 0 0 0 38 4V8A16 16 0 0 1 54 24V54zM44 54H66",
  vessel3d: "M50 54V14M58 54V24A20 20 0 0 0 38 4V8A16 16 0 0 1 54 24V54zM44 54H66M58 54q14 0 20-8M58 24q14 0 20-6",
  hotplate: "M14 18H86V44H14zM44 31a6 6 0 1 0 12 0a6 6 0 1 0 -12 0M8 14V48M92 22v4M92 30v4M92 38v4",
  busbar: "M8 24H92V40H8zM24 32a4 4 0 1 0 0.1 0M76 32a4 4 0 1 0 0.1 0M40 32h20M54 28l6 4-6 4",
  platform: "M18 22L50 10L82 22L50 34zM18 22V46M50 34V58M82 22V46M50 10V26M18 46L50 34",
  bend45: "M14 52A50 50 0 0 1 56 14M10 48l8 8M10 56l4 4M56 14v16M53 27l3 3 3-3",
  yield3d: "M14 18L22 12H86L78 18zM14 18H78V48H14zM78 48L86 42V12M38 33a8 8 0 1 0 16 0a8 8 0 1 0 -16 0",
  rubber: "M10 14V52M10 22H40Q70 22 78 46L70 50Q62 30 40 30H10M74 48v8M71 53l3 3l3-3",
  tube: "M20 14A38 38 0 0 1 58 52H40A20 20 0 0 0 20 32ZM26 38l4 4M32 30l3 5M38 26l2 5",
  rubberpipe: "M20 10A42 42 0 0 1 62 52H44A24 24 0 0 0 20 28ZM28 34l4 4M34 30l2 4",
  crushtube: "M20 8H80M20 56H80M38 8v8l-6 6 6 6-6 6 6 6v10M62 8v8l6 6-6 6 6 6-6 6v10M50 0v6",
  tubeplates: "M26 8H74V16H26zM26 48H74V56H26zM38 16V48M62 16V48M38 16a12 3 0 0 0 24 0",
  elbowheat: "M14 50V30A22 22 0 0 1 36 8H58M28 50V30A8 8 0 0 1 36 22H58M14 50h14M58 8v14M40 40c-2-3 2-5 0-8M48 44c-2-3 2-5 0-8",
  elbow: "M14 50V30A22 22 0 0 1 36 8H58M28 50V30A8 8 0 0 1 36 22H58M14 50h14M58 8v14M8 54h26",
  elbowhex: "M14 50V30A22 22 0 0 1 36 8H58M28 50V30A8 8 0 0 1 36 22H58M14 50h14M58 8v14M8 54h26M21 50V30M21 30A15 15 0 0 1 36 15H58",
  bracket3d: "M20 10L28 6V44Q28 48 34 48H82L74 52H26Q20 52 20 46zM28 44L36 40M82 48V56L74 60H26Q20 60 20 54V46",
};
const Line = (p: { id: string }) => <svg viewBox="0 0 100 60" class="exart"><path d={LINES[p.id] ?? LINES.portal} fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" /></svg>;

/** Pictures read once from beside the program (the shell's `example_picture`), kept as blob URLs. */
const pics = new Map<string, Promise<string | null>>();
const picture = (id: string) => {
  let p = pics.get(id);
  if (!p) { p = invoke<ArrayBuffer | number[]>("example_picture", { id }).then(b => b ? URL.createObjectURL(new Blob([b instanceof ArrayBuffer ? b : new Uint8Array(b)], { type: "image/webp" })) : null).catch(() => null); pics.set(id, p); }
  return p;
};
/** An example's solved result as the window draws it; its outline if the picture is missing or does not load. */
const ExPic = (p: { id: string }) => {
  const [src] = createResource(() => p.id, picture);
  const [bad, setBad] = createSignal(false);
  return <Show when={src() && !bad()} fallback={<Line id={p.id} />}><img class="spic" src={src()!} alt="" onError={() => setBad(true)} /></Show>;
};

/** The chips over the examples: one per heading of File › Examples, then heat and electricity across them. */
const SHORT: Record<string, string> = { "Frames and trusses": "Frames", "3D frames": "3D frames", "Plane parts and heat": "2D parts", "3D solids and assemblies": "3D solids", "Nonlinear: large deflection, yielding, rubber": "Nonlinear", "Dynamics": "Dynamics" };
const HEAT = new Set(["hotplate", "m-heatsink", "busbar"]), ELECTRIC = new Set(["busbar"]);
const kinds = (t: Example) => [t.group!, ...(t.analysis === "heat" || t.analysis === "solidheat" || HEAT.has(t.id) ? ["heat"] : []), ...(ELECTRIC.has(t.id) ? ["electric"] : [])];

const Tile = (p: { pic: JSX.Element; name: string; desc: string; run: () => void; id?: string }) =>
  <button class="tile" data-ex={p.id} onClick={p.run}><div class="pic">{p.pic}</div><b>{p.name}</b><span>{p.desc}</span></button>;

export const Home = () => {
  const [ex] = createResource(() => call<Example[]>("examples_list"));
  const [recent] = createResource(() => call<{ path: string; name: string; folder?: string; modified: string; missing?: boolean }[]>("recent"));
  const [chip, setChip] = createSignal("all");
  const [q, setQ] = createSignal("");
  const worked = () => (ex() ?? []).filter(t => t.group && t.group !== "Blank");
  const chips = () => {
    const out: [string, string][] = [["all", "All"]];
    for (const t of worked()) if (!out.some(c => c[0] === t.group)) out.push([t.group!, SHORT[t.group!] ?? t.group!.split(/[:,]/)[0]]);
    if (worked().some(t => kinds(t).includes("heat"))) out.push(["heat", "Heat"]);
    if (worked().some(t => kinds(t).includes("electric"))) out.push(["electric", "Electric"]);
    return out;
  };
  const shown = () => { const k = q().trim().toLowerCase(); return worked().filter(t => (chip() === "all" || kinds(t).includes(chip())) && (!k || `${t.name} ${t.what}`.toLowerCase().includes(k))); };
  const groups = () => [...new Set(shown().map(t => t.group!))];
  let exEl: HTMLHeadingElement | undefined;
  // File › Examples and Home › Examples ▾ › All examples open Home at its examples.
  onMount(() => { if (backstage() === "examples") setTimeout(() => exEl?.scrollIntoView({ block: "start" }), 60); });
  const blankChoice = (id: string) => id === "blank-stress" ? "heat" : id === "blank-solid" ? "solidheat" : null;
  return (
    <div class="home">
      <div>
        <h1>Good {new Date().getHours() < 12 ? "morning" : new Date().getHours() < 18 ? "afternoon" : "evening"}</h1>
        <h2>New</h2>
        <button class="startnew" onClick={() => setBackstage("new")}><Icon n="new" size={28} /><span><b>Start a new study</b><small>Choose what you are analysing (a truss, a frame, a part, a 3D solid or heat) and what you want to know: the model is set up for it.</small></span></button>
        <div class="tiles blanks">
          {/* 0.10.3: four starting points; the 2D part and the 3D solid offer stress or heat (0.11.14). */}
          <For each={(ex() ?? []).filter(t => (t.group ?? "Blank") === "Blank")}>{t => <div class="tile blank" data-blank={t.id}>
            <button class="tmain" onClick={() => C.newModel(t.id)}><div class="pic">{(BLANKS[t.id] ?? BLANKS["blank-frame"])()}</div><b>{t.name}</b><span>{t.what}</span></button>
            <Show when={blankChoice(t.id)}>{h => <div class="tchoice"><button onClick={() => C.newModel(t.id)} title={t.id === "blank-stress" ? "Stresses and deflections: plane stress (change to plane strain or axisymmetric on Home)" : "Stresses, deflections, vibration and fast events"}>Stress</button><button data-heat onClick={() => C.newModel(null, h() as Analysis)} title="Temperatures and heat flow">Heat</button></div>}</Show>
          </div>}</For>
        </div>
        <h2 class="exh" ref={exEl} id="examples">Examples <span class="muted small">{worked().length} worked examples, each ready to solve (F5); its notes say what it shows</span></h2>
        <div class="exbar">
          <div class="chips" role="tablist" aria-label="Kinds of example"><For each={chips()}>{([k, l]) => <button role="tab" data-chip={k} aria-selected={chip() === k} classList={{ on: chip() === k }} onClick={() => setChip(k)}>{l}</button>}</For></div>
          <span class="grow" />
          <label class="exsearch"><Icon n="search" /><input placeholder="Search the examples" value={q()} onInput={e => setQ(e.currentTarget.value)} /></label>
          <button class="btn sm" onClick={() => import("./dialogs").then(k => k.verification())} title="The benchmarks solved against known answers"><svg class="ic"><use href="#i-verify" /></svg>Verification</button>
        </div>
        <div class="examples">
          <For each={groups()} fallback={<p class="muted">No example matches.</p>}>{g => <>
            <h3 data-group={g}>{g}</h3>
            <div class="tiles"><For each={shown().filter(t => t.group === g)}>{t => <Tile id={t.id} pic={<ExPic id={t.id} />} name={t.name} desc={t.what} run={() => C.newModel(t.id)} />}</For></div>
          </>}</For>
        </div>
        <h2>Recent</h2>
        <table class="recent"><tbody>
          <For each={recent() ?? []} fallback={<tr><td class="muted recentnone">Models you open or save appear here.</td></tr>}>{r =>
            <tr class="f" classList={{ gone: !!r.missing }} title={r.missing ? `${r.path} is no longer there: it was moved or deleted` : r.path}
              onClick={() => r.missing ? toast(`${r.name} is no longer in ${r.folder || "its folder"}: it was moved or deleted.`) : C.openPath(r.path)}>
              <td><b>{r.name}</b><div class="p">{r.folder ?? r.path}</div></td><td class="p when">{r.missing ? "Not found" : r.modified}</td></tr>}</For>
        </tbody></table>
      </div>
      <UpdateCard />
    </div>
  );
};
