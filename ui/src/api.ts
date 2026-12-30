// Calls into the Rust shell and the shapes it returns (they mirror crates/core/src/model.rs).
declare global {
  interface Window { __TAURI__?: { core: { invoke: (cmd: string, args?: object) => Promise<any> }; event: { listen: (e: string, f: (x: { payload: any }) => void) => Promise<() => void> } } }
}

export const invoke = <T = any>(cmd: string, args?: object): Promise<T> =>
  window.__TAURI__ ? window.__TAURI__.core.invoke(cmd, args) : Promise.reject("Datum Mesh must run inside its desktop window.");
export const listen = (e: string, f: (p: any) => void) => window.__TAURI__?.event.listen(e, x => f(x.payload));

export type Pt = [number, number];
export type Analysis = "frame" | "stress" | "strain" | "heat" | "axi" | "space" | "solid" | "solidheat";
/** 3D solids, for stress or for heat (0.3.4). */
/** 0.11.10: a swept 3D solid (a section extruded or revolved, not meshed): no thermal stress or heat in time. */
export const isSwept = (m?: Model | null) => m?.analysis === "solid" && !m.volume && !m.parts?.length && !!m.shapes.length;
export const isSolidA = (a?: string) => a === "solid" || a === "solidheat";
/** Frames and trusses: in the plane, or in space (0.2.4). */
export const isFrame = (a?: Analysis) => a === undefined || a === "frame" || a === "space";
export interface Node { id: number; x: number; y: number; z?: number }
export interface Member { id: number; a: number; b: number; kind: "beam" | "truss"; section: number; material: number; roll?: number; hinge?: [boolean, boolean]; only?: "both" | "tension" | "compression"; offset?: [number, number] }
export type SectionShape =
  | { kind: "rect"; b: number; h: number } | { kind: "circle"; d: number } | { kind: "tube"; d: number; t: number } | { kind: "box"; b: number; h: number; t: number }
  | { kind: "i"; h: number; b: number; tw: number; tf: number; r?: number } | { kind: "channel"; h: number; b: number; tw: number; tf: number }
  | { kind: "angle"; h: number; b: number; t: number } | { kind: "custom"; a: number; i: number; c: number; iy?: number; j?: number };
export interface Section { id: number; name: string; shape: SectionShape }
export interface Material { id: number; name: string; e: number; nu: number; rho: number; fy: number; k: number; alpha: number; cp?: number; sigma?: number; eps_r?: number; source: string; hardening?: number; elastic?: Elastic }
/** A material's elastic model (0.11.7, `solids/elastic.rs`); none: isotropic with E and ν. SI. */
export type Elastic =
  | { model: "orthotropic"; e1: number; e2: number; e3: number; nu12: number; nu13: number; nu23: number; g12: number; g13: number; g23: number }
  | { model: "neo-hookean"; c10: number } | { model: "mooney-rivlin"; c10: number; c01: number }
  | { model: "yeoh"; c10: number; c20: number; c30: number } | { model: "ogden"; mu: number[]; alpha: number[] };
export type Geom = { kind: "poly"; pts: Pt[]; bulge: number[] } | { kind: "circle"; c: Pt; r: number };
/** A plate of a 3D frame (0.4.1): the shape on a working plane at a depth, and its thickness. */
export interface Plate { plane: "xy" | "zy" | "xz"; depth: number; t: number }
export interface Shape { id: number; name: string; hole: boolean; material: number; geom: Geom; plate?: Plate; part?: number }
/** A part of an assembly (0.6.0): its sketch (shapes with this part) extruded by depth, or revolved by angle (rad) when above zero; turned about x, y, z (rad), then moved by at (m). */
export interface Part { id: number; name: string; depth: number; angle: number; material: number; at: P3; turn: P3; size: number; /** Where the sweep starts (0.6.3): along z, or an angle when turned. */ from?: number }
export type Target = { on: "face"; face: number } | { on: "node"; id: number } | { on: "member"; id: number } | { on: "edge"; shape: number; edge: number } | { on: "point"; x: number; y: number } | { on: "body" } | { on: "end"; front: boolean } | { on: "line"; shape: number; edge: number; at: number } | { on: "plate"; shape: number } | { on: "partend"; part: number; front: boolean } | { on: "missing"; name: string } | { on: "set"; id: number } | { on: "ref"; id: number };
export type SupportKind =
  | { kind: "fixed" } | { kind: "pinned" } | { kind: "rollerx" } | { kind: "rollery" } | { kind: "roller" } | { kind: "symmetry" }
  | { kind: "spring"; kx: number; ky: number; kr: number; kz?: number; krx?: number; kry?: number } | { kind: "temperature"; t: number } | { kind: "voltage"; v: number } | { kind: "hold"; x: boolean; y: boolean; z: boolean; rx?: boolean; ry?: boolean; rz?: boolean };
