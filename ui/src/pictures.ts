// tools/example-pictures.sh (0.11.14, debug builds only): open and solve each worked example, then
// hand the script the part of the screen that shows its result. Loaded only when the shell says it
// is making pictures (`picture_plan`); never in a normal run.
import { invoke, Example } from "./api";
import { out, setOut, solving, results, setBackstage, closeDialog, dialogs } from "./store";
import { C } from "./cmds";
import { fit } from "./canvas";

const wait = (ms: number) => new Promise(ok => setTimeout(ok, ms));
const until = async (ok: () => boolean, ms: number) => { const t0 = Date.now(); while (!ok() && Date.now() - t0 < ms) await wait(250); return ok(); };

export const makePictures = async (ids: string[]) => {
  document.documentElement.classList.add("picmode");
  const list = await invoke<Example[]>("examples_list");
  for (const id of ids) {
    const ex = list.find(e => e.id === id); if (!ex) continue;
    const o = out(); if (o) setOut({ ...o, dirty: false });       // no "Save changes?" between examples
    while (dialogs().length) closeDialog();
    C.newModel(id);
    if (!(await until(() => out()?.m.name === ex.name && !solving(), 600e3))) { await invoke("picture_ready", { id, rect: null }); continue; }
    await wait(800);
    await C.solve();
    await until(() => !solving(), 900e3);
    setBackstage(null);
    while (dialogs().length) closeDialog();
    window.dispatchEvent(new Event("resize"));
    await wait(1200); fit(); await wait(1800);
    const el = document.querySelector(".center") as HTMLElement | null;
    if (!el || !results()) { await invoke("picture_ready", { id, rect: null }); continue; }
    // The middle of the view at 16:10 (most of it), in the window's pixels (the script adds where the window is).
    const r = el.getBoundingClientRect(), s = window.devicePixelRatio || 1;
    let w = r.width * 0.88, h = r.height * 0.88;               // inside the rulers and the fit's margin
    if (w / h > 1.6) w = h * 1.6; else h = w / 1.6;
    const x = r.left + (r.width - w) / 2, y = r.top + (r.height - h) / 2;
    await invoke("picture_ready", { id, rect: [Math.round(x * s), Math.round(y * s), Math.round(w * s), Math.round(h * s)] });
    while (!(await invoke<boolean>("picture_taken", { id }))) await wait(200);
  }
  await invoke("picture_ready", { id: "done", rect: null });
};
