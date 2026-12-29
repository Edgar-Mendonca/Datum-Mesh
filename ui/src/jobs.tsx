// The job queue (0.11.12), a tab of the bottom panel, loaded when first opened. Analyses queued
// (the design as it is now, each load case or combination of it, other .dmesh files) run in the
// background while you keep working; the shell runs them, the engine's queue (core jobs.rs) keeps
// the rules. This only shows the queue and sends what is clicked.
import { For, Show, batch, createSignal } from "solid-js";
import { invoke, listen, fromWire, num } from "./api";
import { note, toast, model, active, setActiveRaw, loadOut, setResults, setStale, setTab, setModeOn, setMeshed, setMeshStale, view, setView, setSolvedFor, whichName } from "./store";
import { dur } from "./console";
import { fieldAfterSolve } from "./parts";
import { mapFields } from "./axes";
import { keepChanges } from "./dialogs";
import { fmt } from "./units";
import { Help } from "./help";

type Job = {
  id: number; name: string; source: { from: string; path?: string }; which: { on: string; id: number } | null;
  state: "queued" | "running" | "done" | "failed" | "cancelled"; progress?: number | null; stopping?: boolean; why?: string;
  seconds: number | null; brief: { largest_movement: number | null; imbalance: number | null; equations: number | null; warnings: number } | null;
};
const [q, setQ] = createSignal<{ jobs: Job[]; limit: number }>({ jobs: [], limit: 1 });
export { q as jobsQueue };
listen("jobs", setQ);
listen("job-done", (j: Job) => note(`Job “${j.name}”: ${j.state === "done" ? "done" : j.state === "failed" ? `failed. ${j.why}` : "cancelled"}${j.seconds != null ? ` after ${dur(j.seconds * 1000)}` : ""}`, j.state === "failed" ? "error" : "info"));
invoke("jobs_state").then(setQ, () => {});

const go = (cmd: string, args?: object) => invoke(cmd, args).then(setQ, e => toast(String(e)));
const WORD: Record<Job["state"], string> = { queued: "Waiting", running: "Running", done: "Done", failed: "Failed", cancelled: "Cancelled" };

/** Show a finished job's results, as a solve does; its model is opened first if it is not the open one. */
const openJob = async (j: Job) => {
  const show = async () => {
    const r0 = fromWire(await invoke("job_results", { id: j.id })), m = model()!;
    const r = r0.kind === "solid" || r0.kind === "solidheat" ? mapFields(r0) : r0;
    setSolvedFor(j.which ? whichName(m, j.which as never) : "");
    batch(() => {
      // The case or combination it solved is the one picked (found in the real app: it stayed as it was).
      setActiveRaw(j.which as never); setResults(r); setStale(false); setTab("results"); setModeOn(false);
      if (r.kind === "plane" || r.kind === "heat") { fieldAfterSolve(r.kind === "heat" ? "heat" : m.analysis); setMeshed(null); setMeshStale(false); }
      if (r.kind === "solid" || r.kind === "solidheat") { fieldAfterSolve(r.kind); import("./plane3").then(p => p.setPlane("3d")); }
      if (view() === "mesh") setView("model");
    });
    note(`Results of job “${j.name}” shown.`, "info", "action");
  };
  try {
    if (await invoke<boolean>("job_differs", { id: j.id })) keepChanges(() => loadOut("job_load", { id: j.id }).then(o => o && show()));
    else await show();
  } catch (e) { toast(String(e)); }
};

const where = (j: Job) => j.source.from === "file" ? j.source.path ?? "" : j.source.from === "variant" ? "the design, one case or combination" : "the design as queued";
const result = (j: Job) => {
  const b = j.brief; if (!b) return j.why ?? "";
  return [b.largest_movement != null ? `largest node movement ${fmt("len", b.largest_movement)}` : "", b.equations != null ? `${b.equations.toLocaleString()} equations` : "", b.warnings ? `${b.warnings} ${b.warnings === 1 ? "warning" : "warnings"}` : ""].filter(Boolean).join(" · ");
};

export const JobsPanel = () => {
  const m = () => model();
  return <div class="jobs">
    <div class="jbar">
      <button class="btn sm pri" data-job="design" disabled={!m()} onClick={() => go("jobs_add", { which: active() })} title="Queue the model as it is now; later edits do not change the job">Queue This Design</button>
      <Show when={(m()?.combos?.length ?? 0) > 0}><button class="btn sm" data-job="combos" onClick={() => go("jobs_add", { each: "combo" })}>Each Combination</button></Show>
      <Show when={(m()?.cases?.length ?? 0) > 1}><button class="btn sm" data-job="cases" onClick={() => go("jobs_add", { each: "case" })}>Each Load Case</button></Show>
      <button class="btn sm" data-job="files" onClick={() => go("jobs_add_files")} title="Queue saved models (.dmesh files)">Add Files…</button>
      <label class="jat">At once <select value={q().limit} onChange={e => go("jobs_limit", { n: +e.currentTarget.value })}><For each={[1, 2, 3, 4]}>{n => <option value={n} selected={q().limit === n}>{n}</option>}</For></select></label>
      <button class="btn sm" disabled={!q().jobs.some(j => ["done", "failed", "cancelled"].includes(j.state))} onClick={() => go("jobs_remove", {})}>Clear Finished</button>
      <Help k="jobs" />
    </div>
    <Show when={q().jobs.length} fallback={<p class="muted cempty">No jobs yet. Queue the design as it is now, each of its combinations, or saved models: they run one after another (or a few at once) while you keep working, and each finished job's results open here.</p>}>
      <table class="tbl jtbl"><thead><tr><th>#</th><th>Job</th><th>State</th><th class="r">Time</th><th>Result</th><th /></tr></thead><tbody>
        <For each={q().jobs}>{j => <tr data-state={j.state} data-id={j.id}>
          <td>{j.id}</td>
          <td title={where(j)}><b>{j.name}</b><br /><span class="muted small">{where(j)}</span></td>
          <td><span class={`badge ${j.state === "done" ? "q0" : j.state === "failed" ? "q3" : j.state === "running" ? "q1" : "q2"}`}>{WORD[j.state]}{j.stopping ? " (stopping)" : ""}</span>
            <Show when={j.state === "running"}><span class="cbar sm"><i style={{ width: `${Math.min(100, (j.progress ?? 0) * 100)}%` }} /></span>{j.progress != null ? ` ${num(j.progress * 100, 3)} %` : ""}</Show></td>
          <td class="r mono">{j.seconds != null ? dur(j.seconds * 1000) : ""}</td>
          <td class="small" classList={{ bad: j.state === "failed" }} style={{ "white-space": "normal" }}>{result(j)}</td>
          <td class="jact">
            <Show when={j.state === "queued"}><button class="btn sm" title="Sooner" onClick={() => go("jobs_move", { id: j.id, by: -1 })}>↑</button><button class="btn sm" title="Later" onClick={() => go("jobs_move", { id: j.id, by: 1 })}>↓</button></Show>
            <Show when={j.state === "done"}><button class="btn sm pri" data-open onClick={() => openJob(j)}>Open Results</button></Show>
            <Show when={j.state === "queued" || j.state === "running"}><button class="btn sm" data-cancel disabled={j.stopping} onClick={() => go("jobs_cancel", { id: j.id })}>Cancel</button></Show>
            <Show when={j.state !== "running"}><button class="btn sm" data-remove title="Take it off the list" onClick={() => go("jobs_remove", { id: j.id })}>×</button></Show>
          </td></tr>}</For>
      </tbody></table>
    </Show>
  </div>;
};