export interface Support { id: number; at: Target; kind: SupportKind }
export type LoadKind =
  | { kind: "force"; fx: number; fy: number; fz?: number } | { kind: "moment"; m: number; mx?: number; my?: number } | { kind: "dist"; w1: number; w2: number; dir: "y" | "x" | "z" | "local" }
  | { kind: "patch"; w1: number; w2: number; dir: "y" | "x" | "z" | "local"; from: number; to: number; projected?: boolean } | { kind: "concentrated"; f: number; dir: "y" | "x" | "z" | "local"; at: number }
  | { kind: "pressure"; p: number } | { kind: "traction"; fx: number; fy: number; total: boolean; fz?: number } | { kind: "bearing"; fx: number; fy: number } | { kind: "gravity"; gx: number; gy: number; gz?: number }
  | { kind: "warming"; dt: number } | { kind: "flux"; q: number } | { kind: "convection"; h: number; t_inf: number } | { kind: "heat"; q: number } | { kind: "current"; i: number } | { kind: "charge"; q: number } | { kind: "mass"; m: number; inertia?: P3; offset?: P3 } | { kind: "settlement"; dx: number; dy: number; dz?: number } | { kind: "remote"; at: [number, number, number]; f: [number, number, number]; m: [number, number, number] } | { kind: "velocity"; v: [number, number, number] };
export interface Load { id: number; at: Target; kind: LoadKind; case?: number }
/** 0.11.1: a named set (faces by their lasting names; a frame's nodes and members), a reference
 * point tied to faces, and a spring and dashpot from a point to the ground (b = 0) or another point. */
