// The whole map (0.10.0, docs/PLAN-1.0.md): every feature of the finished program that is not
// built yet, in one register. The ribbon, the tree, the greyed dialogs and Help › Roadmap are drawn
// from it, behind View › Show planned features. A planned feature never calculates anything: its
// dialog shows every field it will have, disabled, with the release that brings it.

/** Which models a feature is for: 2D frames and trusses, 3D frames, plane parts (stress, strain,
 *  axisymmetric), 3D solids, heat (2D and 3D). */
export type Kind = "frame" | "space" | "plane" | "solid" | "heat";
/** A field of a planned dialog: a number (with its unit), a choice, a tick, words, a table, a pick
 *  in the view, or a curve (a table of two columns drawn as a graph). */
export type PField =
  | { k: "num"; l: string; u?: string; v?: string }
  | { k: "choice"; l: string; o: string[] }
  | { k: "check"; l: string; on?: boolean }
  | { k: "text"; l: string; v?: string }
  | { k: "table"; l: string; cols: string[]; rows?: string[][] }
  | { k: "pick"; l: string; what: string }
  | { k: "curve"; l: string; x: string; y: string };
export type Feat = {
  id: string; label: string; icon: string;
  /** The workflow step (1–6), or 0 for the whole program (View, File). */
  step: number;
  /** The ribbon tab and the group it sits in. */
  tab: "geometry" | "assembly" | "properties" | "loads" | "interactions" | "mesh" | "solve" | "results" | "animate" | "view" | "tools";
  group: string;
  /** The release that brings it. */
  v: string;
  for?: Kind[];
  /** What it does, in a sentence or two. */
  what: string;
  fields: PField[];
};

const ALL: Kind[] = ["frame", "space", "plane", "solid", "heat"];
const STRUCT: Kind[] = ["frame", "space", "plane", "solid"];
const SOLID: Kind[] = ["solid"];
const PARTS: Kind[] = ["plane", "solid"];
const FRAMES: Kind[] = ["frame", "space"];

