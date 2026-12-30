//! The Datum Mesh model: nodes and members (frames and trusses), shapes (plane solids),
//! sections, materials, supports, loads and settings. All values are SI base units (m, N, Pa, K,
//! W); the window converts for display. `.dmesh` files are this model as JSON, with a format
//! number, migrations and a reader that opens damaged files as far as it can.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The file format this version writes. Older formats are brought up to date by `migrate`.
pub const FORMAT: u32 = 1;

/// What the model is solved as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Analysis {
    /// 2D frames and trusses (line elements).
    #[default]
    Frame,
    /// Plane stress: thin plates loaded in their plane (uses the thickness).
    Stress,
    /// Plane strain: long bodies with the same section along their length.
    Strain,
    /// Steady heat conduction.
    Heat,
    /// Axisymmetric solids (0.2.1): a half-section drawn right of the y axis (x is the radius,
    /// y runs along the axis), turned a full circle about it. Loads and reactions are totals for
    /// the whole circle.
    Axi,
    /// 3D frames and trusses (0.2.4): members bend about both axes and twist; y is up.
    Space,
    /// 3D solids (0.3.0): the part drawn in the x-y plane, extruded along z by the thickness.
    Solid,
    /// Steady heat conduction in a 3D solid (0.3.4), extruded or revolved as a 3D solid is.
    SolidHeat,
}

