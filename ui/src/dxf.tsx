// Geometry › DXF (0.3.5; its own chunk from 0.11.9, loaded when first opened).
import { createSignal } from "solid-js";
import { Out } from "./api";
import { openDialog, call, setSel, setOut, toast } from "./store";
import { Dialog } from "./ui";

/** Geometry › DXF (0.3.5): bring in a section drawn in CAD. The engine reads the file and adds its
 * outlines as shapes and holes, in one step to undo. */
export const importDxf = () => openDialog(() => {
  const [u, setU] = createSignal("file");
  const SCALE: Record<string, number | null> = { file: null, mm: 0.001, cm: 0.01, m: 1, in: 0.0254 };
  return <Dialog title="Import a DXF drawing" okText="Choose the file…" help="import" ok={async () => {
    const o = await call<Out | null>("import_dxf", { scale: SCALE[u()] });
    if (!o) return false;
    const notes = o.warnings;
    setOut({ ...o, warnings: [] });
    setSel(o.created);
    toast(notes.join(" "), notes.length === 1);
    import("./canvas").then(c => setTimeout(c.fit, 60));
  }}>
    <p class="muted small">Lines, arcs, circles and polylines (with their arcs) that close into outlines become shapes; outlines inside others become holes. Arcs stay arcs. Save the drawing from CAD as an ASCII DXF of the section alone.</p>
    <div class="form"><label>Drawing units</label><select value={u()} onChange={e => setU(e.currentTarget.value)}>
      <option value="file">As the drawing says (millimetres if it does not)</option><option value="mm">Millimetres</option><option value="cm">Centimetres</option><option value="m">Metres</option><option value="in">Inches</option></select></div>
  </Dialog>;
});