export const FEATS: Feat[] = [
  { id: "sets", label: "Sets", icon: "list", step: 4, tab: "mesh", group: "Planned", v: "0.11", for: ["plane"],
    what: "Named groups of nodes, elements, faces or parts, to load, support or show together, in plane parts (meshed solids and frames have them from 0.11.1).",
    fields: [{ k: "text", l: "Name", v: "Set-1" }, { k: "choice", l: "Of", o: ["Nodes", "Elements", "Faces", "Parts"] }, { k: "pick", l: "Members", what: "items in the view" }] },
  { id: "coupling", label: "Coupling", icon: "pin", step: 3, tab: "interactions", group: "Interactions", v: "0.11", for: ["plane"],
    what: "Join an edge to a reference point: rigidly (kinematic), or spreading the point's load over the edge (distributing), in plane parts (meshed solids have it from 0.11.1).",
    fields: [{ k: "pick", l: "Reference point", what: "a reference point" }, { k: "pick", l: "Face", what: "faces" }, { k: "choice", l: "Kind", o: ["Kinematic (the face moves rigidly)", "Distributing (the load spread)"] }, { k: "table", l: "Directions joined", cols: ["x", "y", "z", "θx", "θy", "θz"], rows: [["✓", "✓", "✓", "✓", "✓", "✓"]] }] },
  { id: "springel", label: "Spring or Damper", icon: "spring", step: 1, tab: "geometry", group: "Members", v: "0.11", for: [...FRAMES, "plane"],
    what: "A spring (stiffness) or a damper (viscous) between two points, or from a point to the ground, in frames and plane parts (meshed solids have it on reference points from 0.11.1).",
    fields: [{ k: "choice", l: "Kind", o: ["Spring", "Damper", "Spring and damper"] }, { k: "pick", l: "Between", what: "two points, or a point and the ground" }, { k: "num", l: "Stiffness", u: "kN/m" }, { k: "num", l: "Damping", u: "kN·s/m" }, { k: "choice", l: "Direction", o: ["Along the line", "x", "y", "z"] }] },
  // ---------- 1. Geometry ----------
  { id: "mate", label: "Place Against", icon: "move", step: 1, tab: "assembly", group: "Assembly", v: "0.11", for: SOLID,
    what: "Place a part against another: a face onto a face, two faces lined up, or held at a distance, instead of typing where it goes.",
    fields: [{ k: "choice", l: "How", o: ["Face to face", "Faces lined up", "At a distance", "Axes in line"] }, { k: "pick", l: "Face of the part moved", what: "a face" }, { k: "pick", l: "Face it goes against", what: "a face" }, { k: "num", l: "Distance", u: "mm", v: "0" }, { k: "check", l: "Flip", on: false }] },
  { id: "cable", label: "Cable", icon: "truss", step: 1, tab: "geometry", group: "Members", v: "0.11", for: FRAMES,
    what: "A member that only pulls and sags under its own weight: stays, guys, hangers.",
    fields: [{ k: "pick", l: "From node to node", what: "two nodes" }, { k: "num", l: "Area", u: "mm²" }, { k: "num", l: "Pretension", u: "kN" }, { k: "num", l: "Sag at the middle", u: "mm" }] },
  { id: "ortho", label: "Orthotropic", icon: "material", step: 2, tab: "properties", group: "Material models", v: "0.11", for: [...PARTS, "heat"],
    what: "A material stiffer one way than another: wood, rolled sheet, fibre layers; and heat conducted more one way.",
    fields: [{ k: "num", l: "E₁", u: "MPa" }, { k: "num", l: "E₂", u: "MPa" }, { k: "num", l: "E₃", u: "MPa" }, { k: "num", l: "ν₁₂" }, { k: "num", l: "ν₁₃" }, { k: "num", l: "ν₂₃" }, { k: "num", l: "G₁₂", u: "MPa" }, { k: "num", l: "G₁₃", u: "MPa" }, { k: "num", l: "G₂₃", u: "MPa" }, { k: "choice", l: "Directions", o: ["The model's axes", "A part's own axes", "Along a picked edge"] }] },
  { id: "damage", label: "Damage and Failure", icon: "del", step: 2, tab: "properties", group: "Material models", v: "0.11", for: PARTS,
    what: "The strain a material can take before it fails, by stress state, rate and temperature; failed elements are removed (fracture, tearing).",
    fields: [{ k: "choice", l: "Rule", o: ["Johnson–Cook failure", "Plastic strain at failure", "Stress at failure"] }, { k: "num", l: "D₁" }, { k: "num", l: "D₂" }, { k: "num", l: "D₃" }, { k: "num", l: "D₄" }, { k: "num", l: "D₅" }, { k: "num", l: "Energy to fail", u: "J/m²" }, { k: "check", l: "Remove failed elements", on: true }] },
  { id: "hyper", label: "Rubber Models", icon: "material", step: 2, tab: "properties", group: "Material models", v: "0.11", for: SOLID,
    what: "Mooney–Rivlin, Yeoh and Ogden for rubbers and soft tissue stretched far (neo-Hookean already works).",
    fields: [{ k: "choice", l: "Model", o: ["Mooney–Rivlin", "Yeoh", "Ogden (3 terms)"] }, { k: "num", l: "C₁₀", u: "MPa" }, { k: "num", l: "C₀₁", u: "MPa" }, { k: "num", l: "C₂₀", u: "MPa" }, { k: "num", l: "C₃₀", u: "MPa" }, { k: "num", l: "Bulk modulus", u: "MPa" }] },
  { id: "tdep", label: "Properties with Temperature", icon: "temp", step: 2, tab: "properties", group: "Material models", v: "0.11", for: ALL,
    what: "Stiffness, yield stress, expansion and conduction that change with temperature, from a table.",
    fields: [{ k: "table", l: "Values against temperature", cols: ["T (°C)", "E (MPa)", "σy (MPa)", "α (1/K)", "k (W/m·K)"], rows: [["20", "", "", "", ""], ["200", "", "", "", ""], ["400", "", "", "", ""]] }] },
  { id: "fit", label: "Material from Test Data", icon: "calc", step: 2, tab: "properties", group: "Material models", v: "0.11", for: PARTS,
    what: "Paste a test curve (stress against strain, from a tensile test); the model is fitted and drawn over the points, with how well it fits.",
    fields: [{ k: "curve", l: "Test points", x: "Strain", y: "Stress (MPa)" }, { k: "choice", l: "Test", o: ["Tension", "Compression", "Shear", "Biaxial"] }, { k: "choice", l: "Fit to", o: ["Elastic-plastic (yield and hardening)", "Johnson–Cook", "Neo-Hookean", "Mooney–Rivlin", "Yeoh", "Ogden"] }, { k: "choice", l: "Values are", o: ["Engineering", "True"] }] },
  { id: "composite", label: "Composite Layup", icon: "section", step: 2, tab: "properties", group: "Sections", v: "1.0", for: ["space", "solid"],
    what: "A plate or shell made of layers, each with its material, thickness and fibre angle.",
    fields: [{ k: "table", l: "Layers (from the bottom)", cols: ["Material", "Thickness (mm)", "Angle (°)"], rows: [["", "", "0"], ["", "", "90"], ["", "", "0"]] }, { k: "choice", l: "Reference direction", o: ["Global x", "Along a picked edge"] }] },
  { id: "concrete", label: "Concrete", icon: "material", step: 2, tab: "properties", group: "Material models", v: "1.0", for: [...FRAMES, ...PARTS],
    what: "Concrete that cracks in tension and crushes in compression, with reinforcement.",
    fields: [{ k: "num", l: "Compressive strength fck", u: "MPa" }, { k: "num", l: "Tensile strength", u: "MPa" }, { k: "num", l: "Fracture energy", u: "N/m" }, { k: "table", l: "Reinforcement", cols: ["Bar Ø (mm)", "Spacing (mm)", "Cover (mm)", "Direction"] }] },

  // ---------- 3. Supports, loads and the analysis ----------
  { id: "nlbuckle", label: "Buckling with Imperfection", icon: "buckle", step: 5, tab: "solve", group: "Planned analyses", v: "0.11", for: [...FRAMES, "solid"],
    what: "Follow a structure past its buckling load from a shape made slightly imperfect after its first buckling modes: the real collapse load, lower than the linear one.",
    fields: [{ k: "table", l: "Imperfection from the buckling modes", cols: ["Mode", "Size (mm)"], rows: [["1", "L/1000"], ["2", ""]] }, { k: "choice", l: "Follow by", o: ["Arc length", "Load control"] }, { k: "num", l: "Largest load factor", v: "2" }] },
  { id: "transient", label: "Heat in Time", icon: "heat", step: 5, tab: "solve", group: "Planned analyses", v: "0.11", for: ["heat"],
    what: "Temperatures changing in time: a part warming up or cooling down, with heat stored by its mass.",
    fields: [{ k: "num", l: "Length of time", u: "s" }, { k: "num", l: "Time step", u: "s" }, { k: "num", l: "Starting temperature", u: "°C", v: "20" }, { k: "choice", l: "Stepping", o: ["Backward Euler", "Crank–Nicolson"] }] },
  { id: "coupled", label: "Heat and Stress Together", icon: "tchange", step: 5, tab: "solve", group: "Planned analyses", v: "0.11", for: PARTS,
    what: "Heat and stress solved together, each changing the other (friction heating, hot forming).",
    fields: [{ k: "num", l: "Length of time", u: "s" }, { k: "num", l: "Time step", u: "s" }, { k: "check", l: "Heat from plastic work", on: true }, { k: "num", l: "Share of plastic work turned to heat", v: "0.9" }] },
  { id: "crash", label: "Crash", icon: "wave", step: 5, tab: "solve", group: "Planned analyses", v: "0.11", for: SOLID,
    what: "Impact with yielding, contact and failure: parts crushed, folded and torn (explicit dynamics already works for elastic solids).",
    fields: [{ k: "num", l: "Length of time", u: "ms" }, { k: "check", l: "Contact everywhere (general)", on: true }, { k: "check", l: "Remove failed elements", on: true }, { k: "num", l: "Mass scaling: smallest step", u: "µs" }] },
  { id: "flowloads", label: "Loads from Datum Flow", icon: "dist", step: 3, tab: "loads", group: "Load generators", v: "1.0", for: [...PARTS, "heat"],
    what: "Pressures and temperatures from a Datum Flow result put on the part's faces as loads (fluid on structure and heat, one way first).",
    fields: [{ k: "text", l: "Datum Flow result", v: "" }, { k: "choice", l: "Bring in", o: ["Pressure", "Temperature", "Heat transfer coefficient and fluid temperature"] }, { k: "pick", l: "Faces it acts on", what: "faces or edges" }, { k: "choice", l: "Coupling", o: ["One way (flow to structure)"] }] },
  { id: "windgen", label: "Wind Loads", icon: "dist", step: 3, tab: "loads", group: "Load generators", v: "1.0", for: FRAMES,
    what: "Wind pressures on a building's faces from the wind speed, the terrain and the building's shape.",
    fields: [{ k: "num", l: "Basic wind speed", u: "m/s" }, { k: "choice", l: "Terrain", o: ["Sea", "Open country", "Suburbs", "Town centre"] }, { k: "choice", l: "Direction", o: ["+x", "−x", "+y", "−y"] }, { k: "pick", l: "Faces it blows on", what: "faces or members" }] },
  { id: "quakegen", label: "Earthquake Loads", icon: "wave", step: 3, tab: "loads", group: "Load generators", v: "1.0", for: FRAMES,
    what: "Storey forces from the building's weight and a design spectrum (the equivalent static method).",
    fields: [{ k: "num", l: "Ground acceleration", u: "g" }, { k: "choice", l: "Ground", o: ["Rock", "Firm", "Soft"] }, { k: "num", l: "Behaviour factor", v: "1.5" }, { k: "choice", l: "Direction", o: ["x", "y"] }] },
  { id: "moving", label: "Moving Load", icon: "force", step: 3, tab: "loads", group: "Load generators", v: "1.0", for: FRAMES,
    what: "A vehicle or a crane crossing a bridge or a runway beam: the worst place for each result (influence lines).",
    fields: [{ k: "table", l: "Axles", cols: ["Load (kN)", "Spacing (m)"], rows: [["", "0"], ["", ""]] }, { k: "pick", l: "Path", what: "members in a row" }, { k: "num", l: "Step", u: "m", v: "0.5" }] },
  { id: "centrifugal", label: "Spinning", icon: "repeat", step: 3, tab: "loads", group: "More loads", v: "0.11", for: PARTS,
    what: "The load on a part spinning about an axis: discs, rotors, flywheels.",
    fields: [{ k: "num", l: "Speed", u: "rpm" }, { k: "pick", l: "Axis", what: "an axis or two points" }] },
  { id: "bolt", label: "Bolt Pretension", icon: "pin", step: 3, tab: "loads", group: "More loads", v: "0.11", for: SOLID,
    what: "A bolt tightened before the loads come: its force (or how far it is drawn up) held, then locked.",
    fields: [{ k: "pick", l: "Bolt (a solid or a cut through it)", what: "a solid" }, { k: "choice", l: "Set by", o: ["Force", "Length drawn up"] }, { k: "num", l: "Force", u: "kN" }, { k: "choice", l: "Then", o: ["Locked at its length", "Force kept"] }] },
  { id: "curves", label: "Load Curves", icon: "curve", step: 3, tab: "loads", group: "More loads", v: "0.11", for: ALL,
    what: "A factor against time, named and shared by any load or support: a ramp, a pulse, a measured record.",
    fields: [{ k: "text", l: "Name", v: "Curve-1" }, { k: "choice", l: "Shape", o: ["Table", "Ramp", "Smooth step", "Half sine pulse", "Periodic (sine)", "From a file (CSV)"] }, { k: "curve", l: "Points", x: "Time (s)", y: "Factor" }] },
  { id: "initstress", label: "Starting Stress", icon: "tchange", step: 3, tab: "loads", group: "Starting conditions", v: "0.11", for: PARTS,
    what: "Stress already in a part before the loads: residual stress from welding or forming, or from an earlier analysis.",
    fields: [{ k: "pick", l: "Where", what: "parts or faces" }, { k: "choice", l: "From", o: ["Values", "An earlier analysis's results"] }, { k: "num", l: "σx", u: "MPa" }, { k: "num", l: "σy", u: "MPa" }, { k: "num", l: "σz", u: "MPa" }, { k: "num", l: "τxy", u: "MPa" }] },
  { id: "inittemp", label: "Starting Temperatures", icon: "temp", step: 3, tab: "loads", group: "Starting conditions", v: "0.11", for: ALL,
    what: "The temperature everywhere at the start, uniform or from a heat analysis.",
    fields: [{ k: "choice", l: "From", o: ["One temperature", "A heat analysis of this model"] }, { k: "num", l: "Temperature", u: "°C", v: "20" }] },
  { id: "largecontact", label: "Sliding Contact", icon: "slot", step: 3, tab: "interactions", group: "Interactions", v: "0.11", for: SOLID,
    what: "Contact where faces slide far over each other, and a part folding onto itself (the folds of a crushed tube).",
    fields: [{ k: "choice", l: "Kind", o: ["Between two faces (large sliding)", "A part on itself", "Everything that touches (general)"] }, { k: "pick", l: "Faces", what: "faces or parts" }, { k: "num", l: "Friction μ", v: "0.2" }] },
  { id: "tie", label: "Tie", icon: "union", step: 3, tab: "interactions", group: "Interactions", v: "0.11", for: SOLID,
    what: "Glue two faces whose meshes do not match: they move together as one, without contact.",
    fields: [{ k: "pick", l: "Face of the first part", what: "a face" }, { k: "pick", l: "Face of the second part", what: "a face" }, { k: "num", l: "Gap it closes up to", u: "mm", v: "auto" }] },
  { id: "rigid", label: "Rigid Body", icon: "solid", step: 3, tab: "interactions", group: "Interactions", v: "0.11", for: SOLID,
    what: "A part that moves without changing shape, led by its reference point: a punch, a die, a wall.",
    fields: [{ k: "pick", l: "Part", what: "a part" }, { k: "pick", l: "Reference point", what: "a reference point" }] },
  { id: "connector", label: "Connector", icon: "spring", step: 3, tab: "interactions", group: "Interactions", v: "0.11", for: [...SOLID, "space"],
    what: "A joint between two points: a hinge, a bolt, a slider, a spring or a damper, each free or held in its own directions.",
    fields: [{ k: "choice", l: "Kind", o: ["Hinge", "Ball joint", "Slider", "Bolt (beam)", "Spring", "Damper", "Welded"] }, { k: "pick", l: "Between", what: "two points" }, { k: "num", l: "Stiffness", u: "kN/m" }] },

  // ---------- 4. Mesh ----------
  { id: "hex", label: "Hex-Dominant", icon: "mesh", step: 4, tab: "mesh", group: "Planned", v: "0.11", for: SOLID,
    what: "Mostly bricks with tetrahedra to fill, for solids that cannot be mapped or swept. Mapped and swept bricks are built (Mesh › Element Type, 0.11.4).",
    fields: [{ k: "choice", l: "Way", o: ["Bricks where possible"] }, { k: "num", l: "Size", u: "mm" }] },
  { id: "adapt", label: "Refine by Itself", icon: "refine", step: 4, tab: "mesh", group: "Planned", v: "0.11", for: PARTS,
    what: "Solve, find where the error is largest, refine there, and solve again until the result stops changing.",
    fields: [{ k: "num", l: "Error aimed for", u: "%", v: "5" }, { k: "num", l: "Most rounds", v: "5" }, { k: "choice", l: "Watch", o: ["Von Mises stress", "Displacement", "Temperature"] }] },
  { id: "convergence", label: "Convergence Study", icon: "curve", step: 4, tab: "mesh", group: "Planned", v: "0.11", for: PARTS,
    what: "Solve the same model at several element sizes and graph a result against the size: how fine is fine enough.",
    fields: [{ k: "table", l: "Element sizes", cols: ["Size (mm)"], rows: [["8"], ["4"], ["2"], ["1"]] }, { k: "pick", l: "Result at", what: "a point" }, { k: "choice", l: "Result", o: ["Von Mises stress", "Displacement"] }] },

  // ---------- 5. Solve ----------
  { id: "jobs", label: "Job Queue", icon: "list", step: 5, tab: "solve", group: "Jobs", v: "0.11", for: ALL,
    what: "Several analyses run one after another (or saved models), while you keep working; each with its monitor and log.",
    fields: [{ k: "table", l: "Queue", cols: ["Model", "Analysis", "Status", "Time"] }, { k: "check", l: "Tell me when each finishes", on: true }] },
  { id: "output", label: "What to Keep", icon: "report", step: 5, tab: "solve", group: "Jobs", v: "0.11", for: STRUCT,
    what: "Which results each step keeps, and how often: keeps files small and long analyses quick.",
    fields: [{ k: "table", l: "Results", cols: ["Result", "Keep", "Every"], rows: [["Displacement", "✓", "increment"], ["Stress", "✓", "increment"], ["Strain", "", ""], ["Reactions", "✓", "increment"], ["Energies", "✓", "10 steps"]] }] },
  { id: "restart", label: "Restart from a Step", icon: "first", step: 5, tab: "solve", group: "Jobs", v: "0.11", for: STRUCT,
    what: "Carry on from where an analysis stopped, or add a step after it, without solving the first ones again.",
    fields: [{ k: "choice", l: "From", o: ["The last increment reached", "The end of a step"] }, { k: "num", l: "Step", v: "1" }] },
  { id: "parallel", label: "All Cores", icon: "solve", step: 5, tab: "solve", group: "Jobs", v: "0.11", for: STRUCT,
    what: "Assemble and solve on all the processor's cores, for large models.",
    fields: [{ k: "num", l: "Cores", v: "all" }] },
  { id: "deck", label: "Write an Input File", icon: "export", step: 5, tab: "solve", group: "Jobs", v: "0.11", for: STRUCT,
    what: "Write the model as an input file for other open solvers (CalculiX), to check one solver against another.",
    fields: [{ k: "choice", l: "Format", o: ["CalculiX (.inp)"] }, { k: "check", l: "With the mesh", on: true }] },

  // ---------- 6. Results ----------
  { id: "cuts", label: "Several Cuts", icon: "cut", step: 6, tab: "results", group: "Planned", v: "0.11", for: SOLID,
    what: "More than one cut plane through a solid, each moved and turned in the view.",
    fields: [{ k: "table", l: "Cuts", cols: ["Plane", "Position (mm)", "Show"], rows: [["x", "0", "✓"], ["z", "", ""]] }] },
  { id: "groups", label: "Display Groups", icon: "view", step: 6, tab: "results", group: "Planned", v: "0.11", for: ALL,
    what: "Display groups by face and by member too (0.10.21 shows solids, materials and a box).",
    fields: [{ k: "text", l: "Name", v: "Group-1" }, { k: "pick", l: "What to show", what: "parts, faces or members" }] },
  { id: "freebody", label: "Free-Body Forces", icon: "reactions", step: 6, tab: "results", group: "Planned", v: "0.11", for: STRUCT,
    what: "The force and moment passed through a cut: what a weld, a bolt group or a section carries.",
    fields: [{ k: "pick", l: "Cut through", what: "faces or a plane" }, { k: "choice", l: "About", o: ["The cut's centre", "A point"] }] },
  { id: "linearise", label: "Stress Through a Wall", icon: "curve", step: 6, tab: "results", group: "Planned", v: "0.11", for: PARTS,
    what: "The stress along a line through a wall split into membrane, bending and peak (pressure vessel checks).",
    fields: [{ k: "pick", l: "From", what: "a point on the inside" }, { k: "pick", l: "To", what: "a point on the outside" }] },
  { id: "compare", label: "Compare Analyses", icon: "curve", step: 6, tab: "results", group: "Planned", v: "0.11", for: ALL,
    what: "Graph the same result from two analyses (or two meshes, or two materials) on one graph.",
    fields: [{ k: "table", l: "Curves", cols: ["Analysis", "Result", "Where"] }] },
  { id: "design", label: "Design Code Checks", icon: "util", step: 6, tab: "results", group: "Planned", v: "1.0", for: FRAMES,
    what: "Check members against a published design standard that is free to use, with every formula, value and clause shown. Until then, Datum Mesh checks only from mechanics formulas.",
    fields: [{ k: "choice", l: "Rule", o: ["Steel: partial factors", "Concrete: partial factors"] }, { k: "num", l: "γM0", v: "1.0" }, { k: "num", l: "γM1", v: "1.0" }, { k: "num", l: "Deflection limit span /", v: "250" }] },
  // 0.10.4: design foundations, from mechanics formulas only (no licensed standard; docs/PLAN-SPECS.md).
  { id: "export", label: "Export Results", icon: "export", step: 6, tab: "results", group: "Planned", v: "0.11", for: ALL,
    what: "A video of the animation, and every increment in one file (0.10.21 exports the result as CSV, VTU and a picture).",
    fields: [{ k: "choice", l: "As", o: ["CSV table", "VTU (ParaView and others)", "PNG picture", "MP4 video"] }, { k: "check", l: "Every increment", on: false }] },

  // ---------- The whole program ----------
  { id: "render", label: "Render Style", icon: "view", step: 0, tab: "view", group: "Planned", v: "0.11", for: ALL,
    what: "Shaded, shaded with edges, wireframe or hidden lines, one click each.",
    fields: [{ k: "choice", l: "Style", o: ["Shaded", "Shaded with edges", "Wireframe", "Hidden lines"] }] },
  { id: "filter", label: "Selection Filter", icon: "select", step: 0, tab: "view", group: "Planned", v: "0.11", for: ALL,
    what: "Pick only faces, edges, nodes, members or parts, so a click never takes the wrong thing.",
    fields: [{ k: "choice", l: "Pick", o: ["Anything", "Faces", "Edges", "Nodes", "Members", "Parts"] }] },
  { id: "views", label: "Saved Views", icon: "fit", step: 0, tab: "view", group: "Planned", v: "0.11", for: ALL,
    what: "Keep up to four views (angle and zoom) and go back to each with one key.",
    fields: [{ k: "table", l: "Views", cols: ["Key", "Name"], rows: [["1", "Front"], ["2", "Iso"], ["3", ""], ["4", ""]] }] },
  { id: "background", label: "Background", icon: "theme", step: 0, tab: "view", group: "Planned", v: "0.11", for: ALL,
    what: "A soft gradient, a plain colour, or white for printing behind the model.",
    fields: [{ k: "choice", l: "Background", o: ["Gradient", "Plain", "White (print)"] }] },
  { id: "annotate", label: "Labels and Arrows", icon: "note", step: 0, tab: "view", group: "Planned", v: "0.11", for: ALL,
    what: "Notes, arrows and dimensions on the view, kept with the model and printed in the report.",
    fields: [{ k: "text", l: "Text" }, { k: "pick", l: "Pointing at", what: "a point" }] },
  { id: "models", label: "Several Models", icon: "copy", step: 0, tab: "view", group: "Planned", v: "1.0", for: ALL,
    what: "More than one model in one file, side by side: design options, or a coarse and a fine mesh.",
    fields: [{ k: "table", l: "Models", cols: ["Name", "Analysis"], rows: [["Model-1", ""], ["Model-2", ""]] }] },
  { id: "script", label: "Python Console", icon: "fx", step: 0, tab: "view", group: "Planned", v: "0.11", for: ALL,
    what: "Drive the program from Python: build models, run analyses, read results, add your own materials. A console in the bottom panel, scripts to run.",
    fields: [{ k: "text", l: ">>>", v: "model.add_support('Fixed', face='Body1/F2')" }, { k: "check", l: "Record what I do as a script", on: false }] },
  // ---------- 0.10.1: the rest of the map, from the mock-ups ----------
  // Geometry
  { id: "portalgen", label: "Portal Frame", icon: "frame", step: 1, tab: "geometry", group: "Generate", v: "0.11", for: FRAMES,
    what: "A whole portal frame from its span, eaves height and roof pitch: columns, rafters, supports and the usual loads.",
    fields: [{ k: "num", l: "Span", u: "m", v: "12" }, { k: "num", l: "Eaves height", u: "m", v: "5" }, { k: "num", l: "Roof pitch", u: "°", v: "10" }, { k: "num", l: "Bays (3D)", v: "1" }, { k: "choice", l: "Feet", o: ["Pinned", "Fixed"] }] },
  { id: "trussgen", label: "Truss", icon: "truss", step: 1, tab: "geometry", group: "Generate", v: "0.11", for: FRAMES,
    what: "A truss of a common pattern (Pratt, Warren, Howe, Fink) from its span, depth and number of panels.",
    fields: [{ k: "choice", l: "Pattern", o: ["Pratt", "Warren", "Howe", "Fink", "Scissor"] }, { k: "num", l: "Span", u: "m", v: "18" }, { k: "num", l: "Depth", u: "m", v: "2" }, { k: "num", l: "Panels", v: "8" }] },
  { id: "buildgrid", label: "Building Grid", icon: "grid", step: 1, tab: "geometry", group: "Generate", v: "0.11", for: ["space"],
    what: "A building from its grid lines and storeys: columns at every grid point, beams between, floor slabs as plates.",
    fields: [{ k: "table", l: "Grid lines in x", cols: ["Name", "At (m)"], rows: [["A", "0"], ["B", "6"], ["C", "12"]] }, { k: "table", l: "Storeys", cols: ["Name", "Height (m)"], rows: [["Ground", "0"], ["Level 1", "3.5"]] }, { k: "check", l: "Floor slabs as plates", on: true }] },
  { id: "rigidend", label: "Rigid Ends", icon: "beam", step: 1, tab: "geometry", group: "Members", v: "0.11", for: FRAMES,
    what: "A stiff length at each end of a member, where it runs into a deep column or beam.",
    fields: [{ k: "pick", l: "Members", what: "members" }, { k: "num", l: "At the start", u: "mm", v: "0" }, { k: "num", l: "At the end", u: "mm", v: "0" }] },
  // Assembly
  { id: "instances", label: "Repeat a Part", icon: "repeat", step: 1, tab: "assembly", group: "Parts", v: "0.11", for: SOLID,
    what: "Several copies of one part that stay the same part: change it once and every copy follows.",
    fields: [{ k: "pick", l: "Part", what: "a part" }, { k: "num", l: "Copies", v: "4" }, { k: "num", l: "Spacing", u: "mm", v: "100" }, { k: "choice", l: "Along", o: ["x", "y", "z", "A line"] }] },
  { id: "rate", label: "Rate Dependence", icon: "curve", step: 2, tab: "properties", group: "Material models", v: "0.11", for: SOLID,
    what: "Strength that rises with the rate of straining, for impact and crash.",
    fields: [{ k: "choice", l: "Law", o: ["Cowper–Symonds", "Johnson–Cook rate term"] }, { k: "num", l: "D", u: "1/s", v: "40" }, { k: "num", l: "q", v: "5" }] },
  { id: "creep", label: "Creep", icon: "curve", step: 2, tab: "properties", group: "Material models", v: "1.0", for: PARTS,
    what: "Slow straining under a held load at high temperature.",
    fields: [{ k: "choice", l: "Law", o: ["Norton (power law)", "Time hardening"] }, { k: "num", l: "A", v: "1e-20" }, { k: "num", l: "n", v: "5" }] },
  { id: "platethick", label: "Plate Thickness by Region", icon: "poly", step: 2, tab: "properties", group: "Sections", v: "0.11", for: ["space"],
    what: "Different thicknesses (and materials) for parts of a slab or wall: drops, thickenings, edges of openings.",
    fields: [{ k: "pick", l: "Region", what: "plates" }, { k: "num", l: "Thickness", u: "mm", v: "250" }, { k: "num", l: "Offset from the middle", u: "mm", v: "0" }] },
  // Loads
  { id: "inclined", label: "Inclined Support", icon: "roller", step: 3, tab: "loads", group: "Supports", v: "0.11", for: FRAMES,
    what: "A roller that slides along a slope, or a support turned to its own axes.",
    fields: [{ k: "pick", l: "Node", what: "a node" }, { k: "num", l: "Angle", u: "°", v: "30" }, { k: "choice", l: "Held", o: ["Across the slope", "Along the slope"] }] },
  { id: "hydro", label: "Water Pressure", icon: "pressure", step: 3, tab: "loads", group: "More loads", v: "0.11", for: PARTS,
    what: "Pressure that grows with depth below a water level: tanks, dams, walls.",
    fields: [{ k: "pick", l: "Faces or edges", what: "faces" }, { k: "num", l: "Water level", u: "m", v: "3" }, { k: "num", l: "Density", u: "kg/m³", v: "1000" }] },
  // Interactions
  { id: "findpairs", label: "Find Contact Pairs", icon: "search", step: 3, tab: "interactions", group: "Contact", v: "0.11", for: SOLID,
    what: "Find every pair of faces that touch or nearly touch, and make each a contact, a tie or nothing.",
    fields: [{ k: "num", l: "Search distance", u: "mm", v: "0.5" }, { k: "table", l: "Pairs found", cols: ["Face", "Face", "Gap", "Make it"], rows: [["Bracket/F4", "Pin/F1", "0.02", "Contact"]] }] },
  { id: "selfcontact", label: "Self-Contact", icon: "pin", step: 3, tab: "interactions", group: "Contact", v: "0.11", for: SOLID,
    what: "A solid folding onto itself (a crushed tube's walls) presses on itself rather than passing through.",
    fields: [{ k: "pick", l: "Solid", what: "a solid" }, { k: "num", l: "Friction", v: "0.2" }] },
  { id: "frictiontable", label: "Friction by Pair", icon: "table", step: 3, tab: "interactions", group: "Contact", v: "0.11", for: SOLID,
    what: "A friction coefficient for each pair of materials, used wherever they touch.",
    fields: [{ k: "table", l: "Friction", cols: ["Material", "Material", "Coefficient"], rows: [["Steel", "Steel", "0.2"], ["Steel", "Bronze", "0.1"]] }] },
  // Mesh
  { id: "seeds", label: "Graded Seeds", icon: "refine", step: 4, tab: "mesh", group: "Planned", v: "0.11", for: PARTS,
    what: "Elements growing in size along an edge, and seeds on the edges of 2D parts. A count or a size on the edges of modelled solids is built (Mesh › Seeds, 0.11.4).",
    fields: [{ k: "pick", l: "Edges", what: "edges" }, { k: "num", l: "Growth", v: "1.2" }] },
  { id: "elemtype", label: "Element Type by Region", icon: "tri6", step: 4, tab: "mesh", group: "Planned", v: "0.11", for: ["plane"],
    what: "A different element for each region of a part: linear or quadratic, triangles or quadrilaterals, reduced integration.",
    fields: [{ k: "pick", l: "Region", what: "a shape or edge" }, { k: "choice", l: "Shape", o: ["Triangles", "Quadrilaterals"] }, { k: "choice", l: "Order", o: ["Quadratic", "Linear"] }, { k: "check", l: "Reduced integration", on: false }] },
  { id: "linesearch", label: "Line Search", icon: "curve", step: 5, tab: "solve", group: "Jobs", v: "0.11", for: STRUCT,
    what: "Helps a hard nonlinear step converge by scaling each Newton correction.",
    fields: [{ k: "check", l: "Use a line search", on: false }, { k: "num", l: "Most tries", v: "5" }] },
  { id: "rayleigh", label: "Damping", icon: "wave", step: 5, tab: "solve", group: "Dynamics", v: "0.11", for: STRUCT,
    what: "Damping of a dynamic solve as a share of critical at two frequencies (Rayleigh), or mode by mode.",
    fields: [{ k: "choice", l: "As", o: ["Rayleigh (two frequencies)", "By mode"] }, { k: "num", l: "Damping", u: "%", v: "5" }, { k: "num", l: "First frequency", u: "Hz", v: "1" }, { k: "num", l: "Second frequency", u: "Hz", v: "10" }] },
  { id: "harmonic", label: "Steady Vibration", icon: "wave", step: 5, tab: "solve", group: "Planned analyses", v: "0.11", for: STRUCT,
    what: "The response to a load shaking at each frequency of a range: machines, footbridges.",
    fields: [{ k: "num", l: "From", u: "Hz", v: "1" }, { k: "num", l: "To", u: "Hz", v: "50" }, { k: "num", l: "Points", v: "200" }, { k: "num", l: "Damping", u: "%", v: "2" }] },
  { id: "random", label: "Random Vibration", icon: "wave", step: 5, tab: "solve", group: "Planned analyses", v: "1.0", for: STRUCT,
    what: "The response to shaking given as a spectrum of power: transport, equipment on vibrating floors.",
    fields: [{ k: "curve", l: "Input spectrum", x: "Hz", y: "g²/Hz" }, { k: "num", l: "Damping", u: "%", v: "2" }] },
  // Results
  { id: "xyplot", label: "Graph of Any Result", icon: "curve", step: 6, tab: "results", group: "Planned", v: "0.11", for: ALL,
    what: "Any result at a point against time, load or another result, in the bottom panel; several on one graph.",
    fields: [{ k: "pick", l: "Point", what: "a node or point" }, { k: "choice", l: "Result", o: ["Displacement", "Von Mises stress", "Reaction"] }, { k: "choice", l: "Against", o: ["Time", "Load", "Another result"] }] },
  { id: "energy", label: "Energies", icon: "curve", step: 6, tab: "results", group: "Planned", v: "0.11", for: SOLID,
    what: "Plastic work and contact energy in time too (0.10.21 graphs the moving and stored energy and the work of the loads).",
    fields: [{ k: "check", l: "Strain energy", on: true }, { k: "check", l: "Kinetic energy", on: true }, { k: "check", l: "Plastic work", on: true }] },
  { id: "woodarmer", label: "Reinforcement of Plates", icon: "util", step: 6, tab: "results", group: "Planned", v: "1.0", for: ["space"],
    what: "Design moments for reinforcing a slab (Wood–Armer), the steel needed each way, top and bottom, and crack widths.",
    fields: [{ k: "num", l: "Concrete cover", u: "mm", v: "30" }, { k: "choice", l: "Concrete", o: ["C25/30", "C30/37", "C40/50"] }, { k: "choice", l: "Steel", o: ["B500B"] }, { k: "choice", l: "Show", o: ["Steel x bottom", "Steel y bottom", "Steel x top", "Steel y top", "Crack widths"] }] },
  { id: "reportbuilder", label: "Report Builder", icon: "report", step: 6, tab: "results", group: "Planned", v: "0.11", for: ALL,
    what: "A company cover page, and the report saved as a Word file (0.10.21 builds the report's sections, order and notes, printed or saved as PDF).",
    fields: [{ k: "table", l: "Sections", cols: ["Section", "In the report"], rows: [["Model", "✓"], ["Loads", "✓"], ["Results", "✓"], ["Checks", "✓"]] }, { k: "choice", l: "Save as", o: ["PDF", "Word (.docx)", "HTML"] }] },
  // Animate
  { id: "video", label: "Record a Video", icon: "play", step: 6, tab: "animate", group: "Planned", v: "0.11", for: ALL,
    what: "Save the animation as a video file for a report or a presentation.",
    fields: [{ k: "choice", l: "Format", o: ["MP4", "Animated GIF"] }, { k: "num", l: "Frames a second", v: "30" }, { k: "choice", l: "Size", o: ["1280 × 720", "1920 × 1080"] }] },
  { id: "animsteps", label: "Through Every Step", icon: "play", step: 6, tab: "animate", group: "Planned", v: "0.11", for: STRUCT,
    what: "One animation through all the steps of a solve (a preload, then a pull), not one step at a time.",
    fields: [{ k: "check", l: "Every step in turn", on: true }, { k: "check", l: "Hold at the end of each step", on: false }] },
  { id: "animscale", label: "Scale and Speed", icon: "deform", step: 6, tab: "animate", group: "Planned", v: "0.11", for: STRUCT,
    what: "How much the movement is enlarged, how fast it plays, and whether it loops or swings back and forth.",
    fields: [{ k: "num", l: "Enlarged", u: "×", v: "50" }, { k: "choice", l: "Play", o: ["Loop", "Back and forth", "Once"] }, { k: "num", l: "Speed", u: "×", v: "1" }] },
  // View and Tools
  { id: "transparency", label: "See-Through Parts", icon: "view", step: 0, tab: "view", group: "Planned", v: "0.11", for: SOLID,
    what: "Make chosen parts see-through to show what is inside an assembly.",
    fields: [{ k: "pick", l: "Parts", what: "parts" }, { k: "num", l: "How see-through", u: "%", v: "60" }] },
  { id: "unitsets", label: "Your Own Units", icon: "units", step: 0, tab: "tools", group: "Planned", v: "0.11", for: ALL,
    what: "A set of units of your own choosing (kN and mm, kip and ft), kept for every model.",
    fields: [{ k: "choice", l: "Length", o: ["mm", "m", "in", "ft"] }, { k: "choice", l: "Force", o: ["N", "kN", "lbf", "kip"] }, { k: "choice", l: "Stress", o: ["MPa", "kPa", "psi", "ksi"] }] },
  { id: "templates", label: "Model Templates", icon: "doc", step: 0, tab: "tools", group: "Planned", v: "0.11", for: ALL,
    what: "Save a model's settings (units, materials, sections, load cases, steps) as a template for new models.",
    fields: [{ k: "text", l: "Name", v: "Office steelwork" }, { k: "check", l: "Materials and sections", on: true }, { k: "check", l: "Load cases and combinations", on: true }] },
  { id: "batch", label: "Run Many Models", icon: "list", step: 0, tab: "tools", group: "Planned", v: "0.11", for: ALL,
    what: "Solve a folder of models one after another and collect a summary table of their results.",
    fields: [{ k: "pick", l: "Folder", what: "a folder" }, { k: "table", l: "Collect", cols: ["Result", "Where"], rows: [["Largest displacement", "anywhere"]] }] },
  // ---------- 0.10.3 onwards: the plan from the user's specifications (docs/PLAN-SPECS.md) ----------
  { id: "areaspring", label: "Soil Under a Slab", icon: "spring", step: 3, tab: "loads", group: "Supports", v: "0.11", for: ["space", "solid"],
    what: "Springs spread over a face (a subgrade modulus), optionally pushing only: a slab on soil, lifting off where it would pull.",
    fields: [{ k: "pick", l: "Face or plates", what: "a face or plates" }, { k: "num", l: "Modulus of subgrade reaction", u: "MN/m³", v: "30" }, { k: "check", l: "Compression only (it may lift off)", on: true }] },
  { id: "release6", label: "End Releases in Six Directions", icon: "release", step: 1, tab: "geometry", group: "Members", v: "0.11", for: FRAMES,
    what: "Free any of the six movements at a member's end, or hold one by a spring (a partial fixity).",
    fields: [{ k: "pick", l: "Member end", what: "a member end" }, { k: "table", l: "At the end", cols: ["Direction", "Free", "Spring"], rows: [["Axial", "", ""], ["Shear y", "", ""], ["Shear z", "", ""], ["Twist", "", ""], ["Bending y", "✓", ""], ["Bending z", "✓", ""]] }] },
  { id: "eccentric", label: "Eccentric Offset", icon: "beam", step: 1, tab: "geometry", group: "Members", v: "0.11", for: FRAMES,
    what: "A member set off its nodes (a beam hung below a slab): its forces carried to the nodes with their lever arms.",
    fields: [{ k: "pick", l: "Members", what: "members" }, { k: "num", l: "Offset y", u: "mm", v: "0" }, { k: "num", l: "Offset z", u: "mm", v: "-200" }] },
  { id: "rigidlink", label: "Rigid Link", icon: "rigidlink", step: 3, tab: "loads", group: "Links", v: "0.11", for: FRAMES,
    what: "Two nodes held together as if by a very stiff bar, without its stiffness spoiling the solve.",
    fields: [{ k: "pick", l: "Master node", what: "a node" }, { k: "pick", l: "Nodes it carries", what: "nodes" }, { k: "check", l: "All six directions", on: true }] },
  { id: "massledger", label: "Mass Ledger", icon: "mass", step: 3, tab: "loads", group: "Mass", v: "0.11", for: STRUCT,
    what: "Where the mass of a dynamic solve comes from, with its centre: self weight, added masses, loads turned into mass; it warns when one is counted twice.",
    fields: [{ k: "table", l: "Mass", cols: ["From", "Mass", "Centre x", "Centre y", "Centre z"], rows: [["Self weight", "", "", "", ""], ["Added masses", "", "", "", ""]] }] },
  { id: "tgradient", label: "Temperature Through the Depth", icon: "tgradient", step: 3, tab: "loads", group: "More loads", v: "0.11", for: ["frame", "space"],
    what: "A member or plate warmer on one side than the other: it bends as well as grows.",
    fields: [{ k: "pick", l: "Members or plates", what: "members or plates" }, { k: "num", l: "Top", u: "°C", v: "30" }, { k: "num", l: "Bottom", u: "°C", v: "10" }] },
  { id: "equipment", label: "Equipment Load", icon: "mass", step: 3, tab: "loads", group: "More loads", v: "0.11", for: STRUCT,
    what: "A machine on the structure: its weight at its centre of gravity, shared among its feet; its mass for dynamics.",
    fields: [{ k: "num", l: "Mass", u: "kg", v: "2500" }, { k: "table", l: "Centre of gravity", cols: ["x", "y", "z"], rows: [["0", "0", "1.2"]] }, { k: "pick", l: "Feet", what: "nodes" }] },
  { id: "missingmass", label: "Missing Mass and Scaling", icon: "wave", step: 5, tab: "solve", group: "Planned analyses", v: "0.11", for: STRUCT,
    what: "A spectrum solve that adds back the mass its modes leave out, and scales its result to a base shear asked for.",
    fields: [{ k: "check", l: "Add the missing mass", on: true }, { k: "num", l: "Scale to a base shear of", u: "kN", v: "0" }] },
  { id: "notional", label: "Notional Loads and Imperfection", icon: "buckle", step: 3, tab: "loads", group: "More loads", v: "0.11", for: FRAMES,
    what: "Small sideways loads or an out-of-straight shape taken from a buckling mode, for a second-order solve.",
    fields: [{ k: "choice", l: "As", o: ["Sideways loads, a share of the vertical", "The shape of a buckling mode"] }, { k: "num", l: "Size", v: "0.005" }] },
  { id: "staged", label: "Building in Stages", icon: "list", step: 5, tab: "solve", group: "Planned analyses", v: "0.11", for: STRUCT,
    what: "Members and loads added or taken away step by step, each stage starting from the last.",
    fields: [{ k: "table", l: "Stages", cols: ["Stage", "Adds", "Removes", "Loads"], rows: [["1", "Columns", "", "Self weight"], ["2", "Beams", "Props", "Dead"]] }] },
  { id: "concurrent", label: "Forces of the Governing Case", icon: "table", step: 6, tab: "results", group: "Planned", v: "0.11", for: FRAMES,
    what: "With an envelope's largest value, the other forces of the same combination at the same place (never peaks from different cases mixed).",
    fields: [{ k: "pick", l: "Member", what: "a member" }, { k: "choice", l: "Governed by", o: ["Largest moment", "Largest axial force", "Largest shear"] }] },
  { id: "csvio", label: "Tables In and Out as CSV", icon: "csv", step: 0, tab: "tools", group: "Planned", v: "0.11", for: ALL,
    what: "Nodes, members, loads and results as CSV files, out to a spreadsheet and back in, with a report of rows left out.",
    fields: [{ k: "choice", l: "Table", o: ["Nodes", "Members", "Loads", "Results"] }, { k: "choice", l: "Way", o: ["Out to a file", "In from a file"] }] },
];

/** The model's kind, for `for`. */
export const kindOf = (a: string | undefined): Kind => a === "frame" ? "frame" : a === "space" ? "space" : a === "solid" ? "solid" : a === "heat" || a === "solidheat" ? "heat" : "plane";
/** The planned features for a model, optionally of one tab or step. */
export const planned = (a: string | undefined, f: { tab?: string; step?: number } = {}) => {
  const k = kindOf(a);
  return FEATS.filter(x => (!x.for || x.for.includes(k)) && (f.tab === undefined || x.tab === f.tab) && (f.step === undefined || x.step === f.step));
};