impl Analysis {
    pub fn is_plane(self) -> bool {
        !self.is_frame()
    }
    /// Frames and trusses, in the plane or in space.
    pub fn is_frame(self) -> bool {
        matches!(self, Analysis::Frame | Analysis::Space)
    }
    /// 3D solids, for stress or heat.
    pub fn is_solid(self) -> bool {
        matches!(self, Analysis::Solid | Analysis::SolidHeat)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    /// Depth, for 3D frames (0.2.4); zero in the plane.
    #[serde(default)]
    pub z: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemberKind {
    /// Euler–Bernoulli beam: axial force, shear and bending.
    #[default]
    Beam,
    /// Truss bar: axial force only.
    Truss,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub id: u32,
    pub a: u32,
    pub b: u32,
    #[serde(default)]
    pub kind: MemberKind,
    pub section: u32,
    pub material: u32,
    /// 3D frames: the turn of the section about the member's axis (rad), from its local y axis
    /// lying as level as it can (0.2.4).
    #[serde(default)]
    pub roll: f64,
    /// Beams (0.3.3): a hinge at the start or end, where the member carries no bending moment.
    #[serde(default)]
    pub hinge: [bool; 2],
    /// 0.4.3: a member that only pulls (a slender brace, a cable) or only pushes (a strut
    /// resting on a bearing): it drops out of the solve when it would carry the other kind.
    #[serde(default, skip_serializing_if = "Only::is_both")]
    pub only: Only,
    /// Beams (0.4.5): rigid zones at the start and end (m), where the member runs inside a deep
    /// column or beam; the member bends only between them.
    #[serde(default, skip_serializing_if = "is_zero2")]
    pub offset: [f64; 2],
}

fn is_zero2(v: &[f64; 2]) -> bool {
    v[0] == 0.0 && v[1] == 0.0
}

/// What axial force a member can carry (0.4.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Only {
    #[default]
    Both,
    Tension,
    Compression,
}

impl Only {
    pub fn is_both(&self) -> bool {
        *self == Only::Both
    }
}

impl Node {
    /// Where the node is: (x, y, z).
    pub fn at(&self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
}

/// The distance between two points in space.
pub fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// A cross-section's shape; its properties come from `sections::props`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SectionShape {
    /// Solid rectangle b wide, h deep (h is in the plane of bending).
    Rect { b: f64, h: f64 },
    Circle { d: f64 },
    /// Circular tube: outside diameter and wall thickness.
    Tube { d: f64, t: f64 },
    /// Rectangular hollow section.
    Box { b: f64, h: f64, t: f64 },
    /// Doubly symmetric I: depth, flange width, web and flange thickness, and the root radius
    /// where web meets flange (0.3.3; 0 for welded sections).
    I {
        h: f64,
        b: f64,
        tw: f64,
        tf: f64,
        #[serde(default)]
        r: f64,
    },
    /// Channel (bending about its strong axis).
    Channel { h: f64, b: f64, tw: f64, tf: f64 },
    /// Equal or unequal angle, legs h (in the plane) and b, thickness t, bent about the axis parallel to b.
    Angle { h: f64, b: f64, t: f64 },
    /// Your own values: area, second moment of area and the distance to the extreme fibre; for
    /// 3D frames the second moment about the other axis and the torsion constant (zero: taken as
    /// for a round bar, iy = i and j = 2i).
    Custom {
        a: f64,
        i: f64,
        c: f64,
        #[serde(default)]
        iy: f64,
        #[serde(default)]
        j: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub id: u32,
    pub name: String,
    pub shape: SectionShape,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Material {
    pub id: u32,
    pub name: String,
    /// Young's modulus (Pa).
    pub e: f64,
    /// Poisson's ratio.
    pub nu: f64,
    /// Density (kg/m³).
    pub rho: f64,
    /// Yield strength (Pa); 0 = not known (no safety factor).
    pub fy: f64,
    /// Thermal conductivity (W/m·K).
    pub k: f64,
    /// Thermal expansion (1/K).
    pub alpha: f64,
    /// Specific heat (J/kg·K, 0.11.10): with the density, the heat a body stores as it warms (heat
    /// in time); 0 = not known (heat in time refuses the material).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cp: f64,
    /// Electrical conductivity (S/m, 0.11.13): current flow and Joule heating; 0 = not known.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sigma: f64,
    /// Relative permittivity ε/ε₀ (0.11.13): electrostatics; 0 = not known.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub eps_r: f64,
    /// Where the values come from.
    pub source: String,
    /// Plasticity (0.5.0): the slope of stress against plastic strain past yield (Pa); 0 for
    /// perfectly plastic. Used by large-deflection (nonlinear) steps on parts.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hardening: f64,
    /// Metal plasticity (0.11.7): the Johnson–Cook flow stress and kinematic hardening (back
    /// stresses); unset: yield strength and the straight hardening line, as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metal: Option<crate::solids::j2::Metal>,
    /// The elastic model (0.11.7): orthotropic, or a rubber model for large deformation; unset
    /// for isotropic Hooke's law with E and ν (`solids::elastic`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elastic: Option<crate::solids::elastic::Elastic>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

pub(crate) fn is_zero3(v: &[f64; 3]) -> bool {
    v.iter().all(|x| *x == 0.0)
}

impl Default for Material {
    fn default() -> Self {
        Material::steel(0)
    }
}

impl Material {
    pub fn steel(id: u32) -> Material {
        Material { id, name: "Structural steel S355".into(), e: 210e9, nu: 0.3, rho: 7850.0, fy: 355e6, k: 50.0, alpha: 12e-6, cp: 440.0, sigma: 0.0, eps_r: 0.0, source: "EN 1993-1-1 §3.2 (E, ν, α, density); EN 10025-2 (yield); EN 1993-1-2 §3.4.1.2 (specific heat at 20 °C, 439.8 J/kg·K)".into(), hardening: 0.0, metal: None, elastic: None }
    }
}

/// Plane geometry. Polygons are closed; segment i runs from pts[i] to pts[i+1] (the last back to
/// the first) and bulges into an arc when bulge[i] ≠ 0 (bulge = tan(θ/4), θ the arc's angle,
/// positive counter-clockwise, as in DXF).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Geom {
    Poly {
        pts: Vec<[f64; 2]>,
        #[serde(default)]
        bulge: Vec<f64>,
    },
    Circle { c: [f64; 2], r: f64 },
}

impl Geom {
    pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Geom {
        let (a, b) = (x0.min(x1), x0.max(x1));
        let (c, d) = (y0.min(y1), y0.max(y1));
        Geom::Poly { pts: vec![[a, c], [b, c], [b, d], [a, d]], bulge: vec![0.0; 4] }
    }
    /// Number of edges supports and loads can be put on.
    pub fn edges(&self) -> usize {
        match self {
            Geom::Poly { pts, .. } => pts.len(),
            Geom::Circle { .. } => 1,
        }
    }
    pub fn points_mut(&mut self) -> Vec<&mut [f64; 2]> {
        match self {
            Geom::Poly { pts, .. } => pts.iter_mut().collect(),
            Geom::Circle { c, .. } => vec![c],
        }
    }
    /// Signed area (positive counter-clockwise), arcs included.
    pub fn area(&self) -> f64 {
        match self {
            Geom::Circle { r, .. } => std::f64::consts::PI * r * r,
            Geom::Poly { pts, bulge } => {
                let n = pts.len();
                let mut a = 0.0;
                for i in 0..n {
                    let (p, q) = (pts[i], pts[(i + 1) % n]);
                    a += 0.5 * (p[0] * q[1] - q[0] * p[1]);
                    let b = bulge.get(i).copied().unwrap_or(0.0);
                    if b != 0.0 {
                        // The circular segment between the chord and the arc.
                        let th = 4.0 * b.atan();
                        let c = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
                        let r = c / (2.0 * (th / 2.0).sin().abs());
                        a += 0.5 * r * r * (th - th.sin());
                    }
                }
                a
            }
        }
    }
    /// The outline as points, arcs split so no piece is longer than `seg` (and at least `min`
    /// pieces per full circle). Edge i starts at index starts[i].
    pub fn outline(&self, seg: f64, min: usize) -> (Vec<[f64; 2]>, Vec<usize>) {
        match self {
            Geom::Circle { c, r } => {
                let n = ((2.0 * std::f64::consts::PI * r / seg).ceil() as usize).clamp(min.max(8), 4096);
                ((0..n).map(|i| { let t = i as f64 / n as f64 * std::f64::consts::TAU; [c[0] + r * t.cos(), c[1] + r * t.sin()] }).collect(), vec![0])
            }
            Geom::Poly { pts, bulge } => {
                let n = pts.len();
                let (mut out, mut starts) = (vec![], vec![]);
                for i in 0..n {
                    starts.push(out.len());
                    let (p, q) = (pts[i], pts[(i + 1) % n]);
                    out.push(p);
                    let b = bulge.get(i).copied().unwrap_or(0.0);
                    if b != 0.0 {
                        let (c, r, a0, th) = arc(p, q, b);
                        let k = ((r * th.abs() / seg).ceil() as usize).max(((th.abs() / std::f64::consts::TAU) * min as f64).ceil() as usize).clamp(2, 4096);
                        for j in 1..k {
                            let t = a0 + th * j as f64 / k as f64;
                            out.push([c[0] + r * t.cos(), c[1] + r * t.sin()]);
                        }
                    }
                }
                (out, starts)
            }
        }
    }
}

/// The arc of a bulged segment p→q: centre, radius, start angle and swept angle (signed).
pub fn arc(p: [f64; 2], q: [f64; 2], bulge: f64) -> ([f64; 2], f64, f64, f64) {
    let th = 4.0 * bulge.atan();
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let c = (dx * dx + dy * dy).sqrt();
    let r = c / (2.0 * (th / 2.0).sin()).abs();
    // Centre: from the chord's midpoint, along the chord's left normal by the signed distance.
    let d = c * 0.5 / (th / 2.0).tan();
    let (mx, my) = ((p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0);
    let (nx, ny) = (-dy / c, dx / c);
    let cen = [mx + nx * d, my + ny * d];
    let a0 = (p[1] - cen[1]).atan2(p[0] - cen[0]);
    (cen, r, a0, th)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub id: u32,
    pub name: String,
    /// A hole is cut out of the solid shapes it lies in.
    pub hole: bool,
    pub material: u32,
    pub geom: Geom,
    /// 3D frames (0.4.1): a plate, the shape drawn on a working plane at a depth; None for parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plate: Option<Plate>,
    /// Assemblies (0.6.0): the part whose sketch this shape is in (0: the model's own solid).
    #[serde(default, skip_serializing_if = "no_part")]
    pub part: u32,
}

fn no_part(v: &u32) -> bool {
    *v == 0
}

/// A part of an assembly (0.6.0): a sketch (the shapes whose `part` is this id) extruded along the
/// sketch's z by `depth`, or revolved about its y axis by `angle` (radians) when that is above
/// zero; one material; placed by turning it about x, then y, then z by `turn` (radians) and moving
/// it by `at` (m). Parts that touch are tied together where they touch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub id: u32,
    pub name: String,
    pub depth: f64,
    pub angle: f64,
    pub material: u32,
    pub at: [f64; 3],
    pub turn: [f64; 3],
    /// The part's element size (m); 0: the model's.
    pub size: f64,
    /// Where the sweep starts (0.6.3): along the sketch's z (m) for an extrusion, or the angle
    /// (radians) it starts from for a turned part; the sweep runs from `from` to `from` + its
    /// depth or angle. Negative: back from the sketch (reversed, or both ways).
    pub from: f64,
}

impl Default for Part {
    fn default() -> Self {
        Part { id: 0, name: String::new(), depth: 0.1, angle: 0.0, material: 0, at: [0.0; 3], turn: [0.0; 3], size: 0.0, from: 0.0 }
    }
}

impl Part {
    /// A point of the part's sketch space (x, y in the sketch, z along the extrusion) placed in
    /// the assembly.
    pub fn place(&self, p: [f64; 3]) -> [f64; 3] {
        let (sx, cx, sy, cy, sz, cz) = (self.turn[0].sin(), self.turn[0].cos(), self.turn[1].sin(), self.turn[1].cos(), self.turn[2].sin(), self.turn[2].cos());
        let a = [p[0], p[1] * cx - p[2] * sx, p[1] * sx + p[2] * cx];
        let b = [a[0] * cy + a[2] * sy, a[1], -a[0] * sy + a[2] * cy];
        let c = [b[0] * cz - b[1] * sz, b[0] * sz + b[1] * cz, b[2]];
        [c[0] + self.at[0], c[1] + self.at[1], c[2] + self.at[2]]
    }
}

impl Default for Shape {
    fn default() -> Self {
        Shape { id: 0, name: String::new(), hole: false, material: 0, geom: Geom::rect(0.0, 0.0, 1.0, 1.0), plate: None, part: 0 }
    }
}

/// The working planes of a 3D frame (as the window names them): Front (x across, y up, at a
/// depth z), Side (z across, y up, at a depth x), Plan (x across, −z up the screen, at a height y).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaneKind {
    Xy,
    Zy,
    Xz,
}

/// Where a plate lies and how thick it is (0.4.1).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plate {
    pub plane: PlaneKind,
    pub depth: f64,
    /// Thickness (m).
    pub t: f64,
}

impl Plate {
    /// A point (u, v) of the plane in 3D.
    pub fn at(&self, u: f64, v: f64) -> [f64; 3] {
        match self.plane {
            PlaneKind::Xy => [u, v, self.depth],
            PlaneKind::Zy => [self.depth, v, u],
            PlaneKind::Xz => [u, self.depth, -v],
        }
    }
    /// The plane's u and v directions in 3D.
    pub fn axes(&self) -> [[f64; 3]; 2] {
        match self.plane {
            PlaneKind::Xy => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            PlaneKind::Zy => [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
            PlaneKind::Xz => [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]],
        }
    }
    /// The axis the depth is measured along (a positive pressure pushes against it).
    pub fn across(&self) -> [f64; 3] {
        match self.plane {
            PlaneKind::Xy => [0.0, 0.0, 1.0],
            PlaneKind::Zy => [1.0, 0.0, 0.0],
            PlaneKind::Xz => [0.0, 1.0, 0.0],
        }
    }
    /// A 3D point's (u, v) on the plane and its distance off it.
    pub fn local(&self, p: [f64; 3]) -> ([f64; 2], f64) {
        match self.plane {
            PlaneKind::Xy => ([p[0], p[1]], p[2] - self.depth),
            PlaneKind::Zy => ([p[2], p[1]], p[0] - self.depth),
            PlaneKind::Xz => ([p[0], -p[2]], p[1] - self.depth),
        }
    }
}

/// Where a support or load acts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "lowercase")]
pub enum Target {
    Node { id: u32 },
    Member { id: u32 },
    /// Edge `edge` of shape `shape`.
    Edge { shape: u32, edge: u32 },
    /// A point of a plane solid (snapped to the nearest mesh node when solving).
    Point { x: f64, y: f64 },
    /// The whole model (gravity, heat generation).
    Body,
    /// 3D solids (0.3.0): the back face (z = 0) or the front face (z = thickness) of the extruded
    /// part; its side faces are its edges.
    End { front: bool },
    /// 3D solids (0.3.2): a line on the side face of edge `edge` of shape `shape`, a fraction `at`
    /// of the way through the thickness (or round the turn of a revolved part); for line supports.
    Line { shape: u32, edge: u32, at: f64 },
    /// 3D frames (0.4.1): the whole face of a plate (pressure on it).
    Plate { shape: u32 },
    /// Imported meshes (0.5.5): face `face` of the mesh's outer surface.
    Face { face: u32 },
    /// Assemblies (0.6.0): the back (start) or front (end) face of a part's extrusion or turn; its
    /// side faces are its sketch's edges (`Edge`).
    PartEnd { part: u32, front: bool },
    /// 0.10.14 (the standards review): a face the solid no longer has, by the name it had
    /// (`Body1/F3:side`). What was on it is kept, to be put on a face again or deleted; a solve
    /// refuses until then, and a new mesh puts it back if a face of that name comes back.
    Missing { name: String },
    /// 0.11.1: a named set (`Model::sets`): its faces by their lasting names on a meshed solid,
    /// or its nodes and members on a frame.
    Set { id: u32 },
    /// 0.11.1: a reference point (`Model::refs`), with six movements (three along, three turns),
    /// tied to its faces by a coupling.
    Ref { id: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SupportKind {
    /// No movement and, for beams, no rotation.
    Fixed,
    /// No movement; free to rotate.
    Pinned,
    /// Free to move along x (y held).
    RollerX,
    /// Free to move along y (x held).
    RollerY,
    /// Edges: the movement normal to the edge is held.
    Roller,
    /// Edges: a plane of symmetry (the normal movement is held).
    Symmetry,
    /// Springs to ground (N/m, N/m, N·m/rad); `kr` turns about z. 3D frames add z and the turns
    /// about x and y (0.2.4).
    Spring {
        kx: f64,
        ky: f64,
        kr: f64,
        #[serde(default)]
        kz: f64,
        #[serde(default)]
        krx: f64,
        #[serde(default)]
        kry: f64,
    },
    /// Heat: a fixed temperature (K).
    Temperature { t: f64 },
    /// Current flow and electrostatics (0.11.13): a fixed voltage (V); 0 V is ground. Acts only in
    /// an electric step (current flow, electrostatics, Joule heating).
    Voltage { v: f64 },
    /// 3D solids (0.3.2): hold the movements along the chosen global directions, the others free.
    /// 0.11.1: on a reference point also its turns about x, y and z.
    Hold {
        x: bool,
        y: bool,
        z: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        rx: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ry: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        rz: bool,
    },
}

impl SupportKind {
    /// Held along the chosen global directions (3D solids).
    pub fn hold(x: bool, y: bool, z: bool) -> SupportKind {
        SupportKind::Hold { x, y, z, rx: false, ry: false, rz: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Support {
    pub id: u32,
    pub at: Target,
    pub kind: SupportKind,
}

/// The direction of a distributed member load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    /// Global y (down is negative).
    #[default]
    Y,
    X,
    /// Perpendicular to the member (its local y).
    Local,
    /// Global z (3D frames).
    Z,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum LoadKind {
    /// Nodes and points: a force (N); fz in 3D frames.
    Force {
        fx: f64,
        fy: f64,
        #[serde(default)]
        fz: f64,
    },
    /// Nodes: a moment (N·m, counter-clockwise positive) about z; in 3D frames also about x and y
    /// (right-hand rule).
    Moment {
        m: f64,
        #[serde(default)]
        mx: f64,
        #[serde(default)]
        my: f64,
    },
    /// Members: load per length varying linearly from w1 at end a to w2 at end b (N/m).
    Dist { w1: f64, w2: f64, dir: Dir },
    /// Members (0.10.3): load per length over part of the member, linear from w1 at `from` to
    /// w2 at `to` (m from end a). With `projected`, a global load is per length of the member's
    /// projection across its direction (snow on a rafter), not per length of the member.
    Patch {
        w1: f64,
        w2: f64,
        dir: Dir,
        from: f64,
        to: f64,
        #[serde(default)]
        projected: bool,
    },
    /// Members (0.10.3): a force `f` (N) at `at` m from end a, in direction `dir`.
    Concentrated { f: f64, dir: Dir, at: f64 },
    /// Edges: pressure (Pa), positive pushing into the body.
    Pressure { p: f64 },
    /// Edges: a force spread along the edge; `total` = (fx, fy) is the whole force (N), else per length (N/m).
    Traction {
        fx: f64,
        fy: f64,
        total: bool,
        /// 3D solids (0.3.0): the force along z.
        #[serde(default)]
        fz: f64,
    },
    /// Edges (usually a hole): a pin bearing on it with the whole force (fx, fy) (N). The pin
    /// presses only where it pushes into the part, with a pressure that peaks in line with the
    /// force and falls as the cosine away from it (0.1.4).
    Bearing { fx: f64, fy: f64 },
    /// Body: a uniform change of temperature from the stress-free one (K): thermal stress in
    /// parts, thermal strain in members (0.2.0).
    Warming { dt: f64 },
    /// Body: gravity (m/s²), self-weight from the density.
    Gravity {
        gx: f64,
        gy: f64,
        #[serde(default)]
        gz: f64,
    },
    /// Edges: heat flux into the body (W/m²).
    Flux { q: f64 },
    /// Edges: convection to a fluid (W/m²·K, K).
    Convection { h: f64, t_inf: f64 },
    /// Body: heat generated per volume (W/m³).
    Heat { q: f64 },
    /// Edges and faces (0.11.13): an electric current (A) into the body, the whole current,
    /// spread evenly over the area. Acts only in current flow (and Joule heating).
    Current { i: f64 },
    /// Electrostatics (0.11.13): a surface charge on edges and faces (C/m²), or a charge density
    /// through the body (C/m³).
    Charge { q: f64 },
    /// Frames (0.4.2): a mass at a node (kg), for natural frequencies and dynamics. It is in
    /// every load case and is not scaled by combinations; it adds no weight to a static solve.
    /// 0.11.1: on a reference point of a meshed solid, a point mass whose centre is `offset` (m)
    /// from the point, with its own rotary inertia about its centre (kg·m², about x, y, z). On a
    /// solid it weighs m·g under gravity.
    Mass {
        m: f64,
        #[serde(default, skip_serializing_if = "is_zero3")]
        inertia: [f64; 3],
        #[serde(default, skip_serializing_if = "is_zero3")]
        offset: [f64; 3],
    },
    /// Frames (0.4.3): a support that moves by (dx, dy, dz) (m), the node held at that place in
    /// the directions its support holds.
    Settlement {
        dx: f64,
        dy: f64,
        #[serde(default)]
        dz: f64,
    },
    /// Meshed solids moving at the start of an explicit-dynamics step (0.9.0): the body's or a
    /// face's nodes start at this velocity (m/s), as a solid does when it hits something.
    Velocity {
        v: [f64; 3],
    },
    /// Faces of a meshed solid (0.7.7): a force (N) and a moment (N·m) acting at a point away
    /// from the face (a bracket's pin, a shaft's coupling), passed onto the face through a
    /// distributing coupling: the face takes a traction varying linearly over it whose resultant
    /// is the force, and whose moment about the face's centre is the moment plus the force's
    /// moment from the point. The face stays free to deform.
    Remote {
        /// The point (m).
        at: [f64; 3],
        /// The force (N).
        f: [f64; 3],
        /// The moment (N·m).
        #[serde(default)]
        m: [f64; 3],
    },
}

impl LoadKind {
    /// A point mass (kg) at a node, with no inertia of its own.
    pub fn mass(m: f64) -> LoadKind {
        LoadKind::Mass { m, inertia: [0.0; 3], offset: [0.0; 3] }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Load {
    pub id: u32,
    pub at: Target,
    pub kind: LoadKind,
    /// The load case it belongs to (0.3.3); one that does not exist means the first case.
    #[serde(default)]
    pub case: u32,
}

/// A design member (0.10.4): the real beam or column from end node `a` to end node `b`, made of
/// the members along the line between them (found again after every edit), with its restraints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignMember {
    pub id: u32,
    pub name: String,
    pub a: u32,
    pub b: u32,
    #[serde(default)]
    pub restraints: Vec<Restraint>,
}

/// The settings of the mechanics checks (0.10.4), typed by the user: no design code's numbers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckSettings {
    /// Effective length factor K: buckling length = K × the length between restraints.
    pub k: f64,
    /// Deflection limit: span over this ratio.
    pub span_ratio: f64,
    /// Storey drift limit, as a share of the storey height.
    pub drift: f64,
}
impl Default for CheckSettings {
    fn default() -> Self {
        Self { k: 1.0, span_ratio: 300.0, drift: 0.005 }
    }
}

/// Where a design member is braced (m from end a) and what the brace holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Restraint {
    pub at: f64,
    pub holds: Holds,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Holds {
    /// Sideways movement of the member (lateral).
    Sideways,
    /// Twisting.
    Twist,
    #[default]
    Both,
}
impl Holds {
    pub fn words(&self) -> &'static str {
        match self {
            Holds::Sideways => "sideways",
            Holds::Twist => "twisting",
            Holds::Both => "sideways and twisting",
        }
    }
}

/// A load case (0.3.3): a named set of loads (dead, imposed, wind, …).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Case {
    pub id: u32,
    pub name: String,
    /// For combinations by rule (0.10.3): permanent, variable, or left out.
    #[serde(default)]
    pub kind: CaseKind,
    /// A variable case's reduction factors, typed by the user (no design code's values are built
    /// in): ψ0 when it accompanies another variable case, ψ2 for its long-term part.
    #[serde(default = "one")]
    pub psi0: f64,
    #[serde(default = "one")]
    pub psi2: f64,
}
fn one() -> f64 {
    1.0
}
impl Default for Case {
    fn default() -> Self {
        Case { id: 0, name: String::new(), kind: CaseKind::Permanent, psi0: 1.0, psi2: 1.0 }
    }
}

/// How a load case enters combinations by rule (0.10.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaseKind {
    /// Always there (self-weight, finishes): γG in strength combinations.
    #[default]
    Permanent,
    /// Comes and goes (imposed, wind, snow): each leads in turn, the others accompany at ψ0.
    Variable,
    /// Not in generated combinations.
    Excluded,
}

/// The factors of combinations by rule (0.10.3), all typed by the user: the general
/// limit-state way of combining, without any design code's numbers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComboRule {
    /// Strength: permanent loads where they act against safety, and where they help it.
    pub g_unfav: f64,
    pub g_fav: f64,
    /// Strength: variable loads.
    pub q: f64,
    /// Which sets to make: strength, strength with the permanent loads favourable, service
    /// (characteristic), service (long-term).
    pub strength: bool,
    pub strength_fav: bool,
    pub service: bool,
    pub long_term: bool,
}
impl Default for ComboRule {
    fn default() -> Self {
        ComboRule { g_unfav: 1.0, g_fav: 1.0, q: 1.0, strength: true, strength_fav: false, service: true, long_term: false }
    }
}

/// A load combination (0.3.3): load cases times factors, added up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Combo {
    pub id: u32,
    pub name: String,
    pub parts: Vec<Factor>,
    /// Made by a rule (0.10.3): making them again replaces these, never the user's own.
    #[serde(default)]
    pub auto: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Factor {
    pub case: u32,
    pub f: f64,
}

/// Solver settings of a nonlinear step (0.10.3), typed by the user.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SolverSettings {
    /// Out-of-balance force over the load's size at which an increment has converged.
    pub tol: f64,
    /// The most iterations in one increment before it is cut.
    pub max_iter: u32,
    /// Past limit loads: the most increments before giving up on reaching the full load.
    pub max_increments: u32,
    /// The smallest increment, as a share of the first, before the solve stops.
    pub min_step: f64,
    /// Grow the increment again after an easy one.
    pub grow: bool,
}
impl Default for SolverSettings {
    fn default() -> Self {
        SolverSettings { tol: 1e-8, max_iter: 30, max_increments: 400, min_step: 1e-4, grow: true }
    }
}

/// How a step is solved (0.4.0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepKind {
    /// Small deflections: one linear solve.
    #[default]
    Linear,
    /// Large deflections and second-order (P-delta) effects: the load in increments, each
    /// corrected by Newton iterations.
    Newton,
    /// Large deflections, following the path past limit points (snap-through) by arc length.
    Arc,
    /// Dynamics (0.4.2): a response spectrum, the modes' peak responses combined (CQC or SRSS).
    Spectrum,
    /// Dynamics (0.4.2): a time history by direct integration (Newmark, average acceleration).
    History,
    /// Large deformation of 3D solids (0.5.2): rubber and large movements, every material a
    /// neo-Hookean solid, the load in increments.
    Large,
    /// Yielding with large movements of meshed solids (0.7.4): small strains, large rotations,
    /// each material's yield stress and hardening; loads and moved faces in increments (crushing,
    /// collapse).
    #[serde(rename = "largeplastic")]
    LargePlastic,
    /// Explicit dynamics of meshed solids (0.9.0): fast events (impact, a sudden load), stepped
    /// in time by central differences with lumped masses; the load follows `time` (its factor
    /// against time; none: on at once), solids may start moving (Velocity loads).
    Explicit,
    /// Heat in time (0.11.10): transient conduction from a starting temperature, stepped by the
    /// generalized trapezoidal rule (`theta`: 1 backward Euler, ½ Crank–Nicolson; Bathe §9.6) over
    /// `duration` in steps of `dt`; heat loads and fixed temperatures follow `time` (their factor
    /// against time, 1 held), `increments` the times kept. 2D heat, axisymmetric parts, meshed solids.
    #[serde(rename = "heattime")]
    HeatTime,
    /// Heat and stress together (0.11.10): heat in time as above, and at each time kept the
    /// temperatures drive a linear static stress solve (sequential, one way: the movements do not
    /// change the heat). Plane, axisymmetric parts and meshed solids.
    Coupled,
    /// Current flow (0.11.13): steady conduction of electricity, ∇·(σ∇V) = 0, with fixed voltages
    /// and currents into faces; voltage, current density, field, power, terminal currents and the
    /// resistance between two terminals. 2D and axisymmetric parts, meshed solids.
    Current,
    /// Electrostatics (0.11.13): ∇·(ε∇V) = −ρ with fixed voltages and charges; potential, field,
    /// flux density, energy and the capacitance between two conductors.
    Electrostatic,
    /// Joule heating (0.11.13, one way): current flow, then its power σ|∇V|² as the heat made
    /// in steady heat conduction, then (in a part or solid in stress) the thermal stress.
    Joule,
}

