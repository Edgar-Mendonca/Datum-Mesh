// File › Examples (0.11.4: moved out of the startup code): the worked examples by folder, with a search, and their pictures.
import { For, createSignal, createResource } from "solid-js";
import { Example } from "./api";
import { call } from "./store";
import { C } from "./cmds";
import { Icon } from "./ui";
import { ExampleArt } from "./backstage";

const PICS: Record<string, string> = {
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
    vessel: "M50 54V14M58 54V24A20 20 0 0 0 38 4V8A16 16 0 0 1 54 24V54zM44 54H66",
    hotplate: "M14 18H86V44H14zM44 31a6 6 0 1 0 12 0a6 6 0 1 0 -12 0M8 14V48M92 22v4M92 30v4M92 38v4",
    platform: "M18 22L50 10L82 22L50 34zM18 22V46M50 34V58M82 22V46M50 10V26M18 46L50 34",
    yield3d: "M14 18L22 12H86L78 18zM14 18H78V48H14zM78 48L86 42V12M38 33a8 8 0 1 0 16 0a8 8 0 1 0 -16 0",
    rubber: "M10 14V52M10 22H40Q70 22 78 46L70 50Q62 30 40 30H10M74 48v8M71 53l3 3l3-3",
    elbowheat: "M14 50V30A22 22 0 0 1 36 8H58M28 50V30A8 8 0 0 1 36 22H58M14 50h14M58 8v14M40 40c-2-3 2-5 0-8M48 44c-2-3 2-5 0-8",
    elbow: "M14 50V30A22 22 0 0 1 36 8H58M28 50V30A8 8 0 0 1 36 22H58M14 50h14M58 8v14M8 54h26",
    elbowhex: "M14 50V30A22 22 0 0 1 36 8H58M28 50V30A8 8 0 0 1 36 22H58M14 50h14M58 8v14M8 54h26M21 50V30M21 30A15 15 0 0 1 36 15H58",
    bracket3d: "M20 10L28 6V44Q28 48 34 48H82L74 52H26Q20 52 20 46zM28 44L36 40M82 48V56L74 60H26Q20 60 20 54V46",
};

const [exFolder, setExFolder] = createSignal<string | null>(null);
export const ExamplesPage = () => {
  const [ex] = createResource(() => call<Example[]>("examples_list"));
  const [q, setQ] = createSignal("");
  const groups = () => { const out: [string, Example[]][] = []; for (const t of ex() ?? []) { const g = t.group ?? "Blank"; if (g === "Blank") continue; let e = out.find(x => x[0] === g); if (!e) { e = [g, []]; out.push(e); } e[1].push(t); } return out; };
  const folder = () => exFolder() ?? groups()[0]?.[0] ?? "";
  const shown = () => { const k = q().trim().toLowerCase(); return k ? groups().flatMap(g => g[1]).filter(t => `${t.name} ${t.what}`.toLowerCase().includes(k)) : groups().find(g => g[0] === folder())?.[1] ?? []; };
  return (
    <div class="home exhome">
      <h1>Examples</h1>
      <p class="muted">Each opens as a new model, ready to solve (F5); its notes (the model's settings, from its name at the top of the tree) say what it shows and what to look at.</p>
      <div class="exgrid">
        <nav class="exfolders" aria-label="Example folders">
          <For each={groups()}>{([g, list]) => <button classList={{ on: !q() && g === folder() }} data-group={g} onClick={() => { setQ(""); setExFolder(g); }}><Icon n="folder" /><span>{g}</span><small>{list.length}</small></button>}</For>
          <button onClick={() => import("./dialogs").then(k => k.verification())}><Icon n="verify" /><span>Verification (benchmarks)</span><small>✓</small></button>
        </nav>
        <div>
          <div class="exhead"><b>{q() ? `Found: ${shown().length}` : folder()}</b><span class="muted">{q() ? "" : ` · ${shown().length} examples, from simple to harder`}</span><span class="grow" />
            <label class="exsearch"><Icon n="search" /><input placeholder="Search every example" value={q()} onInput={e => setQ(e.currentTarget.value)} /></label></div>
          <div class="tiles"><For each={shown()}>{t => <button class="tile" onClick={() => C.newModel(t.id)}><div class="pic"><ExampleArt id={t.id} pics={PICS} /></div><b>{t.name}</b><span>{t.what}</span></button>}</For></div>
        </div>
      </div>
    </div>
  );
};