export interface NamedSet { id: number; name: string; faces?: string[]; nodes?: number[]; members?: number[] }
export interface RefPoint { id: number; name: string; at: P3; on: Target; coupling: "rigid" | "distributing" }
export interface Spring { id: number; name: string; a: number; b: number; k: number[]; c: number[] }
/** 0.11.11: a beam between two reference points; end forces (N, Vy, Vz, T, My, Mz) in its local axes. */
export interface Beam { id: number; name: string; a: number; b: number; section: number; material: number; roll: number }
export interface BeamOut { id: number; a: number[]; b: number[]; length: number; stress: number }
/** A set's name matches its face, and every piece of it once split (`name#…`). */
export const nameMatch = (stored: string, face: string) => face === stored || face.startsWith(stored + "#");
/** The faces of the mesh a set holds. */
export const setFaces = (m: Model, id: number) => { const s = (m.sets ?? []).find(x => x.id === id); return s && m.volume ? m.volume.faces.map((f, i) => (s.faces ?? []).some(n => nameMatch(n, f.name)) ? i : -1).filter(i => i >= 0) : []; };
/** Contact between two faces of meshed solids (0.8.0): `a` kept out of `b`, Coulomb friction. */
export interface Contact { id: number; a: Target; b: Target; friction: number }
export interface ContactOut { id: number; force: P3; normal: number; friction: number; touching: number; sliding: number; nodes: number; max_pressure: number; max_overlap: number }
/** Load cases and combinations (0.3.3). */
/** Design members (0.10.4): a straight chain of members from node a to node b, with its restraints. */
export interface DesignMember { id: number; name: string; a: number; b: number; restraints: { at: number; holds: "sideways" | "twist" | "both" }[] }
export interface Case { id: number; name: string; kind?: "permanent" | "variable" | "excluded"; psi0?: number; psi2?: number }
/** Combinations by rule (0.10.3): the user's own factors, no design code's. */
export interface ComboRule { g_unfav: number; g_fav: number; q: number; strength: boolean; strength_fav: boolean; service: boolean; long_term: boolean }
export interface Combo { id: number; name: string; parts: { case: number; f: number }[]; auto?: boolean }
export type Which = { on: "case"; id: number } | { on: "combo"; id: number };
/** An analysis step (0.4.0). */
export type StepKind = "linear" | "newton" | "arc" | "spectrum" | "history" | "large" | "largeplastic" | "explicit" | "heattime" | "coupled" | "current" | "electrostatic" | "joule";
/** A nonlinear step's solver settings (0.10.3). */
export interface SolverSettings { tol: number; max_iter: number; max_increments: number; min_step: number; grow: boolean }
export interface Step { solver?: SolverSettings | null; id: number; name: string; kind: StepKind; load: Which | null; factor: number; increments: number; pieces: number; monitor: number | null; along: [number, number, number]; spectrum: [number, number][]; damping: number; modes: number; cqc: boolean; time: [number, number][]; ground: boolean; dt: number; duration: number; theta?: number; start?: number | null }
/** A dynamic solution (0.4.2): a spectrum's modes, or a time history's record. */
export interface ModeRow { f: number; period: number; sa: number; gamma: number; mass: number; share: number }
export interface DynInfo { kind: "spectrum" | "history"; modes: ModeRow[]; total_mass: number; share: number; combined: string; node: number; t: number[]; ux: number[]; uy: number[]; uz: number[]; peak_t: number; peak: number[]; steps: number; notes: string[] }
/** A nonlinear solution's load–deflection curve (0.4.0). */
export interface Curve { node: number; step: number[]; load: number[]; ux: number[]; uy: number[]; uz?: number[]; rz: number[]; stable: boolean[]; peak: number; peak_step: number; iterations: number }
export interface Envelope { over: string[]; members: { id: number; n_max: number; n_min: number; v: number; m: number; t: number; deflection: number; util: number; governs: string }[]; reactions: { node: number; max: number[]; min: number[] }[]; warnings: string[] }
export interface LibSection { name: string; family: string; shape: SectionShape; table_area: number }
export interface MeshSettings { size: number; order: number; min_angle: number; refine: { at: Target; size: number }[]; layers?: number; /** 0.11.2: modelled solids in hexahedra. */ hex?: boolean; /** 0.11.4: counts or sizes (m) on named edges. */ seeds?: Seed[]; /** 0.11.4: who makes hexahedra (default ours). */ hex_mesher?: "datum" | "gmsh"; /** 0.11.5: Element Type Automatic (bricks where ours maps or sweeps, else tetrahedra). */ auto?: boolean; /** 0.11.5: Gmsh's time limit for one job (s); 0: ten minutes. */ gmsh_limit?: number; /** 0.11.9: Refine to a Target Error (target a fraction, solves at most). */ adapt?: Adapt | null; /** 0.11.11: mixed u–p or displacement elements (none: automatic). */ formulation?: "auto" | "mixed" | "displacement" }
/** 0.11.9: refinement to a target estimated error (2D parts). */
export interface Adapt { target: number; passes: number }
/** A seed on an edge of a modelled solid (0.11.4): a count, or a size (m). */
export interface Seed { edge: string; count?: number; size?: number }
/** The mesh quality report (0.11.4), computed by the engine. */
export interface MeshMetric { key: string; name: string; definition: string; min: number; max: number; mean: number; edges: (number | null)[]; counts: number[]; worst: number }
export interface MeshReport { kind: string; elements: number; nodes: number; metrics: MeshMetric[]; inverted: number; duplicate: number; nonmanifold: number; unused: number; open_edges: number; volume: number; geometry_volume?: number | null; volume_error?: number | null }
/** An imported tetrahedral mesh as the window gets it (0.5.5): its outer surface, the face of each
 * drawn triangle, and its faces' names and sizes (the mesh itself stays in the engine). */