impl StepKind {
    /// The electric steps (0.11.13).
    pub fn is_electric(self) -> bool {
        matches!(self, StepKind::Current | StepKind::Electrostatic | StepKind::Joule)
    }
    /// Steps solved in time from a starting temperature (0.11.10).
    pub fn in_heat_time(self) -> bool {
        matches!(self, StepKind::HeatTime | StepKind::Coupled)
    }
}

/// An analysis step (0.4.0): a load, its factor, and how it is solved. Nonlinear steps carry on
/// from where the one before ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    pub id: u32,
    pub name: String,
    pub kind: StepKind,
    /// The load case or combination; None: the one chosen in the window (or every load).
    pub load: Option<crate::cases::Which>,
    /// The load is this many times the case or combination.
    pub factor: f64,
    /// Increments to apply it in (Newton), or the first increment's share (arc length).
    pub increments: u32,
    /// Pieces each beam is cut into, so it can bend and turn along its length.
    pub pieces: u32,
    /// The node whose movement the load–deflection curve follows; None: the one that moves most.
    pub monitor: Option<u32>,
    /// Dynamics (0.4.2). The direction of the ground's shaking (a unit vector: x, y or z).
    pub along: [f64; 3],
    /// The design spectrum: (period s, spectral acceleration m/s²) points, straight between.
    pub spectrum: Vec<[f64; 2]>,
    /// Damping ratio of every mode (0.05: 5 %).
    pub damping: f64,
    /// Modes in a spectrum analysis.
    pub modes: u32,
    /// Combine modes by CQC (true) or SRSS (false).
    pub cqc: bool,
    /// Time history: (time s, value) points, straight between: the factor on the load, or the
    /// ground's acceleration (m/s²) when `ground`.
    pub time: Vec<[f64; 2]>,
    pub ground: bool,
    /// Time step and length of a time history (s).
    pub dt: f64,
    pub duration: f64,
    /// How the nonlinear solver works (0.10.3); None: its usual settings.
    #[serde(default)]
    pub solver: Option<SolverSettings>,
    /// Heat in time (0.11.10): the weight of the end of each time step, from ½ (Crank–Nicolson,
    /// second order) to 1 (backward Euler, first order, no oscillation).
    pub theta: f64,
    /// Heat in time (0.11.10): the starting temperature everywhere (K); None: the stress-free
    /// temperature.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
}

impl Default for Step {
    fn default() -> Self {
        Step {
            id: 0,
            name: String::new(),
            kind: StepKind::Newton,
            load: None,
            factor: 1.0,
            increments: 10,
            pieces: 10,
            monitor: None,
            along: [1.0, 0.0, 0.0],
            spectrum: vec![[0.0, 2.5], [0.5, 2.5], [4.0, 0.3125]],
            damping: 0.05,
            modes: 12,
            cqc: true,
            time: vec![[0.0, 1.0], [10.0, 1.0]],
            ground: false,
            dt: 0.01,
            duration: 2.0,
            solver: None,
            theta: 1.0,
            start: None,
        }
    }
}

/// Contact (0.8.0): two faces of meshed solids that may touch: where they press they push each
/// other apart, never pull, and slide along each other held back by friction (Coulomb, the
/// coefficient `friction`; 0 for none). The nodes of face `a` are kept out of face `b`: give `a`
/// the finer of the two.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub id: u32,
    pub a: Target,
    pub b: Target,
    #[serde(default)]
    pub friction: f64,
}

/// A named set (0.11.1): faces of a meshed solid kept by their lasting names (`Body1/F2:top`),
/// so the set finds its faces again after every new mesh or change of the design, or nodes and
/// members of a frame by id. A face split by an edit is covered by every piece of it (the pieces'
/// names start with the old name and `#`); a name no face has is reported, never moved to another
/// face (Kripac 1997; Capoyleas, Chen and Hoffmann 1996: names follow how a face was made).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamedSet {
    pub id: u32,
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<u32>,
}

/// How a reference point is tied to its faces (0.11.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Coupling {
    /// Kinematic: every node of the faces moves with the point as one rigid body,
    /// u_i = u_R + θ_R × (X_i − X_R).
    #[default]
    Rigid,
    /// Distributing: the point moves as the faces do on average (the weighted least-squares
    /// rigid fit to their movements); its force and moment are spread over the faces, which stay
    /// free to deform.
    Distributing,
}

/// A reference point (0.11.1): a point at `at` (m) with six movements, tied to the faces of
/// `on` (a face, or a set of faces) by a coupling. Supports, forces, moments, point masses and
/// springs go on it (`Target::Ref`); its reactions are reported at it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RefPoint {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    pub at: [f64; 3],
    pub on: Target,
    #[serde(default)]
    pub coupling: Coupling,
}

/// A beam between two reference points (0.11.11): a straight Euler–Bernoulli beam with the
/// section and material given (axial, torsion, bending both ways; local axes as a 3D frame
/// member's, turned by `roll`), joined to the points' six movements. A point tied to a face of the
/// meshed solid joins the beam to the solid through its coupling; a free point (`on`: the body)
/// is the beam's own node, to load or hold. Small movements.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Beam {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    pub a: u32,
    pub b: u32,
    pub section: u32,
    pub material: u32,
    #[serde(default)]
    pub roll: f64,
}

/// A spring and dashpot (0.11.1) from reference point `a` to the ground (`b` = 0) or to
/// reference point `b`. To the ground: stiffness `k` (N/m along x, y, z; N·m/rad about x, y, z)
/// and damping `c` (N·s/m; N·m·s/rad) in each direction. Between two points apart, it pulls along
/// the line between them: `k[0]` and `c[0]` only; between two points at one place (a bushing),
/// in each direction. Small movements (the line's direction is fixed).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spring {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    pub a: u32,
    #[serde(default)]
    pub b: u32,
    #[serde(default)]
    pub k: [f64; 6],
    #[serde(default)]
    pub c: [f64; 6],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Refine {
    pub at: Target,
    /// Element size near the target (m).
    pub size: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeshSettings {
    /// Global element size (m); 0 = automatic (about 1/20 of the model's size).
    pub size: f64,
    /// 2 = quadratic 6-node triangles, 1 = linear 3-node triangles.
    pub order: u8,
    /// The smallest angle refinement aims for (degrees).
    pub min_angle: f64,
    pub refine: Vec<Refine>,
    /// 3D solids: layers of elements through the thickness; 0 = automatic.
    pub layers: u32,
    /// 0.11.2: modelled solids meshed in hexahedra (mapped) rather than tetrahedra; `order` says
    /// 8- or 20-node (4- or 10-node tetrahedra).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hex: bool,
    /// 0.11.4: counts or sizes on edges of the modelled solids, by the edges' lasting names, for
    /// the hex mesher (kept when the solids are meshed again).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub seeds: Vec<Seed>,
    /// 0.11.4: which mesher makes hexahedra: Datum Mesh's own (mapped and swept), or Gmsh's
    /// transfinite mapping (kept for comparing the two; not offered in the menu).
    #[serde(skip_serializing_if = "HexMesher::is_datum")]
    pub hex_mesher: HexMesher,
    /// 0.11.5: Element Type Automatic for modelled solids: bricks where Datum Mesh's mesher maps
    /// or sweeps the solid, else tetrahedra, saying why (`hex` is then not used). New models
    /// start with it; files from before keep what they say (no field: as `hex` says).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// 0.11.5: how long Gmsh may take on one meshing job (s) before it is stopped; 0: the
    /// default, [`GMSH_LIMIT`].
    #[serde(skip_serializing_if = "is_zero")]
    pub gmsh_limit: f64,
    /// 0.11.9: refine the mesh by itself to a target estimated error (2D parts in stress); None:
    /// mesh once, as set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adapt: Option<Adapt>,
    /// 0.11.11: mixed u–p or displacement elements (`solids::mixed`); Automatic: mixed where a
    /// material in use is nearly incompressible (ν ≥ 0.49).
    #[serde(skip_serializing_if = "crate::solids::mixed::Formulation::is_auto")]
    pub formulation: crate::solids::mixed::Formulation,
}

/// 0.11.9: Refine to a Target Error: remesh from each element's estimated error until the whole
/// result's error is at most `target` (a fraction: 0.05 is 5 %), in at most `passes` solves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Adapt {
    pub target: f64,
    pub passes: u32,
}

