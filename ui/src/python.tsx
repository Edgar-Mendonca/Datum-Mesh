// The Python panel (0.11.12), a tab of the bottom panel, loaded when first opened: a script run
// with your own Python 3 (never shipped with the program), the datum_mesh package on its path
// and the open model handed over as a file. The script drives the engine through the command
// line; the window only sends the script and shows what it prints.
import { For, Show, createSignal, onMount } from "solid-js";
import { invoke, listen } from "./api";
import { note } from "./store";
import { dur } from "./console";
import { Help } from "./help";

type Info = { python: string | null; version: string | null; package: string | null; cli: string | null };
const START = `# Your own Python drives Datum Mesh here (Ctrl+Enter runs). Examples: the list above.
import datum_mesh as dm

with dm.Session() as s:
    s.open_current()          # the model open in the window (it is not changed)
    r = s.solve()
    print("Out of balance:", r["imbalance"])
    print("Largest movement:", r.get("largest_movement_m"), "m")
`;
const keep = (k: string, v?: string) => { try { if (v === undefined) return localStorage.getItem(k); localStorage.setItem(k, v); } catch { /* private window */ } return null; };
const [info, setInfo] = createSignal<Info | null>(null);
const [code, setCode] = createSignal(keep("dm.py") ?? START);
const [lines, setLines] = createSignal<{ text: string; err?: boolean; end?: boolean }[]>([]);
const [busy, setBusy] = createSignal(false);
const [examples, setExamples] = createSignal<[string, string][]>([]);
listen("python", (l: { text: string; err: boolean }) => setLines(v => [...v.slice(-1999), l]));

const run = async () => {
  if (busy()) return;
  keep("dm.py", code()); setBusy(true); setLines([]);
  try {
    const r = await invoke<{ code: number | null; seconds: number; stopped: boolean }>("python_run", { code: code() });
    const t = r.stopped ? "Stopped at your request" : r.code === 0 ? "Finished" : `Ended with exit code ${r.code ?? "none"}`;
    setLines(v => [...v, { text: `${t} after ${dur(r.seconds * 1000)}.`, end: true, err: !r.stopped && r.code !== 0 }]);
    note(`Python script: ${t.toLowerCase()} after ${dur(r.seconds * 1000)}`, r.code === 0 || r.stopped ? "info" : "warn");
  } catch (e) { setLines(v => [...v, { text: String(e), err: true, end: true }]); }
  finally { setBusy(false); }
};

export const PythonPanel = () => {
  onMount(() => { invoke<Info>("python_info").then(setInfo, () => setInfo({ python: null, version: null, package: null, cli: null })); invoke<[string, string][]>("python_examples").then(setExamples, () => {}); });
  return <div class="py">
    <div class="jbar">
      <span class="pyinfo" data-python={info()?.python ? "found" : info() ? "none" : "looking"}>{!info() ? "Looking for Python…" : info()!.python ? `${info()!.version} (${info()!.python})` : "No Python 3 found on this computer"}</span>
      <select title="Load an example script" onChange={e => { const x = examples().find(v => v[0] === e.currentTarget.value); if (x) setCode(x[1]); e.currentTarget.value = ""; }}>
        <option value="">Examples…</option><For each={examples()}>{x => <option value={x[0]}>{x[0]}</option>}</For></select>
      <button class="btn sm pri" data-run disabled={busy() || !info()?.python} onClick={run} title="Run the script (Ctrl+Enter)">Run</button>
      <Show when={busy()}><button class="btn sm" data-stop onClick={() => invoke("python_stop")}>Stop</button></Show>
      <button class="btn sm" onClick={() => setLines([])}>Clear</button>
      <Help k="python" />
    </div>
    <Show when={info() && !info()!.python}><p class="muted cempty" data-nopython>Datum Mesh runs scripts with your own Python and ships none, and no Python 3 was found here (the py launcher, python3 or python on the path, or the DATUM_PYTHON setting). Install Python 3 from python.org and open this panel again. The datum_mesh package needs nothing else{info()!.package ? `; it is in ${info()!.package}` : ""}.</p></Show>
    <div class="pygrid">
      <textarea class="pyed mono" spellcheck={false} value={code()} onInput={e => setCode(e.currentTarget.value)} onKeyDown={e => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); run(); } else if (e.key === "Tab") { e.preventDefault(); const t = e.currentTarget, a = t.selectionStart; t.setRangeText("    ", a, t.selectionEnd, "end"); setCode(t.value); } }} aria-label="Python script" />
      <pre class="pyout" aria-live="polite"><Show when={lines().length} fallback={<span class="muted">What the script prints shows here.</span>}><For each={lines()}>{l => <div classList={{ err: !!l.err, end: !!l.end }}>{l.text}</div>}</For></Show></pre>
    </div>
  </div>;
};