export interface VolPreview { order: number; /** 0.11.2: "10-node tetrahedra", "20-node hexahedra". */ kind: string; elements: number; nodes: number; material: number; source: string; faces: { name: string; facets: number; area: number }[]; surface: { nodes: P3[]; tris: [number, number, number][]; lines: [number, number][]; edges?: [number, number][] }; tface: number[]; quality?: Quality; /** 0.11.4 */ report?: MeshReport; method?: string; /** 0.11.5: Automatic's choice and why. */ choice?: string }
export interface Model {
  display_groups?: DisplayGroup[];
  format: number; name: string; notes: string; analysis: Analysis; units: "SI" | "US"; grid: number; thickness: number; t_ref: number; revolve?: number; rigid_floors?: boolean; /** 0.10.24: shear deformation in beams (Timoshenko). */ shear?: boolean; study?: string; volume?: VolPreview; parts?: Part[]; contacts?: Contact[]; assembly?: VolPreview & { targets: (Target | null)[]; face_part: number[]; ties: number }; assembly_error?: string; /** Each part's exact volume, m³ (0.6.3). */ part_volume?: Record<string, number>; cases?: Case[]; combos?: Combo[]; combo_rule?: ComboRule; design_members?: DesignMember[]; check_settings?: { k: number; span_ratio: number; drift: number }; steps?: Step[]; /** 0.10.14: a material for a modelled solid, by its name. */ body_mats?: [string, number][]; sets?: NamedSet[]; refs?: RefPoint[]; springs?: Spring[]; beams?: Beam[]; /** 0.11.6: what was changed when a damaged file was opened; no solve until accepted. */ repairs?: string[];
  nodes: Node[]; members: Member[]; shapes: Shape[]; sections: Section[]; materials: Material[]; supports: Support[]; loads: Load[];
  mesh: MeshSettings; next: number;
}
/** A display group (0.10.21): the pieces it shows (solids by name, materials as "#id"; empty: all) and a box (m). */
export interface DisplayGroup { name: string; show: string[]; within?: [P3, P3] }
export interface Out { m: Model; path: string | null; dirty: boolean; undo: boolean; redo: boolean; created: number[]; warnings: string[] }
export interface Example { id: string; name: string; what: string; analysis: Analysis; group?: string }
export interface Props { a: number; i: number; c: number; iy: number; cy: number; j: number }
export interface Options {
  autosave: number; beta: boolean; theme: string; openLast: boolean; units: "SI" | "US"; snap: boolean; grid: boolean; rulers: boolean;
  contours: "rainbow" | "viridis" | "coolwarm"; bands?: number; smooth?: boolean; paper: string; landscape: boolean; company: string;
}

/** Rounding noise to zero: values smaller than a billionth of the scale they belong to. */
export const clean = (v: number, scale: number) => (Math.abs(v) <= 1e-9 * Math.abs(scale) ? 0 : v);

/** A number typed by a person: "−" and "," are understood ("1,5" is 1.5, "1,200" is 1200); empty or
 * not a number gives null. */
export const parseNum = (s: string): number | null => {
  let t = s.trim().replace(/[−–]/g, "-").replace(/\s/g, "");
  if (!t) return null;
  if (t.includes(",")) t = t.includes(".") || /^-?\d{1,3}(,\d{3})+$/.test(t) ? t.replace(/,/g, "") : t.replace(",", ".");
  const v = Number(t);
  return Number.isFinite(v) ? v : null;
};

/** Numbers for people: up to 4 significant digits, no trailing zeros. */
export const num = (v: number, sig = 4) => {
  if (!isFinite(v)) return v > 0 ? "∞" : v < 0 ? "−∞" : "—";
  if (v === 0) return "0";
  const a = Math.abs(v);
  if (a >= 1e6 || a < 1e-3) return v.toExponential(Math.max(0, sig - 1)).replace(/\.?0+e/, "e");
  return String(+v.toPrecision(sig)).replace("-", "−");
};