impl Adapt {
    /// The target and the passes as the solve uses them: 0.5 % to 50 %, 1 to 10 solves.
    pub fn bounded(&self) -> (f64, usize) {
        let t = if self.target.is_finite() { self.target.clamp(0.005, 0.5) } else { 0.05 };
        (t, (self.passes as usize).clamp(1, 10))
    }
}

/// 0.11.5: Gmsh's time limit (s) when the mesh settings give none: ten minutes.
pub const GMSH_LIMIT: f64 = 600.0;

impl MeshSettings {
    /// Gmsh's time limit for one job (s).
    pub fn gmsh_limit(&self) -> f64 {
        if self.gmsh_limit.is_finite() && self.gmsh_limit > 0.0 { self.gmsh_limit } else { GMSH_LIMIT }
    }
}

/// A seed on an edge of a modelled solid (0.11.4): a count of elements along it (kept as it is),
/// or an element size along it (a target), by the edge's lasting name (`Body1/F2:top|F2:side:l1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seed {
    pub edge: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// Element size along the edge (m).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
}

/// Who makes hexahedra (0.11.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HexMesher {
    #[default]
    Datum,
    Gmsh,
}

impl HexMesher {
    pub fn is_datum(&self) -> bool {
        *self == HexMesher::Datum
    }
}

impl Default for MeshSettings {
    fn default() -> Self {
        MeshSettings { size: 0.0, order: 2, min_angle: 25.0, refine: vec![], layers: 0, hex: false, seeds: vec![], hex_mesher: HexMesher::Datum, auto: false, gmsh_limit: 0.0, adapt: None, formulation: Default::default() }
    }
}

/// A display group (0.10.21): its name, the pieces it shows (solids by name, materials as `#id`;
/// empty: every piece), and a box the drawing is limited to (its two opposite corners, in m).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DisplayGroup {
    pub name: String,
    #[serde(default)]
    pub show: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<[[f64; 3]; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    pub format: u32,
    pub name: String,
    pub notes: String,
    pub analysis: Analysis,
    /// Display units: "SI" (mm, kN, MPa) or "US" (in, kip, ksi).
    pub units: String,
    /// Snap step on the canvas (m).
    pub grid: f64,
    /// Plane-stress thickness (m); plane strain uses 1 m.
    pub thickness: f64,
    /// 3D solids (0.3.2): 0 to extrude the section by the thickness, or the angle (radians, up to
    /// 2π) to revolve it through about the y axis (the section drawn right of the axis).
    pub revolve: f64,
    /// The temperature at which the part is free of thermal stress (K), for thermal stress.
    pub t_ref: f64,
    pub nodes: Vec<Node>,
    pub members: Vec<Member>,
    pub shapes: Vec<Shape>,
    pub sections: Vec<Section>,
    pub materials: Vec<Material>,
    pub supports: Vec<Support>,
    pub loads: Vec<Load>,
    pub mesh: MeshSettings,
    /// Load cases and combinations (0.3.3). No cases: every load is in one case.
    pub cases: Vec<Case>,
    pub combos: Vec<Combo>,
    /// The last rule combinations were made by (0.10.3), for the dialog to start from.
    #[serde(default)]
    pub combo_rule: Option<ComboRule>,
    /// The mechanics checks' settings (0.10.4).
    #[serde(default)]
    pub check_settings: CheckSettings,
    /// Analysis steps (0.4.0), run in order. None: one linear static step.
    #[serde(default)]
    pub steps: Vec<Step>,
    /// 3D frames (0.4.4): every floor (the nodes at one height above the lowest) moves as one
    /// rigid plate in its own plane: x and z together, turning about y together.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rigid_floors: bool,
    /// Frames (0.10.24): beams bend with shear deformation too (Timoshenko), from their sections'
    /// shear areas; off, they are Euler–Bernoulli beams, as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shear: bool,
    /// What the model is, as chosen on the New study page (0.6.0): "truss" marks a 2D frame drawn
    /// as a truss (bars by default); empty for the rest, which their analysis says.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub study: String,
    /// 3D solids (0.5.5): a tetrahedral mesh read from a mesher; when present it is the solid (the
    /// shapes and their sweep are not used).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<Box<crate::solids::tet::TetMesh>>,
    /// Assemblies (0.6.0): the parts of a 3D solid model; empty for a single swept solid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    /// Contact between faces of meshed solids (0.8.0).
    pub contacts: Vec<Contact>,
    /// 0.10.14: a material for a modelled solid by its name (`Body2`), kept when the solids are
    /// meshed again; a solid not listed takes the mesh's material.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body_mats: Vec<(String, u32)>,
    /// Design members (0.10.4): chains of members checked as one beam or column.
    #[serde(default)]
    pub design_members: Vec<DesignMember>,
    /// Display groups (0.10.21): named sets of the pieces shown in the results. Only how the
    /// results are looked at: they change nothing that is solved.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub display_groups: Vec<DisplayGroup>,
    /// 0.11.1: named sets of faces (by name), nodes or members.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<NamedSet>,
    /// 0.11.1: reference points tied to faces of a meshed solid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<RefPoint>,
    /// 0.11.1: springs and dashpots on reference points.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub springs: Vec<Spring>,
    /// 0.11.11: beams between reference points (beams joined to a meshed solid).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beams: Vec<Beam>,
    /// 0.11.6: what was dropped or changed when a damaged file was opened. Nothing is solved
    /// until the repairs are accepted (`Op::AcceptRepairs`); kept in the file until then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repairs: Vec<String>,
    /// The next free id (ids are unique across every kind of item).
    pub next: u32,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            format: FORMAT,
            name: "Untitled".into(),
            notes: String::new(),
            analysis: Analysis::Frame,
            units: "SI".into(),
            grid: 0.5,
            thickness: 0.01,
            revolve: 0.0,
            t_ref: 293.15,
            nodes: vec![],
            members: vec![],
            shapes: vec![],
            sections: vec![],
            materials: vec![],
            supports: vec![],
            loads: vec![],
            mesh: MeshSettings::default(),
            cases: vec![],
            combos: vec![],
            combo_rule: None,
            check_settings: CheckSettings::default(),
            steps: vec![],
            rigid_floors: false,
            shear: false,
            study: String::new(),
            volume: None,
            parts: vec![],
            contacts: vec![],
            body_mats: vec![],
            design_members: vec![],
            display_groups: vec![],
            sets: vec![],
            refs: vec![],
            springs: vec![],
            beams: vec![],
            repairs: vec![],
            next: 1,
        }
    }
}

impl Model {
    /// Whether anything in the model is made of material `id`: a member, a shape, a part or the
    /// meshed solid (0.11.7; an unused material does not stop a solve it could not take).
    pub fn uses_material(&self, id: u32) -> bool {
        self.members.iter().any(|x| x.material == id)
            || self.shapes.iter().any(|x| !x.hole && x.material == id)
            || self.parts.iter().any(|x| x.material == id)
            || self.volume.as_ref().is_some_and(|v| if v.mats.is_empty() { v.material == id } else { v.mats.contains(&id) })
    }

    /// A new, empty model with one material (structural steel) and, for frames, one section.
    pub fn new(analysis: Analysis) -> Model {
        let mut m = Model { analysis, ..Default::default() };
        m.materials.push(Material::steel(1));
        m.sections.push(Section { id: 2, name: "I 300 × 150".into(), shape: SectionShape::I { h: 0.3, b: 0.15, tw: 0.0071, tf: 0.0107, r: 0.0 } });
        m.next = 3;
        // 0.11.5: new models choose their solids' elements (Mesh › Element Type, Automatic).
        m.mesh.auto = true;
        if analysis.is_plane() {
            m.grid = 0.005;
            m.name = "Untitled part".into();
        } else {
            m.name = "Untitled frame".into();
        }
        m
    }

    /// The load case a load is in: its own if it exists, else the first.
    pub fn case_of(&self, l: &Load) -> u32 {
        if self.cases.iter().any(|c| c.id == l.case) {
            l.case
        } else {
            self.cases.first().map_or(0, |c| c.id)
        }
    }

