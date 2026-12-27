// Mesh › Element Type for modelled solids (0.11.2, loaded on demand): tetrahedra or hexahedra,
// quadratic or linear. The engine keeps the choice in the mesh settings; the solids are meshed
// again by Gmsh at once. Hexahedra are mapped, so only solids made of blocks with six four-sided
// faces take them; others are refused with the mesher's reason (never meshed in another shape),
// and the choice is undone, so the solids keep their mesh and the next solve still meshes.
import { model, openMenu, msg, toast } from "./store";
import { C } from "./cmds";
import { meshOld, setMeshOld } from "./cad";
import { meshSolids } from "./study";

export const elemMenu = (at: { x: number; y: number }) => {
  const ms = model()?.mesh; if (!ms) return;
  const set = async (s: { hex?: boolean; order?: number }) => {
    const was = { hex: !!ms.hex, order: ms.order }, old = meshOld();
    await C.meshSettings(s); setMeshOld(true);
    if (await meshSolids()) return;
    await C.meshSettings(was); setMeshOld(old);
    toast(`${msg()?.text ?? "The solids could not be meshed."} Element Type is back to ${was.hex ? "hexahedra" : "tetrahedra"}.`);
  };
  openMenu(at, [
    { label: "Tetrahedra: any shape", on: !ms.hex, run: () => set({ hex: false }) },
    { label: "Hexahedra (bricks): blocks of six four-sided faces", on: !!ms.hex, run: () => set({ hex: true }) },
    "-",
    { label: "Quadratic: 10-node tetrahedra, 20-node bricks", on: ms.order === 2, run: () => set({ order: 2 }) },
    { label: "Linear: 4-node tetrahedra, 8-node bricks", on: ms.order === 1, run: () => set({ order: 1 }) },
  ]);
};