// ---------- results ----------
export interface MemberResult { id: number; length: number; x: number[]; n: number[]; v: number[]; m: number[]; d: Pt[]; stress: number; util: number; ends: number[] }
export interface Reaction { node: number; fx: number; fy: number; m: number }
export interface SolveStats { equations: number; nonzeros: number; /** null: not measured (0.11.3; nonlinear and explicit solves). */ residual: number | null; ms: number }
export interface FrameResults { disp: [number, number, number][]; reactions: Reaction[]; members: MemberResult[]; applied: [number, number, number]; reacted: [number, number, number]; scale: [number, number]; imbalance: number; stats: SolveStats; warnings: string[]; path?: Curve; dynamic?: DynInfo; slack?: number[] }
export interface Check { bench: number; name: string; quantity: string; q: string; reference: number; result: number; error: number; tolerance: number; source: string; pass: boolean; steps: [number, number][] }

// Parts: the mesh, nodal and element fields, and the results of plane stress, strain and heat.
export interface BEdge { shape: number; edge: number; n: [number, number, number] }
export interface Quality { min_angle: number; max_aspect: number; good: number;
  /** Mesh statistics (0.10.3). */ elements?: number; angle_bands?: number[]; aspect_bands?: number[]; edges?: [number, number, number]; worst?: { element: number; at: [number, number, number]; angle: number; aspect: number }[] }