    pub fn max_id(&self) -> u32 {
        self.nodes.iter().map(|x| x.id)
            .chain(self.members.iter().map(|x| x.id))
            .chain(self.shapes.iter().map(|x| x.id))
            .chain(self.sections.iter().map(|x| x.id))
            .chain(self.materials.iter().map(|x| x.id))
            .chain(self.supports.iter().map(|x| x.id))
            .chain(self.cases.iter().map(|x| x.id))
            .chain(self.combos.iter().map(|x| x.id))
            .chain(self.steps.iter().map(|x| x.id))
            .chain(self.parts.iter().map(|x| x.id))
            .chain(self.loads.iter().map(|x| x.id))
            .chain(self.sets.iter().map(|x| x.id))
            .chain(self.refs.iter().map(|x| x.id))
            .chain(self.springs.iter().map(|x| x.id))
            .chain(self.beams.iter().map(|x| x.id))
            .max()
            .unwrap_or(0)
    }

    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn shape(&self, id: u32) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }
    pub fn material(&self, id: u32) -> Option<&Material> {
        self.materials.iter().find(|s| s.id == id)
    }
    pub fn section(&self, id: u32) -> Option<&Section> {
        self.sections.iter().find(|s| s.id == id)
    }
    /// A member's length (m), from its end nodes.
    pub fn member_length(&self, id: u32) -> Option<f64> {
        let mb = self.members.iter().find(|m| m.id == id)?;
        let (a, b) = (self.node(mb.a)?, self.node(mb.b)?);
        Some(((b.x - a.x).powi(2) + (b.y - a.y).powi(2) + (b.z - a.z).powi(2)).sqrt())
    }

    /// The extent of everything drawn: (x0, y0, x1, y1), or None for an empty model.
    pub fn bounds(&self) -> Option<[f64; 4]> {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut add = |x: f64, y: f64| {
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        };
        for n in &self.nodes {
            add(n.x, n.y);
        }
        for s in &self.shapes {
            match &s.geom {
                Geom::Circle { c, r } => {
                    add(c[0] - r, c[1] - r);
                    add(c[0] + r, c[1] + r);
                }
                g => {
                    for p in g.outline(f64::INFINITY, 16).0 {
                        add(p[0], p[1]);
                    }
                }
            }
        }
        b[0].is_finite().then_some(b)
    }

    /// Everything that must hold for a model to be usable; edits are refused if they break it.
    pub fn check(&self) -> Result<(), String> {
        let fin = |v: f64, what: &str| if v.is_finite() { Ok(()) } else { Err(format!("{what} must be a number.")) };
        let pos = |v: f64, what: &str| if v.is_finite() && v > 0.0 { Ok(()) } else { Err(format!("{what} must be greater than zero.")) };
        let mut ids = std::collections::HashSet::new();
        for id in self.nodes.iter().map(|x| x.id).chain(self.members.iter().map(|x| x.id)).chain(self.shapes.iter().map(|x| x.id)).chain(self.sections.iter().map(|x| x.id)).chain(self.materials.iter().map(|x| x.id)).chain(self.supports.iter().map(|x| x.id)).chain(self.loads.iter().map(|x| x.id)).chain(self.cases.iter().map(|x| x.id)).chain(self.combos.iter().map(|x| x.id)).chain(self.steps.iter().map(|x| x.id)).chain(self.parts.iter().map(|x| x.id)).chain(self.sets.iter().map(|x| x.id)).chain(self.refs.iter().map(|x| x.id)).chain(self.springs.iter().map(|x| x.id)).chain(self.beams.iter().map(|x| x.id)) {
            if id == 0 || !ids.insert(id) {
                return Err("Two items share an id.".into());
            }
        }
        if self.next <= self.max_id() {
            return Err("The id counter is behind.".into());
        }
        if let Some(v) = &self.volume {
            crate::solids::tet::valid(v)?;
            // 0.11.3: every material the mesh names exists (no quiet stand-in).
            if let Some(id) = crate::solids::tet::missing_material(self, v) {
                return Err(format!("The mesh's material {id} does not exist: choose one under Material of the mesh (the model's settings)."));
            }
        }
        if let Some((b, _)) = self.body_mats.iter().find(|(_, id)| !self.materials.iter().any(|x| x.id == *id)) {
            return Err(format!("{b}'s material does not exist."));
        }
        pos(self.grid, "The grid step")?;
        pos(self.thickness, "The thickness")?;
        if !(self.revolve.is_finite() && (0.0..=std::f64::consts::TAU + 1e-9).contains(&self.revolve)) {
            return Err("A revolved part turns through 0 to 360°.".into());
        }
        fin(self.t_ref, "The stress-free temperature")?;
        if self.mesh.size < 0.0 || !self.mesh.size.is_finite() {
            return Err("The element size must be zero (automatic) or more.".into());
        }
        if !(1..=2).contains(&self.mesh.order) {
            return Err("Elements are linear (1) or quadratic (2).".into());
        }
        if !(5.0..=33.0).contains(&self.mesh.min_angle) {
            return Err("The minimum angle must be between 5° and 33°.".into());
        }
        // 0.11.4: a seed is one count (1 or more) or one size (above zero) on a named edge, once.
        for (i, sd) in self.mesh.seeds.iter().enumerate() {
            if sd.edge.trim().is_empty() {
                return Err("A seed needs the name of its edge.".into());
            }
            match (sd.count, sd.size) {
                (Some(n), None) if (1..=10_000).contains(&n) => {}
                (None, Some(h)) if h.is_finite() && h > 0.0 => {}
                (Some(_), None) => return Err(format!("The seed on {} needs a count from 1 to 10 000.", sd.edge)),
                (None, Some(_)) => return Err(format!("The seed on {} needs a size above zero.", sd.edge)),
                _ => return Err(format!("The seed on {} is a count or a size, one of the two.", sd.edge)),
            }
            if self.mesh.seeds[..i].iter().any(|o| o.edge == sd.edge) {
                return Err(format!("{} has two seeds: keep one.", sd.edge));
            }
        }
        for p in &self.parts {
            if !(p.depth.is_finite() && p.angle.is_finite() && p.from.is_finite() && p.size.is_finite() && p.size >= 0.0 && p.at.iter().chain(&p.turn).all(|v| v.is_finite())) {
                return Err("A part's size, turn and place need numbers.".into());
            }
            if p.angle <= 0.0 && p.depth <= 0.0 {
                return Err(format!("{} needs a depth to extrude its sketch by, or an angle to turn it through.", p.name));
            }
            if p.angle > std::f64::consts::TAU + 1e-9 {
                return Err("A part turns through a full turn at most.".into());
            }
            if !self.materials.iter().any(|x| x.id == p.material) {
                return Err(format!("{}'s material does not exist.", p.name));
            }
        }
        for s in &self.shapes {
            if s.part != 0 && !self.parts.iter().any(|p| p.id == s.part) {
                return Err("A shape is in a part that does not exist.".into());
            }
        }
        for st in &self.steps {
            fin(st.factor, "A step's load factor")?;
            if !(1..=1000).contains(&st.increments) {
                return Err("A step has 1 to 1 000 increments.".into());
            }
            if !(1..=200).contains(&st.pieces) {
                return Err("Beams are cut into 1 to 200 pieces in a step.".into());
            }
            if let Some(s) = &st.solver {
                if !(s.tol.is_finite() && s.tol > 0.0 && s.tol < 1.0) {
                    return Err("The solver's tolerance is a small positive number, such as 1e-8.".into());
                }
                if !(1..=1000).contains(&s.max_iter) || !(1..=100_000).contains(&s.max_increments) {
                    return Err("The solver takes 1 to 1 000 iterations per increment and 1 to 100 000 increments.".into());
                }
                if !(s.min_step.is_finite() && s.min_step > 0.0 && s.min_step <= 1.0) {
                    return Err("The smallest increment is a share of the first, more than 0 and at most 1.".into());
                }
            }
            if !(st.damping.is_finite() && (0.0..1.0).contains(&st.damping)) {
                return Err("Damping is a ratio from 0 to under 1 (0.05 is 5 %).".into());
            }
            if !(1..=100).contains(&st.modes) {
                return Err("A spectrum step uses 1 to 100 modes.".into());
            }
            if !st.along.iter().all(|v| v.is_finite()) || st.along.iter().map(|v| v * v).sum::<f64>() < 1e-12 {
                return Err("The direction of shaking needs a size.".into());
            }
            for p in st.spectrum.iter().chain(st.time.iter()) {
                if !(p[0].is_finite() && p[1].is_finite() && p[0] >= 0.0) {
                    return Err("Spectrum and time points need numbers, times and periods from zero up.".into());
                }
            }
            if st.spectrum.windows(2).any(|w| w[1][0] <= w[0][0]) || st.time.windows(2).any(|w| w[1][0] <= w[0][0]) {
                return Err("Spectrum periods and times must rise from one point to the next.".into());
            }
            if !(st.dt.is_finite() && st.dt > 0.0 && st.duration.is_finite() && st.duration > 0.0) || st.duration / st.dt > 200_000.0 {
                return Err("A time history needs a time step and a length above zero, and at most 200 000 steps.".into());
            }
            if !(st.theta.is_finite() && (0.5..=1.0).contains(&st.theta)) {
                return Err("Heat in time weighs the end of each time step from 0.5 (Crank–Nicolson) to 1 (backward Euler).".into());
            }
            if st.start.is_some_and(|t| !(t.is_finite() && t > 0.0)) {
                return Err("The starting temperature is above absolute zero.".into());
            }
        }
        for r in &self.mesh.refine {
            pos(r.size, "A local element size")?;
            self.target_ok(&r.at)?;
        }
        for c in &self.contacts {
            if !matches!(c.a, Target::Face { .. } | Target::Missing { .. }) || !matches!(c.b, Target::Face { .. } | Target::Missing { .. }) || c.a == c.b {
                return Err("Contact is between two different faces of a meshed solid.".into());
            }
            self.target_ok(&c.a)?;
            self.target_ok(&c.b)?;
            if !(c.friction.is_finite() && c.friction >= 0.0 && c.friction <= 5.0) {
                return Err("A friction coefficient is between 0 and 5.".into());
            }
        }
        // 0.11.1: named sets, reference points and springs.
        let mut names = std::collections::HashSet::new();
        for st in &self.sets {
            if st.name.trim().is_empty() || !names.insert(st.name.trim().to_lowercase()) {
                return Err("Each set needs a name of its own.".into());
            }
            if !(self.analysis.is_frame() || self.analysis.is_solid()) {
                return Err("Sets are for frames and 3D solids in this release.".into());
            }
            if !st.faces.is_empty() && !self.analysis.is_solid() {
                return Err("Sets of faces belong to 3D solids.".into());
            }
            if (!st.nodes.is_empty() || !st.members.is_empty()) && !self.analysis.is_frame() {
                return Err("Sets of nodes and members belong to frames.".into());
            }
            if st.faces.iter().any(|f| f.trim().is_empty()) {
                return Err("A face in a set needs its name.".into());
            }
            if st.nodes.iter().any(|n| self.node(*n).is_none()) || st.members.iter().any(|b| !self.members.iter().any(|x| x.id == *b)) {
                return Err("A set holds a node or member that does not exist.".into());
            }
        }
        for r in &self.refs {
            if self.analysis != Analysis::Solid {
                return Err("Reference points belong to 3D solids.".into());
            }
            if !r.at.iter().all(|v| v.is_finite()) {
                return Err("A reference point needs numbers for where it is.".into());
            }
            match &r.on {
                Target::Face { .. } | Target::Missing { .. } => {}
                // 0.11.11: a free point, the node of beams.
                Target::Body => continue,
                Target::Set { id } if self.sets.iter().any(|x| x.id == *id && x.nodes.is_empty() && x.members.is_empty()) => {}
                _ => return Err("A reference point is tied to a face, or to a set of faces.".into()),
            }
            self.target_ok(&r.on)?;
        }
        for sp in &self.springs {
            let (Some(a), b) = (self.refs.iter().find(|r| r.id == sp.a), self.refs.iter().find(|r| r.id == sp.b)) else { return Err("A spring starts at a reference point that does not exist.".into()) };
            if sp.b != 0 && (b.is_none() || sp.b == sp.a) {
                return Err("A spring joins a reference point to the ground or to another reference point.".into());
            }
            if !sp.k.iter().chain(&sp.c).all(|v| v.is_finite() && *v >= 0.0) {
                return Err("Spring stiffnesses and damping must be zero or more.".into());
            }
            if sp.k.iter().chain(&sp.c).all(|v| *v == 0.0) {
                return Err("A spring needs a stiffness or a damping.".into());
            }
            if let Some(b) = b {
                if dist3(a.at, b.at) > crate::doc::SAME && sp.k[1..].iter().chain(&sp.c[1..]).any(|v| *v != 0.0) {
                    return Err("A spring between two points apart acts along the line between them: give only its stiffness and damping along the line.".into());
                }
            }
        }
        for b in &self.beams {
            let (Some(pa), Some(pb)) = (self.refs.iter().find(|r| r.id == b.a), self.refs.iter().find(|r| r.id == b.b)) else { return Err("A beam joins two reference points that exist.".into()) };
            if dist3(pa.at, pb.at) <= crate::doc::SAME {
                return Err("A beam's two points must be apart.".into());
            }
            if !self.sections.iter().any(|x| x.id == b.section) {
                return Err("A beam's section does not exist (Properties › Sections).".into());
            }
            if !self.materials.iter().any(|x| x.id == b.material) {
                return Err("A beam's material does not exist.".into());
            }
            if !b.roll.is_finite() {
                return Err("A beam's roll must be a number.".into());
            }
        }
        if self.units != "SI" && self.units != "US" {
            return Err("Units are SI or US.".into());
        }
        if self.materials.is_empty() {
            return Err("A model needs at least one material.".into());
        }
        let mut cells: std::collections::HashMap<(i64, i64, i64), Vec<[f64; 3]>> = std::collections::HashMap::new();
        let c = crate::doc::SAME * 4.0;
        for n in &self.nodes {
            fin(n.x, "A node's x")?;
            fin(n.y, "A node's y")?;
            fin(n.z, "A node's z")?;
            let k = ((n.x / c).floor() as i64, (n.y / c).floor() as i64, (n.z / c).floor() as i64);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if cells.get(&(k.0 + dx, k.1 + dy, k.2 + dz)).is_some_and(|v| v.iter().any(|p| dist3(*p, n.at()) < crate::doc::SAME)) {
                            return Err("Two nodes would be at the same place.".into());
                        }
                    }
                }
            }
            cells.entry(k).or_default().push(n.at());
        }
        for mt in &self.materials {
            pos(mt.e, &format!("{}: Young's modulus", mt.name))?;
            if !(mt.nu > -1.0 && mt.nu < 0.5) {
                return Err(format!("{}: Poisson's ratio must be between −1 and 0.5.", mt.name));
            }
            for (v, w) in [(mt.rho, "density"), (mt.fy, "yield strength"), (mt.k, "conductivity"), (mt.cp, "specific heat"), (mt.hardening, "hardening"), (mt.sigma, "electrical conductivity"), (mt.eps_r, "relative permittivity")] {
                if !(v.is_finite() && v >= 0.0) {
                    return Err(format!("{}: the {w} must be zero or more.", mt.name));
                }
            }
            fin(mt.alpha, "Thermal expansion")?;
            if let Some(me) = &mt.metal {
                me.check().map_err(|e| format!("{}: {e}", mt.name))?;
            }
            if let Some(x) = &mt.elastic {
                x.check().map_err(|e| format!("{}: {e}.", mt.name))?;
                if mt.metal.is_some() {
                    return Err(format!("{}: the metal plasticity models (Yielding tab) work with isotropic elasticity only; set Elastic › Model to Isotropic or clear the metal model.", mt.name));
                }
            }
        }
        for s in &self.sections {
            crate::sections::props(&s.shape).map_err(|e| format!("{}: {e}", s.name))?;
        }
        let mut pairs = std::collections::HashSet::new();
        let at: std::collections::HashMap<u32, &Node> = self.nodes.iter().map(|n| (n.id, n)).collect();
        for mb in &self.members {
            let (Some(a), Some(b)) = (at.get(&mb.a), at.get(&mb.b)) else { return Err("A member ends at a node that does not exist.".into()) };
            fin(mb.roll, "A member's roll")?;
            if mb.a == mb.b || dist3(a.at(), b.at()) <= 0.0 {
                return Err("A member must join two nodes at different places.".into());
            }
            if !pairs.insert((mb.a.min(mb.b), mb.a.max(mb.b))) {
                return Err("There is already a member between these nodes.".into());
            }
            self.section(mb.section).ok_or("A member uses a section that does not exist.")?;
            self.material(mb.material).ok_or("A member uses a material that does not exist.")?;
        }
        for s in &self.shapes {
            self.material(s.material).ok_or("A shape uses a material that does not exist.")?;
            if let Some(p) = &s.plate {
                pos(p.t, "A plate's thickness")?;
                fin(p.depth, "A plate's depth")?;
            } else if self.analysis == Analysis::Space {
                return Err("In a 3D frame a shape is a plate: it needs its plane, depth and thickness.".into());
            }
            match &s.geom {
                Geom::Circle { c, r } => {
                    fin(c[0], "A circle's centre")?;
                    fin(c[1], "A circle's centre")?;
                    pos(*r, "A circle's radius")?;
                }
                Geom::Poly { pts, bulge } => {
                    if pts.len() < 3 || pts.len() > 10_000 {
                        return Err("A polygon needs at least three corners.".into());
                    }
                    if bulge.len() != pts.len() {
                        return Err("A polygon's arcs do not match its corners.".into());
                    }
                    for (i, p) in pts.iter().enumerate() {
                        fin(p[0], "A corner's x")?;
                        fin(p[1], "A corner's y")?;
                        let q = pts[(i + 1) % pts.len()];
                        if p == &q {
                            return Err("A polygon has two corners at the same place.".into());
                        }
                        if !bulge[i].is_finite() || bulge[i].abs() > 1.0 {
                            return Err("An arc can turn at most half a circle.".into());
                        }
                    }
                    if s.geom.area().abs() < 1e-18 {
                        return Err("A polygon must enclose an area.".into());
                    }
                }
            }
        }
        for s in &self.supports {
            self.target_ok(&s.at)?;
            match (&s.kind, &s.at) {
                (SupportKind::Spring { kx, ky, kr, kz, krx, kry }, _) => {
                    for v in [kx, ky, kr, kz, krx, kry] {
                        if !(v.is_finite() && *v >= 0.0) {
                            return Err("Spring stiffnesses must be zero or more.".into());
                        }
                    }
                }
                (SupportKind::Temperature { t }, _) => fin(*t, "A temperature")?,
                (SupportKind::Voltage { v }, _) => fin(*v, "A voltage")?,
                (SupportKind::Roller | SupportKind::Symmetry, Target::Edge { .. } | Target::End { .. } | Target::PartEnd { .. } | Target::Face { .. } | Target::Missing { .. }) => {}
                (SupportKind::Roller | SupportKind::Symmetry, Target::Set { .. }) if self.analysis.is_solid() => {}
                (SupportKind::Hold { x, y, z, rx, ry, rz }, at) => {
                    if self.analysis != Analysis::Solid {
                        return Err("Holding chosen directions is for 3D solids.".into());
                    }
                    if !(*x || *y || *z || *rx || *ry || *rz) {
                        return Err("A hold needs at least one direction held.".into());
                    }
                    if (*rx || *ry || *rz) && !matches!(at, Target::Ref { .. }) {
                        return Err("A solid's nodes do not turn: hold turns on a reference point.".into());
                    }
                }
                (SupportKind::Fixed | SupportKind::Pinned, Target::Ref { .. }) => {}
                (_, Target::Ref { .. }) => return Err("A reference point is fixed, pinned or held in chosen directions; give it a spring with Spring or Damper.".into()),
                (SupportKind::Roller | SupportKind::Symmetry, Target::Line { .. }) => return Err("Roller and symmetry supports go on faces; a line takes fixed, pinned or held directions.".into()),
                (SupportKind::Roller | SupportKind::Symmetry, _) => return Err("Roller and symmetry supports go on edges.".into()),
                (_, Target::Member { .. } | Target::Body) => return Err("Supports go on nodes, edges or points.".into()),
                _ => {}
            }
        }
        for c in &self.cases {
            if c.name.trim().is_empty() {
                return Err("A load case needs a name.".into());
            }
        }
        for c in &self.combos {
            if c.name.trim().is_empty() {
                return Err("A combination needs a name.".into());
            }
            for p in &c.parts {
                if !self.cases.iter().any(|x| x.id == p.case) {
                    return Err("A combination uses a load case that does not exist.".into());
                }
                fin(p.f, "A combination's factor")?;
            }
        }
        for l in &self.loads {
            self.target_ok(&l.at)?;
            let ok = match (&l.kind, &l.at) {
                (LoadKind::Force { fx, fy, fz }, Target::Node { .. } | Target::Point { .. } | Target::Ref { .. }) => fx.is_finite() && fy.is_finite() && fz.is_finite(),
                (LoadKind::Moment { m, mx, my }, Target::Node { .. } | Target::Ref { .. }) => m.is_finite() && mx.is_finite() && my.is_finite(),
                (LoadKind::Dist { w1, w2, .. }, Target::Member { .. }) => w1.is_finite() && w2.is_finite(),
                // 0.11.1: on a frame's set, a load acts on every node (or member) of it.
                (LoadKind::Force { fx, fy, fz }, Target::Set { .. }) if self.analysis.is_frame() => fx.is_finite() && fy.is_finite() && fz.is_finite(),
                (LoadKind::Moment { m, mx, my }, Target::Set { .. }) if self.analysis.is_frame() => m.is_finite() && mx.is_finite() && my.is_finite(),
                (LoadKind::Dist { w1, w2, .. }, Target::Set { .. }) if self.analysis.is_frame() => w1.is_finite() && w2.is_finite(),
                (LoadKind::Mass { m, inertia, offset }, Target::Set { .. }) if self.analysis.is_frame() => m.is_finite() && *m >= 0.0 && is_zero3(inertia) && is_zero3(offset),
                (LoadKind::Pressure { p }, Target::Set { .. }) if self.analysis.is_solid() => p.is_finite(),
                (LoadKind::Traction { fx, fy, fz, .. }, Target::Set { .. }) if self.analysis.is_solid() => fx.is_finite() && fy.is_finite() && fz.is_finite(),
                (LoadKind::Flux { q }, Target::Set { .. }) if self.analysis.is_solid() => q.is_finite(),
                (LoadKind::Convection { h, t_inf }, Target::Set { .. }) if self.analysis.is_solid() => h.is_finite() && *h >= 0.0 && t_inf.is_finite(),
                (LoadKind::Settlement { dx, dy, dz }, Target::Set { .. }) if self.analysis.is_solid() => dx.is_finite() && dy.is_finite() && dz.is_finite(),
                (LoadKind::Remote { at, f, m }, Target::Set { .. }) if self.analysis.is_solid() => at.iter().chain(f).chain(m).all(|x| x.is_finite()),
                (LoadKind::Velocity { v }, Target::Set { .. }) if self.analysis.is_solid() => v.iter().all(|x| x.is_finite()),
                (LoadKind::Mass { m, inertia, offset }, Target::Ref { .. }) => m.is_finite() && *m >= 0.0 && inertia.iter().all(|v| v.is_finite() && *v >= 0.0) && offset.iter().all(|v| v.is_finite()),
                (LoadKind::Patch { w1, w2, from, to, .. }, Target::Member { id }) => w1.is_finite() && w2.is_finite() && *from >= 0.0 && to > from && self.member_length(*id).is_some_and(|l| *to <= l * (1.0 + 1e-9)),
                (LoadKind::Concentrated { f, at, .. }, Target::Member { id }) => f.is_finite() && *at >= 0.0 && self.member_length(*id).is_some_and(|l| *at <= l * (1.0 + 1e-9)),
                (LoadKind::Pressure { p }, Target::Edge { .. } | Target::End { .. } | Target::PartEnd { .. } | Target::Plate { .. } | Target::Face { .. } | Target::Missing { .. }) => p.is_finite(),
                (LoadKind::Traction { fx, fy, fz, .. }, Target::Edge { .. } | Target::End { .. } | Target::PartEnd { .. } | Target::Face { .. } | Target::Missing { .. }) => fx.is_finite() && fy.is_finite() && fz.is_finite(),
                (LoadKind::Bearing { fx, fy }, Target::Edge { .. }) => fx.is_finite() && fy.is_finite(),
                (LoadKind::Gravity { gx, gy, gz }, Target::Body) => gx.is_finite() && gy.is_finite() && gz.is_finite(),
                (LoadKind::Flux { q }, Target::Edge { .. } | Target::End { .. } | Target::PartEnd { .. } | Target::Face { .. } | Target::Missing { .. }) => q.is_finite(),
                (LoadKind::Convection { h, t_inf }, Target::Edge { .. } | Target::End { .. } | Target::PartEnd { .. } | Target::Face { .. } | Target::Missing { .. }) => h.is_finite() && *h >= 0.0 && t_inf.is_finite(),
                (LoadKind::Heat { q }, Target::Body) => q.is_finite(),
                (LoadKind::Current { i: q } | LoadKind::Charge { q }, Target::Edge { .. } | Target::End { .. } | Target::PartEnd { .. } | Target::Face { .. } | Target::Missing { .. }) => q.is_finite(),
                (LoadKind::Current { i: q } | LoadKind::Charge { q }, Target::Set { .. }) if self.analysis.is_solid() => q.is_finite(),
                (LoadKind::Charge { q }, Target::Body) => q.is_finite(),
                (LoadKind::Mass { m, inertia, offset }, Target::Node { .. }) => m.is_finite() && *m >= 0.0 && is_zero3(inertia) && is_zero3(offset),
                (LoadKind::Settlement { dx, dy, dz }, Target::Node { .. } | Target::Face { .. } | Target::Missing { .. } | Target::Edge { .. }) => dx.is_finite() && dy.is_finite() && dz.is_finite(),
                (LoadKind::Warming { dt }, Target::Body) => dt.is_finite(),
                (LoadKind::Remote { at, f, m }, Target::Face { .. } | Target::Missing { .. }) => at.iter().chain(f).chain(m).all(|x| x.is_finite()),
                (LoadKind::Velocity { v }, Target::Body | Target::Face { .. } | Target::Missing { .. }) => v.iter().all(|x| x.is_finite()),
                _ => return Err("That load cannot go there.".into()),
            };
            if !ok {
                return Err("A load's values must be numbers.".into());
            }
        }
        Ok(())
    }

    fn target_ok(&self, t: &Target) -> Result<(), String> {
        match t {
            Target::Node { id } => self.node(*id).map(|_| ()).ok_or_else(|| "That node does not exist.".into()),
            Target::Member { id } => self.members.iter().any(|m| m.id == *id).then_some(()).ok_or_else(|| "That member does not exist.".into()),
            Target::Edge { shape, edge } => match self.shape(*shape) {
                Some(s) if (*edge as usize) < s.geom.edges() => Ok(()),
                _ => Err("That edge does not exist.".into()),
            },
            Target::Point { x, y } => (x.is_finite() && y.is_finite()).then_some(()).ok_or_else(|| "A point needs numbers.".into()),
            Target::Body => Ok(()),
            Target::End { .. } if self.analysis.is_solid() => Ok(()),
            Target::End { .. } => Err("The back and front faces belong to 3D solids.".into()),
            Target::PartEnd { part, .. } => self.parts.iter().any(|p| p.id == *part).then_some(()).ok_or_else(|| "That part does not exist.".into()),
            Target::Line { shape, edge, at } if self.analysis.is_solid() => match self.shape(*shape) {
                Some(s) if (*edge as usize) < s.geom.edges() && (0.0..=1.0).contains(at) => Ok(()),
                Some(_) if !(0.0..=1.0).contains(at) => Err("A line on a face lies 0 to 100 % of the way through.".into()),
                _ => Err("That edge does not exist.".into()),
            },
            Target::Line { .. } => Err("Lines on faces belong to 3D solids.".into()),
            Target::Plate { shape } => match self.shape(*shape) {
                Some(s) if s.plate.is_some() => Ok(()),
                _ => Err("That plate does not exist.".into()),
            },
            Target::Face { face } => match &self.volume {
                Some(v) if (*face as usize) < v.faces.len() => Ok(()),
                Some(_) => Err("That face of the mesh does not exist.".into()),
                None => Err("Faces of an imported mesh need an imported mesh.".into()),
            },
            // Kept to be repaired: the model holds it; a solve refuses it (steps::run).
            Target::Missing { .. } if self.analysis.is_solid() => Ok(()),
            Target::Missing { .. } => Err("Faces that went missing belong to 3D solids.".into()),
            Target::Set { id } => self.sets.iter().any(|x| x.id == *id).then_some(()).ok_or_else(|| "That set does not exist.".into()),
            Target::Ref { id } => self.refs.iter().any(|x| x.id == *id).then_some(()).ok_or_else(|| "That reference point does not exist.".into()),
        }
    }
}

