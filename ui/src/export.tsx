// Results › Export (0.10.21), loaded when first used. CSV and VTU files are written by the engine
// from the last results solved (the shell's `export_results`); the window only asks for them. A PNG
// is the view as drawn, with the result's name, its colour bar and its range under it.
import { call, toast, model, stale, partRes, solidRes, opts, Item } from "./store";
import { curField, palette, rangeOf, shownVals, solidMask } from "./parts";
import { unit, toU } from "./units";
import { num } from "./api";

export const exportFile = async (format: "csv" | "vtu") => {
  const p = await call<string | null>("export_results", { format });
  if (p) toast(`Saved the results${stale() ? " (solved before the last change)" : ""} to ${p}.`, true);
};

/** The view as a picture, with a strip under it: the result, its colours and its range. */
export const exportPicture = async () => {
  const gl = document.querySelector<HTMLCanvasElement>(".view3d canvas"), flat = document.querySelector<HTMLCanvasElement>("canvas.contours.on");
  const src = gl && gl.width ? gl : flat;
  if (!src) return toast("Show a contour of a part or a 3D view first: the picture is the view as drawn.");
  const d = curField(), r = solidRes() ?? partRes(), f = r?.fields.find(x => x.key === d.key);
  const v = f && solidRes() ? shownVals(f.v, solidRes()!.surface.tris, solidMask(solidRes()!.surface)) : f?.v;
  const rg = v ? rangeOf(d, v) : null, cs = palette(opts().contours, d.reverse), k = Math.max(1, Math.round(src.width / (src.clientWidth || src.width)));
  const strip = rg ? 64 * k : 0, cv = document.createElement("canvas");
  cv.width = src.width; cv.height = src.height + strip;
  const ctx = cv.getContext("2d"); if (!ctx) return;
  ctx.fillStyle = "#ffffff"; ctx.fillRect(0, 0, cv.width, cv.height);
  ctx.drawImage(src, 0, 0);
  if (rg) {
    const y = src.height + 12 * k, x0 = 16 * k, w = Math.min(cv.width - 32 * k, 520 * k), bw = w / cs.length;
    ctx.fillStyle = "#1B2733"; ctx.font = `${600} ${12 * k}px "IBM Plex Sans", sans-serif`; ctx.textBaseline = "top";
    ctx.fillText(`${d.name} (${unit(d.q)})  ·  ${model()?.name ?? ""}`, x0, y);
    cs.forEach((c, i) => { ctx.fillStyle = c; ctx.fillRect(x0 + i * bw, y + 18 * k, Math.ceil(bw), 12 * k); });
    ctx.fillStyle = "#1B2733"; ctx.font = `${10 * k}px "IBM Plex Mono", monospace`;
    const lab = (t: number) => num(toU(d.q, rg[0] + (rg[1] - rg[0]) * t), 4);
    [0, 0.25, 0.5, 0.75, 1].forEach(t => { const s = lab(t), tw = ctx.measureText(s).width; ctx.fillText(s, Math.min(x0 + w - tw, Math.max(x0, x0 + w * t - tw / 2)), y + 33 * k); });
  }
  const p = await call<string | null>("save_file", { name: `${model()?.name || "Model"} ${d.short}.png`, data: cv.toDataURL("image/png") });
  if (p) toast(`Saved the picture to ${p}.`, true);
};

/** The Export menu's items. */
export const exportItems = (): Item[] => [
  { label: "Results as CSV (every node)", run: () => exportFile("csv") },
  { label: "Results as VTU (mesh and values)", run: () => exportFile("vtu") },
  "-",
  { label: "Picture of the View (PNG)", run: exportPicture },
];