export interface Mesh { nodes: Pt[]; tris: number[][]; order: number; mat: number[]; edges: BEdge[]; points: [Pt, number][]; size: number; quality: Quality; /** 0.11.9, results: the mesh nodes copied (one more per material where materials meet), last in `nodes`. */ split?: number[] }
/** 0.11.9: how far to trust a static stress result: the estimated error in the energy norm (Zienkiewicz–Zhu), the verdict, where the error is largest, the balance, any passes of refinement. */
export interface Accuracy { eta: number; error: number; energy: number; verdict: "good" | "acceptable" | "refine" | "unloaded"; words: string; at: P3; share: number; imbalance: number; balanced: boolean; elements: number; method: string; target?: number; passes?: { elements: number; nodes: number; eta: number }[]; reached?: boolean; note?: string }
export interface Field { key: string; v: number[]; min: number; max: number; at_min: Pt; at_max: Pt }
export interface PlaneReaction { support: number; fx: number; fy: number }
export interface PlaneResults { kind: "plane"; /** 0.10.22: why the balance was not checked (an explicit crush). */ unchecked?: string; mesh: Mesh; draw: [number, number, number][]; disp: Pt[]; fields: Field[]; elem: Field[]; reactions: PlaneReaction[]; applied: [number, number, number]; reacted: [number, number, number]; scale: [number, number]; imbalance: number; stats: SolveStats; warnings: string[]; path?: PartPath; accuracy?: Accuracy; /** 0.11.11: the mixed elements used. */ mixed?: string }
/** An elastic-plastic solve's record (0.5.0). */
export interface PartPath { load: number[]; umax: number[]; peeq: number[]; first_yield: number | null; reached: boolean; iterations: number; /** Faces moved by set amounts (0.7.4): the force they take (N). */ force?: number[] }
export interface Flow { id: number; q: number }
/** 0.11.10: how heat in time was stepped; `stored` is the heat going into storage over the last time step (W). */
/** 0.11.13: an electric step's summary (`solids/electric.rs`): power (W) or energy (J) inside and from the boundary; between two voltages [ΔV, current or charge, resistance or capacitance]; Joule heating's terminal currents. */
export interface Elec { kind: "current" | "electrostatic"; power: number; boundary: number; between?: [number, number, number]; terminals?: Flow[] }
export interface TimeInfo { steps: number; dt: number; theta: number; start: number; duration: number; energy: number; stored: number }
export interface HeatResults { kind: "heat"; mesh: Mesh; draw: [number, number, number][]; fields: Field[]; elem: Field[]; supports: Flow[]; loads: Flow[]; imbalance: number; stats: SolveStats; warnings: string[]; time?: TimeInfo; elec?: Elec }
/** 3D frames (0.2.4): six movements per node, forces along and moments about both section axes. */
export type P3 = [number, number, number];
export interface SpaceMember { id: number; length: number; x: number[]; n: number[]; vy: number[]; vz: number[]; t: number[]; my: number[]; mz: number[]; d: P3[]; stress: number; util: number; axes: [P3, P3, P3] }
/** Plate results (0.4.1): mesh, movements and fields at the plate nodes. */
export interface PlateResults { nodes: P3[]; tris: [number, number, number][]; disp: P3[]; fields: Field3[] }
export interface SpaceResults { kind: "space"; dynamic?: DynInfo; slack?: number[]; plates?: PlateResults; disp: number[][]; reactions: { node: number; support?: number; f: number[] }[]; members: SpaceMember[]; applied: number[]; reacted: number[]; scale: [number, number]; imbalance: number; stats: SolveStats; warnings: string[]; path?: Curve }
/** 3D solids (0.3.0): the outer surface with its displacements and fields; min and max over every node. */
export interface Field3 { key: string; v: number[]; min: number; max: number; at_min: P3; at_max: P3 }
/** 3D heat conduction (0.3.4): temperatures and heat flux over the surface, flows and the balance. */
export interface SolidHeatResults {
  kind: "solidheat"; surface: { nodes: P3[]; tris: [number, number, number][]; lines: [number, number][]; edges?: [number, number][] }; fields: Field3[];
  supports: { id: number; q: number }[]; loads: { id: number; q: number }[]; imbalance: number; stats: SolveStats; warnings: string[];
  elements: number; nodes: number; layers: number; order: number; size: number; quality: Quality;
  volume?: { nodes: P3[]; disp: P3[]; tets: [number, number, number, number][]; v: number[][] }; elec?: Elec;
}
/** A solid result's surface movements (none for heat). */
export const solidDisp = (r: SolidResults | SolidHeatResults): P3[] => r.kind === "solid" ? r.disp : r.surface.nodes.map(() => [0, 0, 0] as P3);
export interface SolidResults {
  kind: "solid"; surface: { nodes: P3[]; tris: [number, number, number][]; lines: [number, number][]; edges?: [number, number][] }; disp: P3[]; fields: Field3[]; contact?: ContactOut[]; history?: { t: number[]; umax: number[]; kinetic: number[]; strain: number[]; work: number[]; dt: number; dt_stable: number; steps: number; peak: number };
  reactions: { support: number; f: P3; m?: P3 }[]; /** 0.11.1: the reference points' movements and turns. */ points?: { id: number; at: P3; u: P3; turn: P3 }[]; applied: number[]; reacted: number[]; scale: [number, number]; imbalance: number; stats: SolveStats; warnings: string[];
  elements: number; nodes: number; layers: number; order: number; size: number; quality: Quality; accuracy?: Accuracy; /** 0.11.11 */ mixed?: string; beams?: BeamOut[];
  /** Every node, its movement and field values (in the order of `fields`), and tetrahedra: for the cutting plane. */
  volume?: { nodes: P3[]; disp: P3[]; tets: [number, number, number, number][]; v: number[][] };
  /** An elastic-plastic solve's record (0.5.1). */
  path?: PartPath;
  /** Large deformation (0.5.2): drawn true to size. */
  large?: boolean;
}
export type Results = (FrameResults & { kind: "frame" }) | PlaneResults | HeatResults | SpaceResults | SolidResults | SolidHeatResults;
export type PartResults = PlaneResults | HeatResults;
export interface LibMaterial { id: string; name: string; family: string; e: number; nu: number; rho: number; fy: number; k: number; alpha: number; cp: number; sigma?: number; eps_r?: number; source: string }