/// 0.10.14: a new mesh of the solids. Supports, loads, contacts and finer sizes on face `i` of the
/// old mesh (`old[i]`, its name) go to the face of that name in the new one (`new`); those whose
/// face is gone are kept on `Target::Missing` with the name, and those already missing whose name
/// comes back are put on it. Returns (newly missing, found again).
pub fn follow_faces(m: &mut Model, old: &[String], new: &[String]) -> (usize, usize) {
    let (mut lost, mut found) = (0, 0);
    let mut map = |t: &mut Target| match t {
        Target::Face { face } => {
            let name = old.get(*face as usize).cloned().unwrap_or_default();
            match new.iter().position(|n| *n == name) {
                Some(i) => *face = i as u32,
                None => {
                    lost += 1;
                    *t = Target::Missing { name };
                }
            }
        }
        Target::Missing { name } => {
            if let Some(i) = new.iter().position(|n| n == name) {
                found += 1;
                *t = Target::Face { face: i as u32 };
            }
        }
        _ => {}
    };
    for s in m.supports.iter_mut() {
        map(&mut s.at);
    }
    for l in m.loads.iter_mut() {
        map(&mut l.at);
    }
    for c in m.contacts.iter_mut() {
        map(&mut c.a);
        map(&mut c.b);
    }
    for r in m.mesh.refine.iter_mut() {
        map(&mut r.at);
    }
    for r in m.refs.iter_mut() {
        map(&mut r.on);
    }
    (lost, found)
}

