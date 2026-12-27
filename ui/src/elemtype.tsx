// Mesh › Element Type for modelled solids (0.11.2, loaded on demand): Automatic (0.11.5, the
// default for new models), tetrahedra or hexahedra, quadratic or linear. The engine keeps the
// choice in the mesh settings; the solids are meshed again at once: tetrahedra by Gmsh, hexahedra
// (0.11.4) by Datum Mesh's own mesher, mapped or swept, with seeds on edges (Mesh › Seeds).
// Automatic makes bricks where the mesher maps or sweeps the solid and tetrahedra otherwise,
// and says which and why (Messages, Mesh Statistics). With Hexahedra chosen by hand, a solid the
// mesher cannot map or sweep is refused with the reason (never meshed in another shape), and the
// choice is undone, so the solids keep their mesh and the next solve still meshes.
import { createSignal } from "solid-js";
import { model, openMenu, msg, toast, openDialog } from "./store";
import { Dialog } from "./ui";
import { C } from "./cmds";
import { meshOld, setMeshOld } from "./cad";
import { meshSolids } from "./study";

type Pick = { hex?: boolean; auto?: boolean; order?: number };
const label = (p: Pick) => p.auto ? "Automatic" : p.hex ? "hexahedra" : "tetrahedra";

export const elemMenu = (at: { x: number; y: number }) => {
  const ms = model()?.mesh; if (!ms) return;
  const set = async (s: Pick) => {
    const was = { hex: !!ms.hex, auto: !!ms.auto, order: ms.order }, old = meshOld();
    await C.meshSettings(s); setMeshOld(true);
    if (await meshSolids()) return;
    await C.meshSettings(was); setMeshOld(old);
    toast(`${msg()?.text ?? "The solids could not be meshed."} Element Type is back to ${label(was)}.`);
  };
  openMenu(at, [
    { label: "Automatic: bricks where they map or sweep, else tetrahedra", on: !!ms.auto, run: () => set({ auto: true }) },
    { label: "Tetrahedra: any shape", on: !ms.auto && !ms.hex, run: () => set({ auto: false, hex: false }) },
    { label: "Hexahedra (bricks): mapped or swept by Datum Mesh", on: !ms.auto && !!ms.hex, run: () => set({ auto: false, hex: true }) },
    "-",
    { label: "Quadratic: 10-node tetrahedra, 20-node bricks", on: ms.order === 2, run: () => set({ order: 2 }) },
    { label: "Linear: 4-node tetrahedra, 8-node bricks", on: ms.order === 1, run: () => set({ order: 1 }) },
    "-",
    { label: `Gmsh's time limit: ${limitWords(ms.gmsh_limit)}…`, run: limitDialog },
  ]);
};

/** 0.11.5: how long Gmsh may take on one meshing job before it is stopped (0: ten minutes). */
const limitWords = (s?: number) => { const v = s && s > 0 ? s : 600; return v % 60 === 0 ? `${v / 60} min` : `${v} s`; };
const limitDialog = () => {
  const [v, setV] = createSignal(String((model()?.mesh.gmsh_limit || 600) / 60));
  const ok = async () => {
    const m = Number(v().trim().replace(",", "."));
    if (!Number.isFinite(m) || m <= 0) { toast("Gmsh's time limit is a number of minutes above zero."); return false; }
    await C.meshSettings({ gmsh_limit: m * 60 });
  };
  openDialog(() => <Dialog title="Gmsh's time limit" ok={ok}>
    <p class="muted small">Gmsh meshes the solids in tetrahedra as a program of its own. A job that takes longer than this is stopped, and the model keeps the mesh it had; Stop in the bottom panel ends it at any time.</p>
    <div class="iprow"><label>Time limit<span class="unit">min</span></label><input class="mono" data-gmsh-limit value={v()} onInput={e => setV(e.currentTarget.value)} /></div>
  </Dialog>);
};