// ---------- results on the wire ----------
/** Long arrays arrive packed as base64 (`crates/core/src/wire.rs`): `{$f32 | $u32, w}`; this
 * turns them back into arrays (rows of `w` when w > 1), everything else as it came. */
export const unwire = (v: any): any => {
  if (Array.isArray(v)) return v.map(unwire);
  if (v && typeof v === "object") {
    const s = v.$f32 ?? v.$u32;
    if (typeof s === "string") {
      const bin = atob(s), bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const nums = Array.from(v.$f32 !== undefined ? new Float32Array(bytes.buffer) : new Uint32Array(bytes.buffer));
      if (v.w === 1) return nums;
      const out: number[][] = [];
      for (let i = 0; i < nums.length; i += v.w) out.push(nums.slice(i, i + v.w));
      return out;
    }
    const o: any = {};
    for (const k in v) o[k] = unwire(v[k]);
    return o;
  }
  return v;
};
/** The drawing triangles of a mesh: 6-node triangles split in four, so curved fields read smoothly. */
export const drawTris = (ms: Mesh): [number, number, number][] => ms.tris.flatMap(t => (t.length === 6 ? [[t[0], t[3], t[5]], [t[3], t[1], t[4]], [t[5], t[4], t[2]], [t[3], t[4], t[5]]] : [[t[0], t[1], t[2]]]) as [number, number, number][]);
// ---------- natural frequencies (0.2.2) ----------
export interface FrameMode { f: number; disp: [number, number, number][]; members: { id: number; d: Pt[] }[] }
export interface PartMode { f: number; disp: Pt[] }
/** A buckling mode (0.2.3): the load factor λ (every load times λ buckles the frame) and its shape. */
export interface FrameBuckle { lambda: number; disp: [number, number, number][]; members: { id: number; d: Pt[] }[] }
/** A truss bar in compression checked on its own as a pinned strut. */
export interface BarBuckle { id: number; n: number; ncr: number; lambda: number }
export type ModeResults = { kind: "frame"; modes: FrameMode[]; equations: number; iterations: number; ms: number }
  | { kind: "plane"; mesh: Mesh; draw: [number, number, number][]; modes: PartMode[]; equations: number; iterations: number; ms: number }
  | { kind: "buckle"; modes: FrameBuckle[]; bars: BarBuckle[]; warnings: string[]; equations: number; iterations: number; ms: number }
  | { kind: "space"; modes: SpaceMode[]; plates?: [P3[], [number, number, number][]]; equations: number; iterations: number; ms: number; warnings: string[] }
  | { kind: "buckle3"; modes: SpaceBuckle[]; bars: BarBuckle[]; warnings: string[]; equations: number; iterations: number; ms: number }
  | { kind: "solid"; surface: { nodes: P3[]; tris: [number, number, number][]; lines: [number, number][] }; modes: { f: number; disp: P3[] }[]; equations: number; iterations: number; ms: number; warnings: string[]; /** 0.11.1: each mode's damping ratio from the dashpots. */ damping?: number[] };
/** 3D frames (0.2.6): a mode or buckled shape with six movements per node and 3D member shapes. */
export interface SpaceMode { f: number; disp: number[][]; members: { id: number; d: P3[] }[]; plate_disp?: P3[] }
export interface SpaceBuckle { lambda: number; disp: number[][]; members: { id: number; d: P3[] }[] }
/** Buckling results, plane or 3D. */
export const isBuckle = (r: ModeResults): r is Extract<ModeResults, { kind: "buckle" | "buckle3" }> => r.kind === "buckle" || r.kind === "buckle3";
/** Modes as the shell sends them, made whole. */
export const modesFromWire = (raw: any): ModeResults => { const r = unwire(raw); if (r.kind === "plane") r.draw = drawTris(r.mesh); return r; };

/** Results as the shell sends them, made whole: arrays unpacked, drawing triangles added. */
export const fromWire = (raw: any): Results => {
  const r = unwire(raw);
  if (r.kind === "plane" || r.kind === "heat") r.draw = drawTris(r.mesh);
  return r;
};