/// A face's name in words: "Body1/F2:side:l2" is "Body1, side 2 of feature 2".
pub fn face_words(name: &str) -> String {
    let Some((body, rest)) = name.split_once('/') else { return name.to_string() };
    let mut parts = rest.split(':');
    let first = parts.next().unwrap_or("");
    let feat = first.strip_prefix('F').filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
    let word = |w: &str| {
        if let Some(d) = w.strip_prefix('l').filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())) {
            d.to_string()
        } else if let Some(d) = w.strip_prefix('e').filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())) {
            format!("edge {d}")
        } else {
            w.replace('_', " ")
        }
    };
    let words: Vec<String> = if feat.is_some() { parts.map(word).collect() } else { std::iter::once(first).chain(parts).map(word).collect() };
    match feat {
        Some(f) if words.is_empty() => format!("{body}, a face of feature {f}"),
        Some(f) => format!("{body}, {} of feature {f}", words.join(" ")),
        None => format!("{body}, {}", words.join(" ")),
    }
}

/// 0.10.14: what waits on a face the solid no longer has, in words ("support 4 was on Body1,
/// side 2 of feature 3").
pub fn missing(m: &Model) -> Vec<String> {
    let on = |t: &Target| if let Target::Missing { name } = t { Some(name.clone()) } else { None };
    let mut out = vec![];
    for s in &m.supports {
        if let Some(n) = on(&s.at) {
            out.push(format!("support {} was on {}", s.id, face_words(&n)));
        }
    }
    for l in &m.loads {
        if let Some(n) = on(&l.at) {
            out.push(format!("load {} was on {}", l.id, face_words(&n)));
        }
    }
    for c in &m.contacts {
        for t in [&c.a, &c.b] {
            if let Some(n) = on(t) {
                out.push(format!("contact {} was on {}", c.id, face_words(&n)));
            }
        }
    }
    for r in &m.mesh.refine {
        if let Some(n) = on(&r.at) {
            out.push(format!("a finer mesh size was on {}", face_words(&n)));
        }
    }
    for r in &m.refs {
        if let Some(n) = on(&r.on) {
            out.push(format!("reference point {} was tied to {}", r.name, face_words(&n)));
        }
    }
    // 0.11.1: faces of sets that no face of the mesh answers to (never moved to another face).
    out.extend(crate::sets::unresolved(m));
    out
}

/// Read a `.dmesh` file. A damaged file opens as far as possible: items that cannot be read are
/// left out and listed in the warnings.
pub fn from_json(text: &str) -> Result<(Model, Vec<String>), String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("This is not a Datum Mesh model: {e}"))?;
    let mut v = migrate(v)?;
    let mut warn = vec![];
    // Read lists item by item so one bad item does not lose the rest.
    let lists = ["nodes", "members", "shapes", "sections", "materials", "supports", "loads", "cases", "combos", "steps", "parts", "sets", "refs", "springs", "beams"];
    let mut keep: Vec<(String, Vec<Value>)> = vec![];
    if let Some(o) = v.as_object_mut() {
        for k in lists {
            match o.remove(k) {
                Some(Value::Array(a)) => keep.push((k.into(), a)),
                Some(Value::Null) | None => {}
                Some(_) => warn.push(format!("The {k} list was damaged and was left out.")),
            }
        }
        if !o.get("mesh").is_none_or(|m| serde_json::from_value::<MeshSettings>(m.clone()).is_ok()) {
            o.remove("mesh");
            warn.push("The mesh settings were damaged; the defaults are used.".into());
        }
        // Settings that cannot be read (the wrong type, a negative id counter, an unknown kind of
        // analysis) fall back to their defaults, one by one (0.1.1 review: they refused the file).
        let keys: Vec<String> = o.keys().filter(|k| !lists.contains(&k.as_str()) && k.as_str() != "mesh").cloned().collect();
        for k in keys {
            let one = serde_json::json!({ k.clone(): o[&k].clone() });
            if serde_json::from_value::<Model>(one).is_err() {
                warn.push(format!("The setting \"{k}\" was damaged; the default is used."));
                o.remove(&k);
            }
        }
    }
    let mut m: Model = serde_json::from_value(v).map_err(|e| format!("The model file is damaged: {e}"))?;
    fn read<T: serde::de::DeserializeOwned>(a: Vec<Value>, what: &str, warn: &mut Vec<String>) -> Vec<T> {
        let n = a.len();
        let out: Vec<T> = a.into_iter().filter_map(|x| serde_json::from_value(x).ok()).collect();
        if out.len() < n {
            warn.push(format!("{} of the {what} could not be read and were left out.", n - out.len()));
        }
        out
    }
    for (k, a) in keep {
        match k.as_str() {
            "nodes" => m.nodes = read(a, "nodes", &mut warn),
            "members" => m.members = read(a, "members", &mut warn),
            "shapes" => m.shapes = read(a, "shapes", &mut warn),
            "sections" => m.sections = read(a, "sections", &mut warn),
            "materials" => m.materials = read(a, "materials", &mut warn),
            "supports" => m.supports = read(a, "supports", &mut warn),
            "loads" => m.loads = read(a, "loads", &mut warn),
            "cases" => m.cases = read(a, "load cases", &mut warn),
            "combos" => m.combos = read(a, "combinations", &mut warn),
            "steps" => m.steps = read(a, "steps", &mut warn),
            "parts" => m.parts = read(a, "parts", &mut warn),
            "sets" => m.sets = read(a, "sets", &mut warn),
            "refs" => m.refs = read(a, "reference points", &mut warn),
            "springs" => m.springs = read(a, "springs", &mut warn),
            "beams" => m.beams = read(a, "beams", &mut warn),
            _ => {}
        }
    }
    repair(&mut m, &mut warn);
    note_repairs(&mut m, &warn);
    Ok((m, warn))
}

/// 0.11.6: a damaged file opened with only a warning, so a model that had lost loads or supports
/// could be solved as if whole. What was repaired is kept with the model until accepted.
pub fn note_repairs(m: &mut Model, what: &[String]) {
    for w in what {
        if !m.repairs.contains(w) {
            m.repairs.push(w.clone());
        }
    }
}

/// 0.11.6: nothing is solved while the repairs of a damaged file wait to be accepted.
pub fn refuse_repairs(m: &Model) -> Result<(), String> {
    if m.repairs.is_empty() {
        return Ok(());
    }
    Err(format!(
        "This model was repaired when it was opened, so it may have lost loads, supports or other items: {} Check the model against what it should hold, then accept the repairs (the Model tree, Repaired When Opened › Accept the Repairs; on the command line, apply {{\"AcceptRepairs\": {{}}}}) and solve.",
        m.repairs.join(" ")
    ))
}

pub fn to_json(m: &Model) -> String {
    serde_json::to_string_pretty(m).unwrap_or_default()
}

/// Bring older formats up to date. Format 1 is the first; later versions add steps here.
fn migrate(v: Value) -> Result<Value, String> {
    if !v.is_object() {
        return Err("This is not a Datum Mesh model.".into());
    }
    let f = v.get("format").and_then(|f| f.as_u64()).unwrap_or(1);
    if f > FORMAT as u64 {
        return Err(format!("This model was saved by a newer Datum Mesh (file format {f}). Update the app to open it."));
    }
    Ok(v)
}

/// Make a read model usable: unique ids, references that exist, numbers in range. Whatever is
/// dropped or changed is listed in `warn`. The result always passes `Model::check`.
pub fn repair(m: &mut Model, warn: &mut Vec<String>) {
    m.format = FORMAT;
    let d = Model::default();
    let n0 = (m.nodes.len(), m.members.len(), m.shapes.len(), m.supports.len(), m.loads.len());
    // Ids: unique and non-zero, across every kind.
    let mut seen = std::collections::HashSet::new();
    let mut next = m.max_id().saturating_add(1).max(m.next).max(1);
    let mut fix = |id: &mut u32| {
        if *id == 0 || !seen.insert(*id) {
            *id = next;
            seen.insert(next);
            next += 1;
        }
    };
    // Materials and sections first, so references to them stay right where ids were fine.
    m.materials.iter_mut().for_each(|x| fix(&mut x.id));
    m.sections.iter_mut().for_each(|x| fix(&mut x.id));
    m.nodes.iter_mut().for_each(|x| fix(&mut x.id));
    m.members.iter_mut().for_each(|x| fix(&mut x.id));
    m.shapes.iter_mut().for_each(|x| fix(&mut x.id));
    m.supports.iter_mut().for_each(|x| fix(&mut x.id));
    m.loads.iter_mut().for_each(|x| fix(&mut x.id));
    let old: Vec<u32> = m.cases.iter().map(|c| c.id).collect();
    m.cases.iter_mut().for_each(|x| fix(&mut x.id));
    m.combos.iter_mut().for_each(|x| fix(&mut x.id));
    m.steps.iter_mut().for_each(|x| fix(&mut x.id));
    m.parts.iter_mut().for_each(|x| fix(&mut x.id));
    m.sets.iter_mut().for_each(|x| fix(&mut x.id));
    m.refs.iter_mut().for_each(|x| fix(&mut x.id));
    m.springs.iter_mut().for_each(|x| fix(&mut x.id));
    m.beams.iter_mut().for_each(|x| fix(&mut x.id));
    m.next = next;
    // Parts (0.6.0): a usable size and a material; shapes in a part that is gone join the model's
    // own solid.
    let first_mat = m.materials.first().map_or(0, |x| x.id);
    for p in m.parts.iter_mut() {
        if !(p.depth.is_finite() && p.angle.is_finite()) || (p.depth <= 0.0 && p.angle <= 0.0) {
            p.depth = 0.1;
            p.angle = 0.0;
        }
        p.angle = p.angle.min(std::f64::consts::TAU);
        if !p.from.is_finite() {
            p.from = 0.0;
        }
        if !(p.size.is_finite() && p.size >= 0.0) {
            p.size = 0.0;
        }
        for v in p.at.iter_mut().chain(p.turn.iter_mut()) {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
        if !m.materials.iter().any(|x| x.id == p.material) {
            p.material = first_mat;
        }
        if p.name.trim().is_empty() {
            p.name = "Part".into();
        }
    }
    let parts: Vec<u32> = m.parts.iter().map(|p| p.id).collect();
    m.shapes.iter_mut().filter(|s| s.part != 0 && !parts.contains(&s.part)).for_each(|s| s.part = 0);
    // Combinations keep only cases that exist (renumbered cases are not guessed at), and names.
    let renamed: Vec<u32> = old.iter().zip(&m.cases).filter(|(a, c)| **a != c.id).map(|(a, _)| *a).collect();
    let cases: Vec<u32> = m.cases.iter().map(|c| c.id).collect();
    for c in m.cases.iter_mut().filter(|c| c.name.trim().is_empty()) {
        c.name = "Load case".into();
    }
    for c in m.combos.iter_mut() {
        c.parts.retain(|p| cases.contains(&p.case) && !renamed.contains(&p.case) && p.f.is_finite());
        if c.name.trim().is_empty() {
            c.name = "Combination".into();
        }
    }
    // Nodes with bad coordinates go, and so does what hangs on them; nodes at one place become one.
    m.nodes.retain(|n| n.x.is_finite() && n.y.is_finite());
    let before = m.nodes.len();
    crate::doc::merge_all(m);
    if m.nodes.len() < before {
        warn.push(format!("{} nodes that sat on others were joined to them.", before - m.nodes.len()));
    }
    let mut fresh = || {
        let id = m.next;
        m.next += 1;
        id
    };
    // Settings.
    if !(m.grid.is_finite() && m.grid > 0.0) {
        m.grid = d.grid;
    }
    if !(m.thickness.is_finite() && m.thickness > 0.0) {
        m.thickness = d.thickness;
    }
    if !(m.revolve.is_finite() && (0.0..=std::f64::consts::TAU + 1e-9).contains(&m.revolve)) {
        warn.push("The revolve angle was out of range; the part is extruded.".into());
        m.revolve = 0.0;
    }
    // Steps (0.4.0): numbers in range, and references that exist.
    let (nodes, combos): (Vec<u32>, Vec<u32>) = (m.nodes.iter().map(|n| n.id).collect(), m.combos.iter().map(|c| c.id).collect());
    let cases: Vec<u32> = m.cases.iter().map(|c| c.id).collect();
    for st in m.steps.iter_mut() {
        if !st.factor.is_finite() {
            st.factor = 1.0;
        }
        st.increments = st.increments.clamp(1, 1000);
        st.pieces = st.pieces.clamp(1, 200);
        st.modes = st.modes.clamp(1, 100);
        let dd = Step::default();
        if !(st.damping.is_finite() && (0.0..1.0).contains(&st.damping)) {
            st.damping = dd.damping;
        }
        if !st.along.iter().all(|v| v.is_finite()) || st.along.iter().map(|v| v * v).sum::<f64>() < 1e-12 {
            st.along = dd.along;
        }
        let ok = |v: &Vec<[f64; 2]>| v.iter().all(|p| p[0].is_finite() && p[1].is_finite() && p[0] >= 0.0) && v.windows(2).all(|w| w[1][0] > w[0][0]);
        if !ok(&st.spectrum) {
            st.spectrum = dd.spectrum.clone();
        }
        if !ok(&st.time) {
            st.time = dd.time.clone();
        }
        if !(st.dt.is_finite() && st.dt > 0.0 && st.duration.is_finite() && st.duration > 0.0) || st.duration / st.dt > 200_000.0 {
            st.dt = dd.dt;
            st.duration = dd.duration;
        }
        if !(st.theta.is_finite() && (0.5..=1.0).contains(&st.theta)) {
            st.theta = dd.theta;
        }
        if st.start.is_some_and(|t| !(t.is_finite() && t > 0.0)) {
            st.start = None;
        }
        if st.monitor.is_some_and(|id| !nodes.contains(&id)) {
            st.monitor = None;
        }
        match st.load {
            Some(crate::cases::Which::Case { id }) if !cases.contains(&id) => st.load = None,
            Some(crate::cases::Which::Combo { id }) if !combos.contains(&id) => st.load = None,
            _ => {}
        }
        if st.name.trim().is_empty() {
            st.name = "Step".into();
        }
    }
    if m.units != "SI" && m.units != "US" {
        m.units = "SI".into();
    }
    if !(m.mesh.size.is_finite() && m.mesh.size >= 0.0) {
        m.mesh.size = 0.0;
    }
    if !(1..=2).contains(&m.mesh.order) {
        m.mesh.order = 2;
    }
    if !(5.0..=33.0).contains(&m.mesh.min_angle) {
        m.mesh.min_angle = 25.0;
    }
    // 0.11.4: seeds that do not hold are dropped (the last on an edge kept).
    let seeds = std::mem::take(&mut m.mesh.seeds);
    for sd in seeds.into_iter().rev() {
        let ok = !sd.edge.trim().is_empty() && match (sd.count, sd.size) { (Some(n), None) => (1..=10_000).contains(&n), (None, Some(h)) => h.is_finite() && h > 0.0, _ => false };
        if ok && !m.mesh.seeds.iter().any(|o| o.edge == sd.edge) {
            m.mesh.seeds.insert(0, sd);
        }
    }
    // Materials and sections with bad values are dropped; a model always keeps one material.
    m.materials.retain(|mt| {
        let probe = Model { materials: vec![mt.clone()], next: mt.id + 1, ..Model::default() };
        probe.check().is_ok()
    });
    if m.materials.is_empty() {
        let id = fresh();
        m.materials.push(Material::steel(id));
    }
    m.sections.retain(|s| crate::sections::props(&s.shape).is_ok());
    let mat0 = m.materials[0].id;
    if m.sections.is_empty() && !m.members.is_empty() {
        let id = fresh();
        m.sections.push(Section { id, name: "Rectangle 100 × 200".into(), shape: SectionShape::Rect { b: 0.1, h: 0.2 } });
    }
    let sec0 = m.sections.first().map(|s| s.id).unwrap_or(0);
    let nodes: std::collections::HashSet<u32> = m.nodes.iter().map(|n| n.id).collect();
    let (mats, secs): (std::collections::HashSet<u32>, std::collections::HashSet<u32>) = (m.materials.iter().map(|x| x.id).collect(), m.sections.iter().map(|x| x.id).collect());
    // A part whose material was dropped just above takes the first (0.6.3: found by the fuzz).
    for p in m.parts.iter_mut().filter(|p| !mats.contains(&p.material)) {
        p.material = mat0;
    }
    let mut pairs = std::collections::HashSet::new();
    // Where each node is, in 3D (0.6.0: comparing x and y only dropped every 3D member along z,
    // and the loads on it, each time a file was opened).
    let pos: std::collections::HashMap<u32, [f64; 3]> = m.nodes.iter().map(|n| (n.id, n.at())).collect();
    m.members.retain_mut(|mb| {
        if !mats.contains(&mb.material) {
            mb.material = mat0;
        }
        if !secs.contains(&mb.section) {
            mb.section = sec0;
        }
        nodes.contains(&mb.a) && nodes.contains(&mb.b) && mb.a != mb.b && pos[&mb.a] != pos[&mb.b] && pairs.insert((mb.a.min(mb.b), mb.a.max(mb.b)))
    });
    m.shapes.retain_mut(|s| {
        if !mats.contains(&s.material) {
            s.material = mat0;
        }
        if let Geom::Poly { pts, bulge } = &mut s.geom {
            bulge.resize(pts.len(), 0.0);
        }
        let probe = Model { shapes: vec![s.clone()], materials: m.materials.clone(), parts: m.parts.clone(), next: m.next, analysis: m.analysis, ..Model::default() };
        probe.check().is_ok()
    });
    // An imported mesh (0.5.5) that does not hold together is left out; its material must exist.
    let lost_mat = m.volume.as_deref().is_some_and(|v| crate::solids::tet::missing_material(m, v).is_some());
    let name0 = m.materials[0].name.clone();
    if let Some(v) = m.volume.as_mut() {
        if crate::solids::tet::valid(v).is_err() {
            warn.push("The imported mesh was damaged and was left out.".into());
            m.volume = None;
        } else if lost_mat {
            // 0.11.3: said, not quiet (the solve no longer stands in the first material).
            warn.push(format!("A material of the imported mesh was missing: {} given to its elements instead.", name0));
            if !mats.contains(&v.material) {
                v.material = mat0;
            }
            for x in v.mats.iter_mut().filter(|x| !mats.contains(x)) {
                *x = mat0;
            }
            for x in v.body_mats.iter_mut().filter(|x| **x != 0 && !mats.contains(x)) {
                *x = 0;
            }
        }
    }
    if m.body_mats.iter().any(|(_, id)| !mats.contains(id)) {
        warn.push("A solid's material was missing: it takes the mesh's material.".into());
        m.body_mats.retain(|(_, id)| mats.contains(id));
    }
    // 0.11.1: sets, reference points and springs that do not make sense are left out (a set
    // first, so points tied to it can stay).
    let mut names = std::collections::HashSet::new();
    let bare = Model { supports: vec![], loads: vec![], refs: vec![], springs: vec![], beams: vec![], contacts: vec![], sets: vec![], ..m.clone() };
    m.sets.retain(|x| names.insert(x.name.trim().to_lowercase()) && Model { sets: vec![x.clone()], ..bare.clone() }.check().is_ok());
    let bare = Model { sets: m.sets.clone(), ..bare };
    m.refs.retain(|x| Model { refs: vec![x.clone()], ..bare.clone() }.check().is_ok());
    let bare = Model { refs: m.refs.clone(), ..bare };
    m.springs.retain(|x| Model { springs: vec![x.clone()], ..bare.clone() }.check().is_ok());
    m.beams.retain(|x| Model { beams: vec![x.clone()], ..bare.clone() }.check().is_ok());
    // Supports and loads must point at something that still exists and make sense there.
    let base = Model { supports: vec![], loads: vec![], ..m.clone() };
    m.supports.retain(|s| Model { supports: vec![s.clone()], ..base.clone() }.check().is_ok());
    m.loads.retain(|l| Model { loads: vec![l.clone()], ..base.clone() }.check().is_ok());
    m.mesh.refine.retain(|r| r.size.is_finite() && r.size > 0.0 && Model { mesh: MeshSettings { refine: vec![r.clone()], ..MeshSettings::default() }, ..base.clone() }.check().is_ok());
    let n1 = (m.nodes.len(), m.members.len(), m.shapes.len(), m.supports.len(), m.loads.len());
    for (what, a, b) in [("nodes", n0.0, n1.0), ("members", n0.1, n1.1), ("shapes", n0.2, n1.2), ("supports", n0.3, n1.3), ("loads", n0.4, n1.4)] {
        if b < a {
            warn.push(format!("{} {what} were damaged and were left out.", a - b));
        }
    }
    debug_assert!(m.check().is_ok(), "{:?}", m.check());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_name_reads_as_words() {
        assert_eq!(face_words("Body1/F2:side:l2"), "Body1, side 2 of feature 2");
        assert_eq!(face_words("Body1/F3:cap_end"), "Body1, cap end of feature 3");
        assert_eq!(face_words("Body2/F4"), "Body2, a face of feature 4");
        assert_eq!(face_words("Body1/top"), "Body1, top");
        assert_eq!(face_words("loose"), "loose");
    }

    #[test]
    fn a_new_model_is_valid_and_round_trips() {
        for a in [Analysis::Frame, Analysis::Stress, Analysis::Strain, Analysis::Heat] {
            let m = Model::new(a);
            m.check().unwrap();
            let (back, warn) = from_json(&to_json(&m)).unwrap();
            assert_eq!(back, m);
            assert!(warn.is_empty());
        }
    }

    #[test]
    fn areas_with_arcs() {
        // A unit square: 1. A circle of radius 2 made of two half-circle arcs: 4π.
        assert!((Geom::rect(0.0, 0.0, 1.0, 1.0).area() - 1.0).abs() < 1e-12);
        let c = Geom::Poly { pts: vec![[2.0, 0.0], [-2.0, 0.0]], bulge: vec![1.0, 1.0] };
        assert!((c.area() - 4.0 * std::f64::consts::PI).abs() < 1e-9, "{}", c.area());
        // The outline of that circle lies on the circle and splits into short pieces.
        let (pts, starts) = c.outline(0.1, 16);
        assert_eq!(starts.len(), 2);
        assert!(pts.len() > 120);
        assert!(pts.iter().all(|p| ((p[0] * p[0] + p[1] * p[1]).sqrt() - 2.0).abs() < 1e-9));
        // A quarter-circle fillet bulging outward: square 1×1 with its top edge replaced by an arc.
        let (cen, r, _, th) = arc([1.0, 0.0], [0.0, 1.0], (std::f64::consts::PI / 8.0).tan());
        assert!(cen[0].abs() < 1e-12 && cen[1].abs() < 1e-12 && (r - 1.0).abs() < 1e-12 && (th - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    }

    #[test]
    fn newer_formats_and_garbage_are_refused_clearly() {
        assert!(from_json("{\"format\": 99}").unwrap_err().contains("newer"));
        assert!(from_json("[1,2]").is_err());
        assert!(from_json("not json").is_err());
    }
}
