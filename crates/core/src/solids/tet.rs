//! Tetrahedra and imported meshes (0.5.5): a 3D solid of any shape, meshed by a mesher (Gmsh's
//! `.msh` or an `.inp` in the CalculiX input format, which most meshers write) and solved with our
//! own 4-node (linear) and 10-node (quadratic) tetrahedra, isoparametric, in volume coordinates
//! (Zienkiewicz and Taylor, *The Finite Element Method*, vol. 1, §8.8; Bathe §5.3). The outer
//! surface is split into faces where it turns sharply, and the file's named surfaces are kept, so
//! supports and loads go on faces as they do on swept solids.

use super::solid::{principal, stress_set, tri_n, tri_rule, Field3, SolidReaction, SolidResults, Surface, Tally, Volume};
use crate::engine::sparse::System;
use crate::model::{Analysis, LoadKind, Model, SupportKind, Target};
use crate::solids::mesh::Quality;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A face of the outer surface: its name and its facets (element, and the corner it is opposite).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FaceSet {
    pub name: String,
    pub facets: Vec<(u32, u8)>,
}

/// A tetrahedral mesh (m): 4 corner nodes per element, then for quadratic elements the six
/// mid-edge nodes on edges (0,1), (1,2), (2,0), (0,3), (1,3), (2,3). Every element is turned so
/// its volume is positive.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TetMesh {
    pub nodes: Vec<[f64; 3]>,
    pub tets: Vec<Vec<u32>>,
    pub order: u8,
    pub faces: Vec<FaceSet>,
    /// The material of the whole solid (its id in the model).
    pub material: u32,
    /// Where it came from (the file's name), for the report.
    pub source: String,
    /// Assemblies (0.6.0): each element's material (empty: all of them `material`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mats: Vec<u32>,
    /// Assemblies (0.6.0): where parts touch, a node of one tied to a facet of the other: the
    /// node, the facet's three corners and the node's weights on them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ties: Vec<(u32, [u32; 3], [f64; 3])>,
    /// 0.10.14: the solids the mesh was made from (`Body1`, `Body2`), each element's solid (an
    /// index into `bodies`), and each solid's material (0: the mesh's `material`). Kept by the
    /// solids' names when the solids are meshed again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub el_body: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body_mats: Vec<u32>,
    /// 0.11.2: the elements are hexahedra (8 nodes, or 20 for `order` 2; `hex` module), not
    /// tetrahedra. Facets are then (element, face 0–5) of `hex::FACES`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hex: bool,
    /// 0.11.2: 8-node hexahedra with full integration only (a C3D8 file), no incompatible modes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full: bool,
    /// 0.11.4: the volume of the geometry the mesh was made from (m³), for the quality report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geom_volume: Option<f64>,
    /// 0.11.4: how the mesher made it ("swept from … to … in 12 layers"), for the report.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub method: String,
    /// 0.11.4: the count of elements along each edge of the solids, by the edge's lasting name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edge_counts: Vec<(String, u32)>,
    /// 0.11.5: with Element Type Automatic, which elements were chosen and why (bricks refused,
    /// with the mesher's reason, or bricks made); empty for a type chosen by hand.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub choice: String,
}

/// Element `e`'s material (its id in the model).
pub(crate) fn mat_of(ms: &TetMesh, e: usize) -> u32 {
    if let Some(&m) = ms.mats.get(e) {
        return m;
    }
    // 0.10.14: the material of the element's solid, when that solid was given one.
    match ms.el_body.get(e).and_then(|&b| ms.body_mats.get(b as usize)) {
        Some(&m) if m != 0 => m,
        _ => ms.material,
    }
}

/// 0.11.3: an element's material by its id. A missing one is an error that names
/// it (it was the first material, with no word); id 0 (none given) is the model's material only
/// when the model has just one.
pub(crate) fn material(m: &Model, id: u32) -> Result<&crate::model::Material, String> {
    if let Some(x) = m.materials.iter().find(|x| x.id == id) {
        return Ok(x);
    }
    match (id, m.materials.as_slice()) {
        (0, [one]) => Ok(one),
        (_, []) => Err("The model has no material.".into()),
        (0, _) => Err("The mesh has no material: choose one under Material of the mesh (the model's settings).".into()),
        _ => Err(format!("The mesh's material {id} does not exist (deleted?): choose one under Material of the mesh (the model's settings), or give the solid a material again.")),
    }
}

/// The first material id the mesh names that the model does not have (None: every one exists).
pub(crate) fn missing_material(m: &Model, ms: &TetMesh) -> Option<u32> {
    std::iter::once(ms.material).chain(ms.mats.iter().copied()).chain(ms.body_mats.iter().copied().filter(|&x| x != 0)).find(|&id| material(m, id).is_err())
}

/// Add the ties' penalty to a lower-stored matrix with `per` unknowns a node (3 for movements,
/// 1 for temperatures): each tied node follows the facet it lies on.
fn tie(sys: &mut System, ms: &TetMesh, per: usize, k: f64) {
    for &(n, c, w) in &ms.ties {
        let terms = [(n as usize, 1.0), (c[0] as usize, -w[0]), (c[1] as usize, -w[1]), (c[2] as usize, -w[2])];
        for a in 0..per {
            for &(p, wp) in &terms {
                for &(q, wq) in &terms {
                    let (r, s) = (per * p + a, per * q + a);
                    if r >= s {
                        sys.add(r, s, k * wp * wq);
                    }
                }
            }
        }
    }
}

/// The six edges, by corner, in mid-node order.
pub const EDGES: [(usize, usize); 6] = [(0, 1), (1, 2), (2, 0), (0, 3), (1, 3), (2, 3)];
/// The face opposite each corner, by its corners.
pub const FACES: [[usize; 3]; 4] = [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]];
/// The most nodes an imported mesh may have (three unknowns each: 200 000 unknowns, as swept solids).
pub const MAX_NODES: usize = 66_000;

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn edge_of(a: usize, b: usize) -> usize {
    EDGES.iter().position(|&(p, q)| (p, q) == (a, b) || (p, q) == (b, a)).expect("an edge")
}

impl TetMesh {
    /// Nodes in each element: 4 or 10 for tetrahedra, 8 or 20 for hexahedra.
    pub fn per(&self) -> usize {
        match (self.hex, self.order) {
            (true, 2) => 20,
            (true, _) => 8,
            (false, 2) => 10,
            _ => 4,
        }
    }
    /// Faces of each element (4 or 6) and corners of each face (3 or 4).
    pub fn faces_per(&self) -> usize {
        if self.hex { 6 } else { 4 }
    }
    pub fn facet_corners(&self) -> usize {
        if self.hex { 4 } else { 3 }
    }
    /// The elements, as people say them: "10-node tetrahedra", "20-node hexahedra".
    pub fn kind(&self) -> String {
        format!("{}-node {}", self.per(), if self.hex { "hexahedra" } else { "tetrahedra" })
    }
    /// A facet's outward normal from its corners (not unit; for a quadrilateral, the cross
    /// product of its diagonals).
    pub fn facet_normal(&self, t: usize, k: usize) -> [f64; 3] {
        let f = self.facet(t, k);
        let p = |i: usize| self.nodes[f[i] as usize];
        if self.hex { cross(sub(p(2), p(0)), sub(p(3), p(1))) } else { cross(sub(p(1), p(0)), sub(p(2), p(0))) }
    }
    /// The nodes of a facet (3 or 4 corners, then for quadratic elements the mid-nodes of its
    /// edges), ordered so the normal by the right-hand rule points out of the element.
    pub fn facet(&self, t: usize, k: usize) -> Vec<u32> {
        let el = &self.tets[t];
        if self.hex {
            let c = super::hex::FACES[k];
            let mut out: Vec<u32> = c.iter().map(|&i| el[i]).collect();
            if self.order == 2 {
                for r in 0..4 {
                    out.push(el[8 + super::hex::edge_of(c[r], c[(r + 1) % 4]).unwrap_or(0)]);
                }
            }
            return out;
        }
        let c = FACES[k];
        let mut out: Vec<u32> = c.iter().map(|&i| el[i]).collect();
        if self.order == 2 {
            for (a, b) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])] {
                out.push(el[4 + edge_of(a, b)]);
            }
        }
        out
    }
    fn vol6(&self, t: usize) -> f64 {
        let el = &self.tets[t];
        let p = |i: usize| self.nodes[el[i] as usize];
        dot(cross(sub(p(1), p(0)), sub(p(2), p(0))), sub(p(3), p(0)))
    }

    /// Check the mesh and put it in order: indices in range, numbers finite, every element turned
    /// to a positive volume, faces found. Named facet sets (by their three corner nodes) become
    /// faces first; the rest of the surface is split into faces where it turns more than 35°.
    pub fn finish(self, named: Vec<(String, Vec<[u32; 3]>)>) -> Result<TetMesh, String> {
        self.finish_named(named.into_iter().map(|(n, t)| (n, t.into_iter().map(|c| c.to_vec()).collect())).collect())
    }

    /// As `finish`, the named facets given by their corners (three for tetrahedra, four for
    /// hexahedra, 0.11.2). Hexahedra are checked at every integration point and corner: one
    /// turned inside out or folded is refused, not solved.
    pub fn finish_named(mut self, named: Vec<(String, Vec<Vec<u32>>)>) -> Result<TetMesh, String> {
        let nn = self.nodes.len();
        let per = self.per();
        if self.tets.is_empty() {
            return Err("The mesh has no solid elements. Datum Mesh reads 4- and 10-node tetrahedra and 8- and 20-node hexahedra (Gmsh types 4, 11, 5 and 17; C3D4, C3D10, C3D8, C3D8I and C3D20).".into());
        }
        if nn > MAX_NODES {
            return Err(format!("The mesh has {nn} nodes; Datum Mesh solves up to {MAX_NODES} (200 000 unknowns). Mesh it coarser."));
        }
        if self.nodes.iter().flatten().any(|v| !v.is_finite()) {
            return Err("A node of the mesh has a coordinate that is not a number.".into());
        }
        for el in &self.tets {
            if el.len() != per || el.iter().any(|&i| i as usize >= nn) {
                return Err("An element of the mesh refers to a node that is not there, or has the wrong number of nodes.".into());
            }
        }
        let size = self.size();
        if self.hex {
            use super::hex::{edge_of, worst_jacobian, EDGES};
            // A mirrored node order (the element numbered the other way round) is turned back.
            const MIRROR: [usize; 8] = [0, 3, 2, 1, 4, 7, 6, 5];
            for t in 0..self.tets.len() {
                let xyz = |m: &TetMesh| m.tets[t].iter().map(|&q| m.nodes[q as usize]).collect::<Vec<_>>();
                let v = super::hex::volume(&xyz(&self));
                if v.abs() <= 1e-12 * size.powi(3) {
                    return Err(format!("Element {} of the mesh is flat (no volume).", t + 1));
                }
                if v < 0.0 {
                    let old = self.tets[t].clone();
                    let el = &mut self.tets[t];
                    for i in 0..8 {
                        el[i] = old[MIRROR[i]];
                    }
                    if per == 20 {
                        for (e, &(a, b)) in EDGES.iter().enumerate() {
                            el[8 + e] = old[8 + edge_of(MIRROR[a], MIRROR[b]).unwrap_or(e)];
                        }
                    }
                }
                if worst_jacobian(&xyz(&self)) <= 1e-6 {
                    return Err(format!("Element {} of the mesh is turned inside out or folded (its Jacobian is not above zero everywhere inside it); remesh it.", t + 1));
                }
            }
        } else {
            for t in 0..self.tets.len() {
                let v = self.vol6(t);
                if v.abs() <= 1e-12 * size.powi(3) {
                    return Err(format!("Element {} of the mesh is flat (no volume).", t + 1));
                }
                if v < 0.0 {
                    let el = &mut self.tets[t];
                    el.swap(1, 2);
                    if per == 10 {
                        let m = [el[4], el[5], el[6], el[7], el[8], el[9]];
                        el[4..10].copy_from_slice(&[m[2], m[1], m[0], m[3], m[5], m[4]]);
                    }
                }
            }
        }
        // The outer surface: the facets that only one element has (by their sorted corners).
        let nc = self.facet_corners();
        let key = |t: &TetMesh, e: usize, k: usize| {
            let f = t.facet(e, k);
            let mut c = [u32::MAX; 4];
            c[..nc].copy_from_slice(&f[..nc]);
            c.sort_unstable();
            c
        };
        let mut seen: HashMap<[u32; 4], (u32, u8, u32)> = HashMap::new();
        for e in 0..self.tets.len() {
            for k in 0..self.faces_per() {
                let s = seen.entry(key(&self, e, k)).or_insert((e as u32, k as u8, 0));
                s.2 += 1;
            }
        }
        let mut outer: Vec<(u32, u8)> = seen.values().filter(|s| s.2 == 1).map(|s| (s.0, s.1)).collect();
        outer.sort_unstable();
        let by_key: HashMap<[u32; 4], usize> = outer.iter().enumerate().map(|(i, &(e, k))| (key(&self, e as usize, k as usize), i)).collect();
        let mut owner = vec![usize::MAX; outer.len()];
        let mut faces = vec![];
        for (name, tris) in named {
            let mut f: Vec<(u32, u8)> = vec![];
            for c in tris {
                if c.len() != nc {
                    continue;
                }
                let mut k = [u32::MAX; 4];
                k[..nc].copy_from_slice(&c);
                k.sort_unstable();
                if let Some(&i) = by_key.get(&k) {
                    if owner[i] == usize::MAX {
                        owner[i] = faces.len();
                        f.push(outer[i]);
                    }
                }
            }
            if !f.is_empty() {
                faces.push(FaceSet { name, facets: f });
            }
        }
        // Split the rest where the surface turns sharply.
        let normal = |m: &TetMesh, (e, k): (u32, u8)| {
            let n = m.facet_normal(e as usize, k as usize);
            let l = dot(n, n).sqrt().max(1e-300);
            n.map(|v| v / l)
        };
        let sides = |m: &TetMesh, (e, k): (u32, u8)| {
            let f = m.facet(e as usize, k as usize);
            (0..nc).map(|r| (f[r].min(f[(r + 1) % nc]), f[r].max(f[(r + 1) % nc]))).collect::<Vec<_>>()
        };
        let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (i, &fk) in outer.iter().enumerate() {
            for ab in sides(&self, fk) {
                by_edge.entry(ab).or_default().push(i);
            }
        }
        let cos_max = 35f64.to_radians().cos();
        let mut auto = 0;
        for start in 0..outer.len() {
            if owner[start] != usize::MAX {
                continue;
            }
            let id = faces.len();
            auto += 1;
            let mut f = vec![];
            let mut stack = vec![start];
            owner[start] = id;
            while let Some(i) = stack.pop() {
                f.push(outer[i]);
                let ni = normal(&self, outer[i]);
                for ab in sides(&self, outer[i]) {
                    for &j in &by_edge[&ab] {
                        if owner[j] == usize::MAX && dot(ni, normal(&self, outer[j])) >= cos_max {
                            owner[j] = id;
                            stack.push(j);
                        }
                    }
                }
            }
            faces.push(FaceSet { name: format!("Face {auto}"), facets: f });
        }
        self.faces = faces;
        Ok(self)
    }

    /// A typical length: the size of the box round the mesh.
    pub fn size(&self) -> f64 {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &self.nodes {
            for c in 0..3 {
                lo[c] = lo[c].min(p[c]);
                hi[c] = hi[c].max(p[c]);
            }
        }
        (0..3).map(|c| hi[c] - lo[c]).fold(0.0, f64::max).max(1e-300)
    }

    /// The centre of a face (the mean of its facets' corners), for finding it by where it is.
    pub fn face_centre(&self, f: usize) -> [f64; 3] {
        let mut s = [0.0; 3];
        let mut n = 0.0f64;
        for &(e, k) in &self.faces[f].facets {
            for &i in &self.facet(e as usize, k as usize)[..self.facet_corners()] {
                for c in 0..3 {
                    s[c] += self.nodes[i as usize][c];
                }
                n += 1.0;
            }
        }
        s.map(|v| v / n.max(1.0))
    }

    /// The first face whose every corner node satisfies `inside` (for the benchmarks and examples).
    pub fn face_where(&self, inside: impl Fn([f64; 3]) -> bool) -> Option<u32> {
        (0..self.faces.len()).find(|&f| self.faces[f].facets.iter().all(|&(e, k)| self.facet(e as usize, k as usize)[..self.facet_corners()].iter().all(|&i| inside(self.nodes[i as usize])))).map(|f| f as u32)
    }
}

/// Check a stored mesh holds together (a model read from a file): a known order, every element's
/// nodes there, numbers finite, faces on real elements.
pub fn valid(m: &TetMesh) -> Result<(), String> {
    if !(1..=2).contains(&m.order) {
        return Err("The imported mesh has an unknown element order.".into());
    }
    let per = m.per();
    if m.tets.is_empty() || m.nodes.len() > MAX_NODES || m.nodes.iter().flatten().any(|v| !v.is_finite()) {
        return Err("The imported mesh is empty, too large or has a coordinate that is not a number.".into());
    }
    if m.tets.iter().any(|e| e.len() != per || e.iter().any(|&i| i as usize >= m.nodes.len())) {
        return Err("An element of the imported mesh refers to a node that is not there.".into());
    }
    if m.faces.iter().any(|f| f.facets.iter().any(|&(e, k)| e as usize >= m.tets.len() || k as usize >= m.faces_per())) {
        return Err("A face of the imported mesh refers to an element that is not there.".into());
    }
    Ok(())
}

/// A structured tetrahedral mesh of a mapped box: `n` cells along each of u, v, w in [0, 1]³, each
/// cut into six tetrahedra about its diagonal, placed in space by `map` (mid-edge nodes are mapped
/// too, so curved shapes are followed). For the benchmarks and examples.
pub fn grid(n: [usize; 3], order: u8, map: impl Fn([f64; 3]) -> [f64; 3]) -> Result<TetMesh, String> {
    let id = |i: usize, j: usize, k: usize| (i + (n[0] + 1) * (j + (n[1] + 1) * k)) as u32;
    let mut nodes = vec![];
    for k in 0..=n[2] {
        for j in 0..=n[1] {
            for i in 0..=n[0] {
                nodes.push(map([i as f64 / n[0] as f64, j as f64 / n[1] as f64, k as f64 / n[2] as f64]));
            }
        }
    }
    let param = |q: u32| {
        let q = q as usize;
        let (i, r) = (q % (n[0] + 1), q / (n[0] + 1));
        [i as f64 / n[0] as f64, (r % (n[1] + 1)) as f64 / n[1] as f64, (r / (n[1] + 1)) as f64 / n[2] as f64]
    };
    let mut tets = vec![];
    let mut mids: HashMap<(u32, u32), u32> = HashMap::new();
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                let v = |b: [usize; 3]| id(i + b[0], j + b[1], k + b[2]);
                for perm in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
                    let mut b = [0usize; 3];
                    let mut el = vec![v(b)];
                    for &a in &perm {
                        b[a] = 1;
                        el.push(v(b));
                    }
                    if order == 2 {
                        for (p, q) in EDGES {
                            let (a, c) = (el[p].min(el[q]), el[p].max(el[q]));
                            let m = *mids.entry((a, c)).or_insert_with(|| {
                                let (pa, pc) = (param(a), param(c));
                                nodes.push(map([(pa[0] + pc[0]) / 2.0, (pa[1] + pc[1]) / 2.0, (pa[2] + pc[2]) / 2.0]));
                                (nodes.len() - 1) as u32
                            });
                            el.push(m);
                        }
                    }
                    tets.push(el);
                }
            }
        }
    }
    TetMesh { nodes, tets, order, faces: vec![], material: 1, source: "Structured mesh".into(), ..Default::default() }.finish(vec![])
}

/// A structured hexahedral mesh of a mapped box (0.11.2): `n` cells along each of u, v, w in
/// [0, 1]³, each one 8-node (`order` 1) or 20-node (`order` 2) hexahedron, placed in space by `map`
/// (mid-edge nodes are mapped too, so curved shapes are followed). For the benchmarks and examples.
pub fn hex_grid(n: [usize; 3], order: u8, map: impl Fn([f64; 3]) -> [f64; 3]) -> Result<TetMesh, String> {
    let id = |i: usize, j: usize, k: usize| (i + (n[0] + 1) * (j + (n[1] + 1) * k)) as u32;
    let par = |i: usize, j: usize, k: usize| [i as f64 / n[0] as f64, j as f64 / n[1] as f64, k as f64 / n[2] as f64];
    let mut nodes = vec![];
    for k in 0..=n[2] {
        for j in 0..=n[1] {
            for i in 0..=n[0] {
                nodes.push(map(par(i, j, k)));
            }
        }
    }
    let mut mids: HashMap<(u32, u32), u32> = HashMap::new();
    let mut els = vec![];
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                let at = super::hex::CORNER.map(|c| [i + (c[0] > 0.0) as usize, j + (c[1] > 0.0) as usize, k + (c[2] > 0.0) as usize]);
                let mut el: Vec<u32> = at.iter().map(|q| id(q[0], q[1], q[2])).collect();
                if order == 2 {
                    for (a, b) in super::hex::EDGES {
                        let (p, q) = (el[a].min(el[b]), el[a].max(el[b]));
                        let m = *mids.entry((p, q)).or_insert_with(|| {
                            let (u, v) = (par(at[a][0], at[a][1], at[a][2]), par(at[b][0], at[b][1], at[b][2]));
                            nodes.push(map([0, 1, 2].map(|c| (u[c] + v[c]) / 2.0)));
                            (nodes.len() - 1) as u32
                        });
                        el.push(m);
                    }
                }
                els.push(el);
            }
        }
    }
    TetMesh { nodes, tets: els, order: if order == 2 { 2 } else { 1 }, material: 1, source: "Structured mesh".into(), hex: true, ..Default::default() }.finish(vec![])
}

// ---------- reading meshes ----------

/// Read a Gmsh mesh (`.msh`, ASCII, format 2.2 or 4.1), coordinates times `scale` (to metres).
/// Physical surfaces become named faces.
pub fn read_msh(text: &str, scale: f64) -> Result<TetMesh, String> {
    let sec = |name: &str| -> Option<Vec<&str>> {
        let start = text.find(&format!("${name}"))?;
        let body = &text[start..];
        let end = body.find(&format!("$End{name}"))?;
        Some(body[..end].lines().skip(1).map(str::trim).filter(|l| !l.is_empty()).collect())
    };
    let fmt = sec("MeshFormat").ok_or("This is not a Gmsh mesh file (no $MeshFormat).")?;
    let head: Vec<&str> = fmt.first().ok_or("The $MeshFormat section is empty.")?.split_whitespace().collect();
    let version: f64 = head.first().and_then(|v| v.parse().ok()).ok_or("The mesh format version cannot be read.")?;
    if head.get(1) == Some(&"1") {
        return Err("This Gmsh file is binary; save it as ASCII (File › Export, uncheck Binary).".into());
    }
    let num = |s: &str| s.parse::<f64>().map_err(|_| format!("“{s}” in the mesh file is not a number."));
    let int = |s: &str| s.parse::<usize>().map_err(|_| format!("“{s}” in the mesh file is not a whole number."));
    let names_of = |d: &str| -> HashMap<usize, String> {
        sec("PhysicalNames").map(|l| l.iter().skip(1).filter_map(|x| {
            let mut p = x.splitn(3, ' ');
            let (dim, tag, name) = (p.next()?, p.next()?, p.next()?);
            (dim == d).then(|| (tag.parse().ok(), name.trim().trim_matches('"').to_string())).and_then(|(t, n)| t.map(|t| (t, n)))
        }).collect()).unwrap_or_default()
    };
    let names = names_of("2");
    // 0.11.5: physical volumes, so each element's solid is read, not guessed.
    let vol_names = names_of("3");
    let mut index: HashMap<usize, u32> = HashMap::new();
    let mut nodes: Vec<[f64; 3]> = vec![];
    let lines = sec("Nodes").ok_or("The mesh file has no $Nodes.")?;
    let mut add = |tag: usize, x: &[&str]| -> Result<(), String> {
        if x.len() < 3 {
            return Err("A node line has fewer than three coordinates.".into());
        }
        index.insert(tag, nodes.len() as u32);
        nodes.push([num(x[0])? * scale, num(x[1])? * scale, num(x[2])? * scale]);
        Ok(())
    };
    // Tetrahedra (type 4: 4 nodes; 11: 10 nodes), hexahedra (0.11.2; 5: 8 nodes, 17: 20 nodes),
    // and triangles (2: 3; 9: 6) and quadrilaterals (3: 4; 16: 8) with their physical surface
    // (2.2: the first tag; 4.1: by the entity's physical tags), by their corners.
    let mut tets: Vec<Vec<usize>> = vec![];
    let mut hexes: Vec<Vec<usize>> = vec![];
    // 0.11.5: each tetrahedron's and hexahedron's physical volume (0: none).
    let (mut tet_vol, mut hex_vol): (Vec<usize>, Vec<usize>) = (vec![], vec![]);
    let mut tris: Vec<(usize, Vec<usize>)> = vec![];
    // Other solid elements (prisms, pyramids, 27-node hexahedra…), and other elements of any kind.
    let (mut solid_other, mut hex27, mut other) = (0usize, 0usize, 0usize);
    if version < 3.0 {
        for l in lines.iter().skip(1) {
            let x: Vec<&str> = l.split_whitespace().collect();
            if x.len() < 4 {
                return Err("A node line has fewer than three coordinates.".into());
            }
            add(int(x[0])?, &x[1..])?;
        }
        for l in sec("Elements").ok_or("The mesh file has no $Elements.")?.iter().skip(1) {
            let x: Vec<usize> = l.split_whitespace().map(int).collect::<Result<_, _>>()?;
            if x.len() < 3 {
                continue;
            }
            let (ty, ntags) = (x[1], x[2]);
            let nodes_at = 3 + ntags;
            let phys = if ntags > 0 { *x.get(3).ok_or("An element line is too short.")? } else { 0 };
            match ty {
                4 | 11 => {
                    tets.push(x.get(nodes_at..).ok_or("An element line is too short.")?.to_vec());
                    tet_vol.push(phys);
                }
                5 | 17 => {
                    hexes.push(x.get(nodes_at..).ok_or("An element line is too short.")?.to_vec());
                    hex_vol.push(phys);
                }
                2 | 9 if x.len() >= nodes_at + 3 => tris.push((phys, x[nodes_at..nodes_at + 3].to_vec())),
                3 | 16 if x.len() >= nodes_at + 4 => tris.push((phys, x[nodes_at..nodes_at + 4].to_vec())),
                15 | 1 | 8 | 2 | 9 | 3 | 16 => {}
                12 => hex27 += 1,
                6 | 7 | 13 | 14 | 18 | 19 => solid_other += 1,
                _ => other += 1,
            }
        }
    } else {
        // 4.1: the surfaces' physical tags from $Entities.
        let mut surf_phys: HashMap<usize, usize> = HashMap::new();
        let mut vol_phys: HashMap<usize, usize> = HashMap::new();
        if let Some(ent) = sec("Entities") {
            let c: Vec<usize> = ent.first().ok_or("The $Entities section is empty.")?.split_whitespace().map(int).collect::<Result<_, _>>()?;
            let skip = c.first().copied().unwrap_or(0) + c.get(1).copied().unwrap_or(0);
            let ns = c.get(2).copied().unwrap_or(0);
            for (k, l) in ent.iter().skip(1 + skip).take(ns + c.get(3).copied().unwrap_or(0)).enumerate() {
                let x: Vec<&str> = l.split_whitespace().collect();
                if x.len() > 8 && int(x[7]).unwrap_or(0) > 0 {
                    if k < ns { surf_phys.insert(int(x[0])?, int(x[8])?); } else { vol_phys.insert(int(x[0])?, int(x[8])?); }
                }
            }
        }
        let mut i = 1;
        while i < lines.len() {
            let h: Vec<usize> = lines[i].split_whitespace().map(int).collect::<Result<_, _>>()?;
            let count = *h.get(3).ok_or("A $Nodes block header is too short.")?;
            let tags: Vec<usize> = lines.get(i + 1..i + 1 + count).ok_or("A $Nodes block is cut short.")?.iter().map(|t| int(t)).collect::<Result<_, _>>()?;
            for (j, t) in tags.iter().enumerate() {
                let x: Vec<&str> = lines.get(i + 1 + count + j).ok_or("A $Nodes block is cut short.")?.split_whitespace().collect();
                add(*t, &x)?;
            }
            i += 1 + 2 * count;
        }
        let el = sec("Elements").ok_or("The mesh file has no $Elements.")?;
        let mut i = 1;
        while i < el.len() {
            let h: Vec<usize> = el[i].split_whitespace().map(int).collect::<Result<_, _>>()?;
            if h.len() < 4 {
                return Err("An $Elements block header is too short.".into());
            }
            let (dim, ent, ty, count) = (h[0], h[1], h[2], h[3]);
            for l in el.get(i + 1..i + 1 + count).ok_or("An $Elements block is cut short.")? {
                let x: Vec<usize> = l.split_whitespace().map(int).collect::<Result<_, _>>()?;
                match ty {
                    4 | 11 => {
                        tets.push(x.get(1..).ok_or("An element line is empty.")?.to_vec());
                        tet_vol.push(vol_phys.get(&ent).copied().unwrap_or(0));
                    }
                    5 | 17 => {
                        hexes.push(x.get(1..).ok_or("An element line is empty.")?.to_vec());
                        hex_vol.push(vol_phys.get(&ent).copied().unwrap_or(0));
                    }
                    2 | 9 if dim == 2 && x.len() >= 4 => tris.push((surf_phys.get(&ent).copied().unwrap_or(0), x[1..4].to_vec())),
                    3 | 16 if dim == 2 && x.len() >= 5 => tris.push((surf_phys.get(&ent).copied().unwrap_or(0), x[1..5].to_vec())),
                    15 | 1 | 8 | 2 | 9 | 3 | 16 => {}
                    12 => hex27 += 1,
                    _ if dim == 3 => solid_other += 1,
                    _ => other += 1,
                }
            }
            i += 1 + count;
        }
    }
    if hex27 > 0 {
        return Err("The mesh has 27-node hexahedra, which Datum Mesh does not read: mesh with 20-node ones (in Gmsh, Mesh.SecondOrderIncomplete = 1) or 8-node ones.".into());
    }
    if !tets.is_empty() && !hexes.is_empty() {
        return Err(format!("The mesh mixes {} tetrahedra and {} hexahedra; Datum Mesh solves meshes of one kind in this release. Mesh it all in tetrahedra, or all in hexahedra.", tets.len(), hexes.len()));
    }
    if solid_other > 0 {
        return Err(format!("The mesh has {solid_other} prisms, pyramids or other solid elements Datum Mesh does not read (a hex-dominant mesh, perhaps). Mesh it all in tetrahedra, or all in hexahedra."));
    }
    if tets.is_empty() && hexes.is_empty() && other > 0 {
        return Err("The mesh has no tetrahedra or hexahedra: it is made of other elements. Mesh it with tetrahedra or hexahedra.".into());
    }
    let hex = !hexes.is_empty();
    let els = if hex { &hexes } else { &tets };
    let order = if els.first().is_some_and(|t| t.len() == 10 || t.len() == 20) { 2 } else { 1 };
    let per = match (hex, order) { (true, 2) => 20, (true, _) => 8, (false, 2) => 10, _ => 4 };
    let look = |t: usize| index.get(&t).copied().ok_or_else(|| format!("An element refers to node {t}, which is not in the file."));
    // Gmsh's 20-node order of mid-edge nodes, by their ends.
    const GMSH20: [(usize, usize); 12] = [(0, 1), (0, 3), (0, 4), (1, 2), (1, 5), (2, 3), (2, 6), (3, 7), (4, 5), (4, 7), (5, 6), (6, 7)];
    let mut out = vec![];
    for t in els {
        if t.len() != per {
            return Err(format!("The mesh mixes linear and quadratic {}.", if hex { "hexahedra" } else { "tetrahedra" }));
        }
        let mut el: Vec<u32> = t.iter().map(|&q| look(q)).collect::<Result<_, _>>()?;
        if !hex && order == 2 {
            // Gmsh numbers the last two mid-edge nodes (2,3) then (1,3); ours (1,3) then (2,3).
            el.swap(8, 9);
        }
        if hex && order == 2 {
            let g = el.clone();
            for (i, &(a, b)) in GMSH20.iter().enumerate() {
                el[8 + super::hex::edge_of(a, b).unwrap_or(i)] = g[8 + i];
            }
        }
        out.push(el);
    }
    let mut named: Vec<(String, Vec<Vec<u32>>)> = vec![];
    for (phys, tri) in tris {
        if phys == 0 {
            continue;
        }
        let name = names.get(&phys).cloned().unwrap_or_else(|| format!("Surface {phys}"));
        let c: Vec<u32> = tri.iter().map(|&q| look(q)).collect::<Result<_, _>>()?;
        match named.iter_mut().find(|x| x.0 == name) {
            Some(x) => x.1.push(c),
            None => named.push((name, vec![c])),
        }
    }
    // 0.11.5: each element's solid from its physical volume, when every element has one.
    let vols = if hex { &hex_vol } else { &tet_vol };
    let (mut bodies, mut el_body) = (vec![], vec![]);
    if !vols.is_empty() && vols.iter().all(|&v| v > 0) {
        let mut tags: Vec<usize> = vols.clone();
        tags.sort_unstable();
        tags.dedup();
        bodies = tags.iter().map(|t| vol_names.get(t).cloned().unwrap_or_else(|| format!("Volume {t}"))).collect();
        el_body = vols.iter().map(|v| tags.binary_search(v).unwrap_or(0) as u32).collect();
    }
    let mut ms = TetMesh { nodes, tets: out, order, faces: vec![], material: 1, source: String::new(), hex, ..Default::default() }.finish_named(named)?;
    if ms.tets.len() == el_body.len() {
        ms.bodies = bodies;
        ms.el_body = el_body;
    }
    Ok(ms)
}

/// Read an `.inp` mesh in the CalculiX input format (nodes, C3D4 or C3D10 elements, or from
/// 0.11.2 C3D8, C3D8I or C3D20 ones, node sets and element-face surfaces), coordinates times `scale` (to metres). Named surfaces and node sets on
/// the outside become named faces.
pub fn read_inp(text: &str, scale: f64) -> Result<TetMesh, String> {
    let mut index: HashMap<usize, u32> = HashMap::new();
    let mut nodes: Vec<[f64; 3]> = vec![];
    let mut tets: Vec<Vec<usize>> = vec![];
    let mut tet_id: HashMap<usize, usize> = HashMap::new();
    let mut nsets: Vec<(String, Vec<usize>)> = vec![];
    let mut elsets: HashMap<String, Vec<usize>> = HashMap::new();
    let mut surfaces: Vec<(String, Vec<(String, usize)>)> = vec![];
    let mut mode = "";
    let mut per = 0;
    let mut cur = String::new();
    let mut generate = false;
    let mut pending: Vec<usize> = vec![];
    let mut other = 0;
    // 0.11.2: the kind of the element block being read, and how many of each kind:
    // tetrahedra, C3D8 (full integration), C3D8I (incompatible modes), C3D20; reduced ones refused.
    let mut kind = 0usize;
    let mut count = [0usize; 4];
    let mut reduced = String::new();
    let opt = |l: &str, k: &str| l.split(',').skip(1).find_map(|p| { let mut kv = p.splitn(2, '='); (kv.next()?.trim().eq_ignore_ascii_case(k)).then(|| kv.next().unwrap_or("").trim().to_string()) });
    let int = |s: &str| s.trim().parse::<usize>().map_err(|_| format!("“{}” in the .inp file is not a whole number.", s.trim()));
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("**") {
            continue;
        }
        if let Some(kw) = l.strip_prefix('*') {
            let k = kw.split(',').next().unwrap_or("").trim().to_ascii_uppercase();
            generate = l.to_ascii_uppercase().contains("GENERATE");
            mode = match k.as_str() {
                "NODE" => "node",
                "ELEMENT" => {
                    let ty = opt(l, "type").unwrap_or_default().to_ascii_uppercase();
                    (per, kind) = match ty.as_str() {
                        // 0.11.3: the plain types only. Modified (C3D10M), hybrid (…H), coupled
                        // (…T) and reduced (…R) forms were read as plain ones (but R), with no word.
                        "C3D10" => (10, 0),
                        "C3D4" => (4, 0),
                        "C3D8" => (8, 1),
                        "C3D8I" => (8, 2),
                        "C3D20" => (20, 3),
                        _ => (0, 0),
                    };
                    if per == 0 {
                        if ["C3D4", "C3D8", "C3D10", "C3D20"].iter().any(|f| ty.strip_prefix(f).is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphabetic()))) {
                            reduced = ty.clone();
                        } else if ty.starts_with("C3D") {
                            other += 1;
                        }
                        ""
                    } else {
                        cur = opt(l, "elset").unwrap_or_default().to_ascii_uppercase();
                        "elem"
                    }
                }
                "NSET" => {
                    cur = opt(l, "nset").unwrap_or_default();
                    nsets.push((cur.clone(), vec![]));
                    "nset"
                }
                "ELSET" => {
                    cur = opt(l, "elset").unwrap_or_default().to_ascii_uppercase();
                    "elset"
                }
                "SURFACE" => {
                    if opt(l, "type").is_some_and(|t| t.eq_ignore_ascii_case("node")) {
                        ""
                    } else {
                        surfaces.push((opt(l, "name").unwrap_or_else(|| "Surface".into()), vec![]));
                        "surface"
                    }
                }
                _ => "",
            };
            continue;
        }
        let parts: Vec<&str> = l.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        match mode {
            "node" => {
                if parts.len() < 4 {
                    return Err("A *NODE line needs a number and three coordinates.".into());
                }
                let p = |i: usize| parts[i].parse::<f64>().map_err(|_| format!("“{}” in the .inp file is not a number.", parts[i]));
                index.insert(int(parts[0])?, nodes.len() as u32);
                nodes.push([p(1)? * scale, p(2)? * scale, p(3)? * scale]);
            }
            "elem" => {
                // An element may run over several lines.
                for p in &parts {
                    pending.push(int(p)?);
                }
                if pending.len() > per {
                    let id = pending[0];
                    tet_id.insert(id, tets.len());
                    if !cur.is_empty() {
                        elsets.entry(cur.clone()).or_default().push(id);
                    }
                    tets.push(pending[1..=per].to_vec());
                    count[kind] += 1;
                    pending.clear();
                }
            }
            "nset" | "elset" => {
                let ids: Vec<usize> = if generate && parts.len() >= 2 {
                    let (a, b, s) = (int(parts[0])?, int(parts[1])?, parts.get(2).map(|x| int(x)).transpose()?.unwrap_or(1).max(1));
                    (a..=b.min(a + 1_000_000)).step_by(s).collect()
                } else {
                    parts.iter().filter_map(|p| p.parse().ok()).collect()
                };
                if mode == "nset" {
                    if let Some(s) = nsets.last_mut() {
                        s.1.extend(ids);
                    }
                } else {
                    elsets.entry(cur.clone()).or_default().extend(ids);
                }
            }
            "surface" if parts.len() >= 2 => {
                // The face's number, 1 to 6 (mapped to the element's own faces below).
                let face = match parts[1].to_ascii_uppercase().as_str() {
                    "S1" => 1,
                    "S2" => 2,
                    "S3" => 3,
                    "S4" => 4,
                    "S5" => 5,
                    "S6" => 6,
                    _ => continue,
                };
                if let Some(s) = surfaces.last_mut() {
                    s.1.push((parts[0].to_ascii_uppercase(), face));
                }
            }
            _ => {}
        }
    }
    if !reduced.is_empty() {
        let suffix = reduced.trim_start_matches(|c: char| !c.is_ascii_digit()).trim_start_matches(|c: char| c.is_ascii_digit());
        let why = if suffix.contains('R') {
            "reduced integration"
        } else if suffix.contains('H') {
            "hybrid: pressure as an unknown of its own"
        } else if suffix.contains('M') {
            "a modified element"
        } else if suffix.contains('T') {
            "coupled with temperature"
        } else {
            "a variant of the plain element"
        };
        return Err(format!("The .inp file has {reduced} elements ({why}), which Datum Mesh does not solve yet, and reading them as plain ones would give another answer: use C3D4, C3D10, C3D8, C3D8I or C3D20."));
    }
    if tets.is_empty() {
        return Err(if other > 0 { "The .inp file has no tetrahedra or hexahedra: its solid elements are of another kind (wedges, pyramids…). Mesh it with C3D4, C3D10, C3D8I or C3D20.".into() } else { "The .inp file has no C3D4, C3D10, C3D8, C3D8I or C3D20 elements.".into() });
    }
    if other > 0 {
        return Err("The .inp file has solid elements of another kind too (wedges, pyramids…); Datum Mesh solves meshes of one kind in this release. Mesh it all with C3D4, C3D10, C3D8I or C3D20.".into());
    }
    if count[0] > 0 && count[1..].iter().any(|c| *c > 0) {
        return Err("The .inp file mixes tetrahedra and hexahedra; Datum Mesh solves meshes of one kind in this release. Mesh it all in tetrahedra, or all in hexahedra.".into());
    }
    if count[1] > 0 && count[2] > 0 {
        return Err("The .inp file mixes C3D8 and C3D8I elements; give them all one type.".into());
    }
    let hex = count[0] == 0;
    let order = if tets[0].len() == 10 || tets[0].len() == 20 { 2 } else { 1 };
    let look = |t: usize| index.get(&t).copied().ok_or_else(|| format!("An element refers to node {t}, which is not in the file."));
    let out: Vec<Vec<u32>> = tets.iter().map(|t| t.iter().map(|&q| look(q)).collect::<Result<Vec<u32>, String>>()).collect::<Result<_, _>>()?;
    if out.iter().any(|t| t.len() != out[0].len()) {
        return Err(if hex { "The .inp file mixes 8-node and 20-node hexahedra." } else { "The .inp file mixes C3D4 and C3D10 elements." }.into());
    }
    // A face number's corners: tetrahedra S1–S4 are the faces opposite corners 3, 2, 0, 1;
    // hexahedra S1–S6 are `hex::FACES` in order.
    let corners_of = |el: &[u32], s: usize| -> Vec<u32> {
        if hex {
            super::hex::FACES[s - 1].iter().map(|&i| el[i]).collect()
        } else {
            FACES[[3, 2, 0, 1][(s - 1).min(3)]].iter().map(|&i| el[i]).collect()
        }
    };
    let mut named: Vec<(String, Vec<Vec<u32>>)> = vec![];
    for (name, list) in surfaces {
        let mut tris = vec![];
        for (set, k) in list {
            // 0.11.3: a surface naming an element set or an element the file does not have, or
            // a fifth face of a tetrahedron, came out short with no word; it is refused now.
            let els: Vec<usize> = match set.parse::<usize>() {
                Ok(e) => vec![e],
                Err(_) => elsets.get(&set).cloned().ok_or_else(|| format!("The .inp file's surface {name} names the element set {set}, which the file does not have."))?,
            };
            if !hex && k > 4 {
                return Err(format!("The .inp file's surface {name} names face S{k} of a tetrahedron, which has four (S1 to S4)."));
            }
            for e in els {
                let t = tet_id.get(&e).ok_or_else(|| format!("The .inp file's surface {name} names element {e}, which is not a tetrahedron or hexahedron of the file."))?;
                tris.push(corners_of(&out[*t], k));
            }
        }
        named.push((name, tris));
    }
    // Node sets: the outer facets whose corners are all in the set (found after finishing).
    let mesh = TetMesh { nodes, tets: out, order, faces: vec![], material: 1, source: String::new(), hex, full: count[1] > 0, ..Default::default() };
    let corner_sets: Vec<(String, std::collections::HashSet<u32>)> = nsets.into_iter().filter(|s| !s.0.is_empty()).map(|(n, ids)| (n, ids.into_iter().filter_map(|i| index.get(&i).copied()).collect())).collect();
    let probe = mesh.clone().finish(vec![])?;
    let nc = probe.facet_corners();
    for (name, set) in corner_sets {
        let tris: Vec<Vec<u32>> = probe.faces.iter().flat_map(|f| f.facets.iter()).map(|&(e, k)| probe.facet(e as usize, k as usize)[..nc].to_vec()).filter(|c| c.iter().all(|i| set.contains(i))).collect();
        if !tris.is_empty() && !named.iter().any(|x| x.0 == name) {
            named.push((name, tris));
        }
    }
    mesh.finish_named(named)
}

// ---------- the element ----------

/// Shape functions of a tetrahedron and their derivatives in (ξ, η, ζ) (L1 = ξ, L2 = η, L3 = ζ).
fn shape(order: u8, x: [f64; 3]) -> (Vec<f64>, Vec<[f64; 3]>) {
    let l = [1.0 - x[0] - x[1] - x[2], x[0], x[1], x[2]];
    // dL/d(ξ, η, ζ).
    let dl: [[f64; 3]; 4] = [[-1.0, -1.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    if order == 1 {
        return (l.to_vec(), dl.to_vec());
    }
    let mut n = vec![];
    let mut d = vec![];
    for i in 0..4 {
        n.push(l[i] * (2.0 * l[i] - 1.0));
        d.push(dl[i].map(|v| v * (4.0 * l[i] - 1.0)));
    }
    for (a, b) in EDGES {
        n.push(4.0 * l[a] * l[b]);
        d.push([0, 1, 2].map(|c| 4.0 * (dl[a][c] * l[b] + l[a] * dl[b][c])));
    }
    (n, d)
}

/// Global gradients of the shape functions at a point, the functions, and det J.
pub(crate) fn grads(xyz: &[[f64; 3]], order: u8, x: [f64; 3]) -> (Vec<[f64; 3]>, Vec<f64>, f64) {
    let (n, d) = shape(order, x);
    let mut j = [[0.0; 3]; 3];
    for (p, dn) in xyz.iter().zip(&d) {
        for r in 0..3 {
            for c in 0..3 {
                j[r][c] += p[r] * dn[c];
            }
        }
    }
    let det = j[0][0] * (j[1][1] * j[2][2] - j[1][2] * j[2][1]) - j[0][1] * (j[1][0] * j[2][2] - j[1][2] * j[2][0]) + j[0][2] * (j[1][0] * j[2][1] - j[1][1] * j[2][0]);
    let inv = [
        [(j[1][1] * j[2][2] - j[1][2] * j[2][1]) / det, (j[0][2] * j[2][1] - j[0][1] * j[2][2]) / det, (j[0][1] * j[1][2] - j[0][2] * j[1][1]) / det],
        [(j[1][2] * j[2][0] - j[1][0] * j[2][2]) / det, (j[0][0] * j[2][2] - j[0][2] * j[2][0]) / det, (j[0][2] * j[1][0] - j[0][0] * j[1][2]) / det],
        [(j[1][0] * j[2][1] - j[1][1] * j[2][0]) / det, (j[0][1] * j[2][0] - j[0][0] * j[2][1]) / det, (j[0][0] * j[1][1] - j[0][1] * j[1][0]) / det],
    ];
    let g = d.iter().map(|dn| [0, 1, 2].map(|r| inv[0][r] * dn[0] + inv[1][r] * dn[1] + inv[2][r] * dn[2])).collect();
    (g, n, det)
}

/// Gauss points in the tetrahedron (ξ, η, ζ, weight; weights sum to 1/6): one point for linear
/// elements, four (exact to degree 2) for quadratic ones.
pub(crate) fn rule(order: u8) -> Vec<([f64; 3], f64)> {
    if order == 1 {
        return vec![([0.25; 3], 1.0 / 6.0)];
    }
    let (a, b) = (0.585_410_196_624_968_5, 0.138_196_601_125_010_5);
    vec![([b, b, b], 1.0 / 24.0), ([a, b, b], 1.0 / 24.0), ([b, a, b], 1.0 / 24.0), ([b, b, a], 1.0 / 24.0)]
}

/// The natural coordinates of the nodes, in element order.
fn node_ref(order: u8) -> Vec<[f64; 3]> {
    let c = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut v = c.to_vec();
    if order == 2 {
        for (a, b) in EDGES {
            v.push([0, 1, 2].map(|k| (c[a][k] + c[b][k]) / 2.0));
        }
    }
    v
}

/// Integration points on a facet: point, outward normal times the area element, and the facet's
/// nodes with their shape function values.
pub(super) fn facet_points(m: &TetMesh, e: usize, k: usize) -> Vec<([f64; 3], [f64; 3], Vec<(usize, f64)>)> {
    let f = m.facet(e, k);
    if m.hex {
        // 0.11.2: a 4- or 8-node quadrilateral, 2 × 2 or 3 × 3 Gauss points.
        let xyz: Vec<[f64; 3]> = f.iter().map(|&i| m.nodes[i as usize]).collect();
        return super::hex::quad_rule(f.len())
            .into_iter()
            .map(|(a, b, w)| {
                let (n, d) = super::hex::quad_shape(f.len(), a, b);
                let mut p = [0.0; 3];
                let (mut t1, mut t2) = ([0.0; 3], [0.0; 3]);
                for (i, x) in xyz.iter().enumerate() {
                    for c in 0..3 {
                        p[c] += n[i] * x[c];
                        t1[c] += d[i][0] * x[c];
                        t2[c] += d[i][1] * x[c];
                    }
                }
                (p, cross(t1, t2).map(|v| v * w), f.iter().zip(&n).map(|(&q, &s)| (q as usize, s)).collect())
            })
            .collect();
    }
    let o = if m.order == 2 { 2 } else { 1 };
    let xyz: Vec<[f64; 3]> = f.iter().map(|&i| m.nodes[i as usize]).collect();
    // The facet's own numbering: corners, then mid-nodes of (0,1), (1,2), (2,0), as `tri_n` expects.
    tri_rule(o)
        .into_iter()
        .map(|(xi, eta, w)| {
            let (n, d) = tri_n(o, xi, eta);
            let mut p = [0.0; 3];
            let (mut t1, mut t2) = ([0.0; 3], [0.0; 3]);
            for (i, x) in xyz.iter().enumerate() {
                for c in 0..3 {
                    p[c] += n[i] * x[c];
                    t1[c] += d[i][0] * x[c];
                    t2[c] += d[i][1] * x[c];
                }
            }
            let nv = cross(t1, t2).map(|v| v * w);
            (p, nv, f.iter().zip(&n).map(|(&q, &s)| (q as usize, s)).collect())
        })
        .collect()
}

// ---------- solving ----------

/// The mesh's stiffness, loads on faces and supports on faces, ready to solve (shared by the static
/// solve and the natural frequencies).
struct Built {
    sys: System,
    held: Vec<bool>,
    sup_nodes: Vec<(u32, Vec<(usize, [bool; 3])>)>,
    penalties: Vec<(u32, usize, [f64; 3])>,
    kpen: f64,
    applied: Tally,
    warnings: Vec<String>,
    /// Each element's (λ, μ, fy, ρ).
    el_props: Vec<[f64; 4]>,
    /// Faces moved by set amounts (0.7.4): the movement of each held unknown (m), zero elsewhere.
    presc: Vec<f64>,
    /// 0.11.1: reference points, springs and point masses (their unknowns follow the nodes'),
    /// the couplings solved for their slaves, and the supports on the points (id, point, held).
    extra: Option<super::refs::Extra>,
    elim: Option<crate::engine::mpc::Elim>,
    ref_sups: Vec<(u32, usize, [bool; 6])>,
    /// 0.11.10, thermal stress: each node's temperature (solved or given; None for a uniform
    /// change only), and each node's free thermal strain αΔT per element (`therm[e][i]`).
    temps: Option<Vec<f64>>,
    therm: Option<Vec<Vec<f64>>>,
    /// Each 8-node brick's share of its incompatible modes from the thermal strain.
    a0: Vec<Option<[f64; 9]>>,
    /// 0.11.11: mixed u–p elements (which, and each element's condensed form), or none.
    mixed: Option<&'static str>,
    upels: Vec<super::mixed::UpEl>,
}

/// The temperatures for thermal stress in a meshed solid (0.11.10): those `given` (heat and
/// stress together), else solved by steady conduction on the same mesh when the model has fixed
/// temperatures or convection; the change from the stress-free temperature with any uniform
/// change added. (None, None) when nothing warms.
fn temperatures_for(m: &Model, given: Option<&[f64]>, warnings: &mut Vec<String>) -> Result<(Option<Vec<f64>>, Option<Vec<f64>>), String> {
    let nn = m.volume.as_deref().map_or(0, |v| v.nodes.len());
    let uniform: f64 = m.loads.iter().filter_map(|l| if let (LoadKind::Warming { dt }, Target::Body) = (&l.kind, &l.at) { Some(*dt) } else { None }).sum();
    let heat = m.supports.iter().any(|s| matches!(s.kind, SupportKind::Temperature { .. })) || m.loads.iter().any(|l| matches!(l.kind, LoadKind::Convection { h, .. } if h > 0.0));
    let temps = match given {
        Some(t) => Some(t.to_vec()),
        None if heat => {
            let mut hm = m.clone();
            hm.analysis = Analysis::SolidHeat;
            hm.supports.retain(|s| matches!(s.kind, SupportKind::Temperature { .. }));
            hm.loads.retain(|l| matches!(l.kind, LoadKind::Flux { .. } | LoadKind::Convection { .. } | LoadKind::Heat { .. }));
            Some(temperatures(&hm).map_err(|e| format!("The temperatures for thermal stress could not be found: {e}"))?)
        }
        None => None,
    };
    if temps.is_none() && m.loads.iter().any(|l| matches!(l.kind, LoadKind::Flux { .. } | LoadKind::Heat { .. })) {
        warnings.push("Heat fluxes and generation need a fixed temperature or convection somewhere to set the temperatures for thermal stress; they were left out.".into());
    }
    let dt = match (&temps, uniform != 0.0) {
        (Some(t), _) => Some(t.iter().map(|x| x - m.t_ref + uniform).collect()),
        (None, true) => Some(vec![uniform; nn]),
        (None, false) => None,
    };
    Ok((temps, dt))
}

fn build(m: &Model) -> Result<Built, String> {
    build_t(m, false, None, false)
}

fn build_t(m: &Model, thermal: bool, given: Option<&[f64]>, nonlinear: bool) -> Result<Built, String> {
    let ms = m.volume.as_deref().ok_or("This 3D solid has no imported mesh.")?;
    // 0.11.4: a mesh with elements inside out, repeated or overlapping is refused before solving.
    super::quality::refuse(ms)?;
    let nn = ms.nodes.len();
    // 0.11.1: six unknowns for each reference point after the nodes' three.
    let n = 3 * nn + 6 * m.refs.len();
    // Each element's elastic constants, yield stress and density (λ, μ, fy, ρ).
    let mut cache: HashMap<u32, [f64; 4]> = HashMap::new();
    let mut el_props = Vec::with_capacity(ms.tets.len());
    for e in 0..ms.tets.len() {
        let id = mat_of(ms, e);
        let p = match cache.get(&id) {
            Some(p) => *p,
            None => {
                let mt = material(m, id)?;
                let p = [mt.e * mt.nu / ((1.0 + mt.nu) * (1.0 - 2.0 * mt.nu)), mt.e / (2.0 * (1.0 + mt.nu)), mt.fy, mt.rho];
                cache.insert(id, p);
                p
            }
        };
        el_props.push(p);
    }
    // 0.11.7: each element's orthotropic elasticity, where its material is orthotropic.
    let mut ortho: HashMap<u32, Option<[[f64; 6]; 6]>> = HashMap::new();
    for mt in &m.materials {
        ortho.insert(mt.id, mt.ortho());
    }
    let el_d: Vec<Option<[[f64; 6]; 6]>> = (0..ms.tets.len()).map(|e| ortho.get(&mat_of(ms, e)).copied().flatten()).collect();
    let mut sys = System::lower(n);
    let mut warnings = vec![];
    let g = m.loads.iter().filter_map(|l| if let (LoadKind::Gravity { gx, gy, gz }, Target::Body) = (&l.kind, &l.at) { Some([*gx, *gy, *gz]) } else { None }).fold([0.0; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
    // 0.11.10: thermal stress, the free thermal strain α ΔT at each element's nodes.
    let (temps, dtn) = if thermal { temperatures_for(m, given, &mut warnings)? } else { (None, None) };
    let therm: Option<Vec<Vec<f64>>> = match &dtn {
        Some(dt) => {
            let mut a: HashMap<u32, f64> = HashMap::new();
            let mut out = Vec::with_capacity(ms.tets.len());
            for (e, el) in ms.tets.iter().enumerate() {
                let id = mat_of(ms, e);
                let al = match a.get(&id) {
                    Some(v) => *v,
                    None => {
                        let v = material(m, id)?.alpha;
                        a.insert(id, v);
                        v
                    }
                };
                out.push(el.iter().map(|&q| al * dt[q as usize]).collect());
            }
            Some(out)
        }
        None => None,
    };
    let mut a0: Vec<Option<[f64; 9]>> = vec![None; if therm.is_some() && ms.hex { ms.tets.len() } else { 0 }];
    // An element's stiffness (full or its lower half, by node pairs i ≥ j) into the lower triangle.
    let put = |sys: &mut System, el: &[u32], ke: &[f64]| {
        let nd = el.len();
        for i in 0..nd {
            for j in 0..=i {
                for a in 0..3 {
                    for b in 0..if i == j { a + 1 } else { 3 } {
                        let (r, c) = (3 * el[i] as usize + a, 3 * el[j] as usize + b);
                        let v = ke[(3 * i + a) * 3 * nd + 3 * j + b];
                        if r >= c {
                            sys.add(r, c, v);
                        } else {
                            sys.add(c, r, v);
                        }
                    }
                }
            }
        }
    };
    // 0.11.11: mixed u–p elements for a nearly incompressible material (linear solves).
    let mixed = super::mixed::choose(m, ms.order, ms.hex, ms.per(), nonlinear, &mut warnings)?;
    let mut upels: Vec<super::mixed::UpEl> = vec![];
    if mixed.is_some() {
        use rayon::prelude::*;
        upels = (0..ms.tets.len())
            .into_par_iter()
            .map(|e| {
                let [lam, mu, _, _] = el_props[e];
                let kappa = lam + 2.0 * mu / 3.0;
                let xyz: Vec<[f64; 3]> = ms.tets[e].iter().map(|&q| ms.nodes[q as usize]).collect();
                let ev0: Option<Vec<f64>> = therm.as_ref().map(|th| th[e].iter().map(|v| 3.0 * v).collect());
                if ms.hex {
                    let modes = !ms.full && xyz.len() == 8;
                    let pts = super::hex::up_points(&xyz, modes, ev0.as_deref())?;
                    return super::mixed::element(&pts, mu, kappa, if modes { 9 } else { 0 });
                }
                let mut pts = vec![];
                for (x, w) in rule(ms.order) {
                    let (gd, n, det) = grads(&xyz, ms.order, x);
                    if det <= 0.0 {
                        return Err("The mesh has an element turned inside out (its mid-side nodes are too far off); remesh it.".to_string());
                    }
                    let e0 = ev0.as_ref().map_or(0.0, |v| n.iter().zip(v).map(|(a, b)| a * b).sum());
                    pts.push(super::mixed::Point { b: gd.iter().flat_map(|g| super::hex::columns(*g)).collect(), np: vec![1.0], w: w * det, ev0: e0 });
                }
                super::mixed::element(&pts, mu, kappa, 0)
            })
            .collect::<Result<Vec<_>, String>>()?;
        for (e, el) in upels.iter().enumerate() {
            let nodes = &ms.tets[e];
            put(&mut sys, nodes, &el.k);
            for (i, &q) in nodes.iter().enumerate() {
                for c in 0..3 {
                    sys.f[3 * q as usize + c] += el.f[3 * i + c];
                }
            }
        }
        // Gravity on the elements, as for displacement elements.
        if g != [0.0; 3] {
            for (e, el) in ms.tets.iter().enumerate() {
                let rho = el_props[e][3];
                if rho <= 0.0 {
                    continue;
                }
                let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
                let pts: Vec<(Vec<f64>, f64)> = if ms.hex { super::hex::rule(el.len()).into_iter().map(|(x, w)| { let (_, n, det) = super::hex::grads(&xyz, x); (n, w * det) }).collect() } else { rule(ms.order).into_iter().map(|(x, w)| { let (_, n, det) = grads(&xyz, ms.order, x); (n, w * det) }).collect() };
                for (n, w) in pts {
                    for (i, &q) in el.iter().enumerate() {
                        for c in 0..3 {
                            sys.f[3 * q as usize + c] += n[i] * rho * g[c] * w;
                        }
                    }
                }
            }
        }
    }
    if ms.hex && mixed.is_none() {
        // 0.11.2: hexahedra, on every core in chunks, gathered in element order (so the answer
        // does not depend on the number of cores).
        use rayon::prelude::*;
        let nd = ms.per();
        sys.k.reserve(ms.tets.len() * 3 * nd * (3 * nd + 1) / 2);
        let all: Vec<usize> = (0..ms.tets.len()).collect();
        for chunk in all.chunks(4096) {
            let done: Vec<Result<(Vec<f64>, Vec<f64>, Option<[f64; 9]>), String>> = chunk
                .par_iter()
                .map(|&e| {
                    let [lam, mu, _, rho] = el_props[e];
                    let xyz: Vec<[f64; 3]> = ms.tets[e].iter().map(|&q| ms.nodes[q as usize]).collect();
                    let st = match &el_d[e] {
                        Some(d) => super::hex::stiffness_d(&xyz, d, !ms.full)?,
                        None => super::hex::stiffness(&xyz, lam, mu, !ms.full)?,
                    };
                    let mut fe = vec![0.0; 3 * nd];
                    if rho > 0.0 && g != [0.0; 3] {
                        for (x, w) in super::hex::rule(nd) {
                            let (_, n, det) = super::hex::grads(&xyz, x);
                            for i in 0..nd {
                                for c in 0..3 {
                                    fe[3 * i + c] += n[i] * rho * g[c] * w * det;
                                }
                            }
                        }
                    }
                    let mut ea0 = None;
                    if let Some(th) = &therm {
                        let (ft, a) = super::hex::thermal(&xyz, lam, mu, &th[e], !ms.full)?;
                        for (f, v) in fe.iter_mut().zip(ft) {
                            *f += v;
                        }
                        ea0 = a;
                    }
                    Ok((st.k, fe, ea0))
                })
                .collect();
            for (&e, r) in chunk.iter().zip(done) {
                let (ke, fe, ea0) = r?;
                if let Some(slot) = a0.get_mut(e) {
                    *slot = ea0;
                }
                let el = &ms.tets[e];
                put(&mut sys, el, &ke);
                for (i, &q) in el.iter().enumerate() {
                    for c in 0..3 {
                        sys.f[3 * q as usize + c] += fe[3 * i + c];
                    }
                }
            }
        }
    }
    let rule = rule(ms.order);
    for ((el, &[lam, mu, _, rho]), od) in ms.tets.iter().zip(&el_props).zip(&el_d).filter(|_| !ms.hex && mixed.is_none()) {
        let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
        let nd = el.len();
        let mut ke = vec![0.0; 9 * nd * nd];
        for &(x, w) in &rule {
            let (gd, n, det) = grads(&xyz, ms.order, x);
            if det <= 0.0 {
                return Err("The mesh has an element turned inside out (its mid-side nodes are too far off); remesh it.".into());
            }
            let w = w * det;
            for i in 0..nd {
                for j in 0..=i {
                    if let Some(d) = od {
                        let bl = super::elastic::block_d(gd[i], gd[j], d);
                        for a in 0..3 {
                            for b in 0..3 {
                                ke[(3 * i + a) * 3 * nd + 3 * j + b] += w * bl[a][b];
                            }
                        }
                        continue;
                    }
                    let dij = dot(gd[i], gd[j]);
                    for a in 0..3 {
                        for b in 0..3 {
                            ke[(3 * i + a) * 3 * nd + 3 * j + b] += w * (lam * gd[i][a] * gd[j][b] + mu * (gd[i][b] * gd[j][a] + if a == b { dij } else { 0.0 }));
                        }
                    }
                }
                if rho > 0.0 && g != [0.0; 3] {
                    for c in 0..3 {
                        sys.f[3 * el[i] as usize + c] += n[i] * rho * g[c] * w;
                    }
                }
            }
        }
        put(&mut sys, el, &ke);
    }
    if let (Some(th), false, None) = (&therm, ms.hex, mixed) {
        // f = ∫ Bᵀ σ₀ dV, σ₀ = (3λ + 2μ) α ΔT on the normal components (isotropic; 0.11.10), by
        // the 14-point rule (exact for 10-node tetrahedra: B linear, ΔT quadratic).
        let r14 = rule14();
        for (e, el) in ms.tets.iter().enumerate() {
            let [lam, mu, _, _] = el_props[e];
            let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
            for &(x, w) in &r14 {
                let (gd, n, det) = grads(&xyz, ms.order, x);
                let s0 = (3.0 * lam + 2.0 * mu) * n.iter().zip(&th[e]).map(|(a, b)| a * b).sum::<f64>() * w * det;
                for (i, gi) in gd.iter().enumerate() {
                    for c in 0..3 {
                        sys.f[3 * el[i] as usize + c] += gi[c] * s0;
                    }
                }
            }
        }
    }
    // Loads on faces (0.11.1: or on a set of faces, all of them as one).
    let face = |at: &Target| facets_on(m, ms, at);
    let points = |fs: &[(u32, u8)]| fs.iter().flat_map(|&(e, k)| facet_points(ms, e as usize, k as usize)).collect::<Vec<_>>();
    for l in &m.loads {
        match (&l.kind, face(&l.at).as_deref()) {
            (LoadKind::Pressure { .. } | LoadKind::Traction { .. }, Some(fs)) => {
                let pts = points(fs);
                let area: f64 = pts.iter().map(|(_, nv, _)| dot(*nv, *nv).sqrt()).sum();
                for (_, nv, ns) in pts {
                    let da = dot(nv, nv).sqrt();
                    let tr = match l.kind {
                        LoadKind::Pressure { p } => nv.map(|v| -p * v),
                        LoadKind::Traction { fx, fy, fz, total } => {
                            let s = if total { da / area.max(1e-300) } else { da };
                            [fx * s, fy * s, fz * s]
                        }
                        _ => [0.0; 3],
                    };
                    for (q, s) in ns {
                        for c in 0..3 {
                            sys.f[3 * q + c] += s * tr[c];
                        }
                    }
                }
            }
            // A remote force and moment (0.7.7): a distributing coupling, the traction linear over
            // the face, t = F/A + a × r with r from the face's centre c and a = J⁻¹ M_c, where
            // J = ∫ (|r|² I − r rᵀ) dA, so that ∫ t dA = F and ∫ r × t dA = M_c exactly; at the
            // nodes f_i = ∫ N_i t dA (0.11.1: the spread shared with reference points, `refs`).
            (LoadKind::Remote { at, f, m: mo }, Some(fs)) => {
                let sp = super::refs::Spread::of_facets(ms, fs);
                if sp.area <= 0.0 {
                    warnings.push("A remote load is on a face with no area; it was left out.".into());
                    continue;
                }
                let Some(fi) = sp.forces(*at, *f, *mo) else {
                    warnings.push("A remote load's face is too small to carry a moment; it was left out.".into());
                    continue;
                };
                for (q, v) in sp.nodes.iter().zip(fi) {
                    for k in 0..3 {
                        sys.f[3 * q + k] += v[k];
                    }
                }
            }
            (LoadKind::Gravity { .. }, _) if l.at == Target::Body => {}
            // 0.11.10: thermal loads act through the temperatures (thermal stress, above).
            (LoadKind::Warming { .. } | LoadKind::Flux { .. } | LoadKind::Convection { .. } | LoadKind::Heat { .. }, _) if thermal => {}
            // Starting velocities (0.9.0) are for explicit dynamics, read there.
            (LoadKind::Velocity { .. }, _) => {}
            // A face moved by a set amount (0.7.4): its nodes held there (set below).
            (LoadKind::Settlement { .. }, Some(_)) => {}
            // 0.11.1: loads on reference points (below).
            (_, None) if matches!(l.at, Target::Ref { .. }) => {}
            _ => warnings.push("A load that does not act on a meshed solid (only pressure, face forces, remote forces, gravity and moved faces do) was left out.".into()),
        }
    }
    // 0.11.1: reference points (their couplings, springs, masses and loads).
    let extra = if m.refs.is_empty() { None } else { Some(super::refs::build(m, ms, g)?) };
    if let Some(ex) = &extra {
        for (f, v) in sys.f.iter_mut().zip(&ex.f) {
            *f += v;
        }
    }
    let mut applied = Tally::default();
    for q in 0..nn {
        applied.add(ms.nodes[q], [sys.f[3 * q], sys.f[3 * q + 1], sys.f[3 * q + 2]]);
    }
    if let Some(ex) = &extra {
        for (i, at) in ex.at.iter().enumerate() {
            let b = super::refs::base(nn, i);
            applied.add(*at, [sys.f[b], sys.f[b + 1], sys.f[b + 2]]);
            applied.turn([sys.f[b + 3], sys.f[b + 4], sys.f[b + 5]]);
        }
    }
    if applied.scale == 0.0 && applied.sum[3..].iter().all(|v| *v == 0.0) && !m.loads.iter().any(|l| matches!(l.kind, LoadKind::Settlement { .. })) {
        warnings.push("The model has no loads, so nothing moves. Add a pressure, a face force or gravity.".into());
    }
    // Supports on faces: held movements, or stiff springs along the normal of sloping faces.
    let diag_mean = {
        let mut dg = vec![0.0; 3 * nn];
        for &(i, j, v) in &sys.k {
            if i == j {
                dg[i] += v;
            }
        }
        dg.iter().sum::<f64>() / dg.len().max(1) as f64
    };
    let kpen = 1e7 * diag_mean;
    // Parts tied where they touch (0.6.0), by a penalty far stiffer than the elements.
    tie(&mut sys, ms, 3, 1e4 * diag_mean);
    if let Some(ex) = &extra {
        for &(i, j, v) in &ex.k {
            sys.add(i, j, v);
        }
    }
    let mut held = vec![false; n];
    // 0.11.3: what holds or moves each unknown (for a clash's message).
    let mut by: Vec<Option<String>> = vec![None; n];
    let mut sup_nodes: Vec<(u32, Vec<(usize, [bool; 3])>)> = vec![];
    let mut penalties: Vec<(u32, usize, [f64; 3])> = vec![];
    let mut ref_sups: Vec<(u32, usize, [bool; 6])> = vec![];
    for s in &m.supports {
        // 0.11.10: a fixed temperature holds no movement (it sets the temperatures, above).
        if matches!(s.kind, SupportKind::Temperature { .. }) {
            continue;
        }
        if let Target::Ref { id } = s.at {
            let Some(i) = super::refs::index(m, id) else { continue };
            let h = match s.kind {
                SupportKind::Fixed => [true; 6],
                SupportKind::Pinned => [true, true, true, false, false, false],
                SupportKind::Hold { x, y, z, rx, ry, rz } => [x, y, z, rx, ry, rz],
                _ => [false; 6],
            };
            let b = super::refs::base(nn, i);
            for k in 0..6 {
                held[b + k] |= h[k];
            }
            ref_sups.push((s.id, i, h));
            continue;
        }
        let Some(fs) = face(&s.at) else {
            warnings.push("A support that is not on a face of the imported mesh was left out.".into());
            continue;
        };
        let mut nrm: std::collections::BTreeMap<usize, [f64; 3]> = std::collections::BTreeMap::new();
        for (_, nv, ns) in points(&fs) {
            for (q, w) in ns {
                let v = nrm.entry(q).or_insert([0.0; 3]);
                for c in 0..3 {
                    v[c] += nv[c] * w.abs();
                }
            }
        }
        let mut nodes = vec![];
        for (q, v) in nrm {
            match s.kind {
                SupportKind::Fixed | SupportKind::Pinned => nodes.push((q, [true; 3])),
                SupportKind::Hold { x, y, z, .. } => nodes.push((q, [x, y, z])),
                SupportKind::Roller | SupportKind::Symmetry => {
                    let l = dot(v, v).sqrt().max(1e-300);
                    let nv = v.map(|c| c / l);
                    match (0..3).find(|&c| (nv[c].abs() - 1.0).abs() < 1e-9) {
                        Some(c) => {
                            let mut h = [false; 3];
                            h[c] = true;
                            nodes.push((q, h));
                        }
                        None => penalties.push((s.id, q, nv)),
                    }
                }
                _ => {}
            }
        }
        for (q, h) in &nodes {
            for c in 0..3 {
                held[3 * q + c] |= h[c];
                if h[c] && by[3 * q + c].is_none() {
                    by[3 * q + c] = Some(format!("support {}", s.id));
                }
            }
        }
        sup_nodes.push((s.id, nodes));
    }
    for &(_, q, nv) in &penalties {
        for a in 0..3 {
            for b in 0..=a {
                sys.add(3 * q + a, 3 * q + b, kpen * nv[a] * nv[b]);
            }
        }
    }
    // Faces moved by set amounts (0.7.4): every node on them held and moved by that much.
    let mut presc = vec![0.0; n];
    for l in &m.loads {
        if let (LoadKind::Settlement { dx, dy, dz }, Some(fs)) = (&l.kind, face(&l.at)) {
            let mut nodes = vec![];
            for (_, _, ns) in points(&fs) {
                for (q, _) in ns {
                    nodes.push(q);
                }
            }
            nodes.sort_unstable();
            nodes.dedup();
            // Only the directions it is moved in are held (a frictionless platen); hold the face
            // in the others too with a support on it.
            let dirs = [*dx != 0.0, *dy != 0.0, *dz != 0.0];
            for &q in &nodes {
                for (c, d) in [*dx, *dy, *dz].into_iter().enumerate() {
                    if dirs[c] {
                        // 0.11.3: a node held or moved already by another amount
                        // (a shared edge) took the last one quietly; now the clash is refused.
                        let i = 3 * q + c;
                        if held[i] && (presc[i] - d).abs() > 1e-12 * presc[i].abs().max(d.abs()) {
                            let other = by[i].clone().unwrap_or_else(|| "a support".into());
                            let what = if presc[i] == 0.0 { format!("{other} holds them still") } else { format!("{other} moves them {:.4} mm", presc[i] * 1e3) };
                            return Err(format!(
                                "Load {} moves its faces {:.4} mm along {} where {what} (at the nodes they share): give both the same movement, or free one of them in that direction.",
                                l.id,
                                d * 1e3,
                                ["x", "y", "z"][c]
                            ));
                        }
                        held[i] = true;
                        presc[i] = d;
                        if by[i].is_none() {
                            by[i] = Some(format!("load {}", l.id));
                        }
                    }
                }
            }
            sup_nodes.push((l.id, nodes.into_iter().map(|q| (q, dirs)).collect()));
        }
    }
    // 0.11.1: the couplings solved for their slaves, with the supports and moved faces known.
    let elim = match &extra {
        Some(ex) => {
            let e = crate::engine::mpc::Elim::new(n, &ex.rows, &held, &presc)?;
            if e.redundant > 0 {
                warnings.push(format!("{} coupling constraints repeat others (a node on two coupled faces, or held by a support too) and were left out.", e.redundant));
            }
            Some(e)
        }
        None => None,
    };
    Ok(Built { sys, held, sup_nodes, penalties, kpen, applied, warnings, el_props, presc, extra, elim, ref_sups, temps, therm, a0, mixed, upels })
}

/// The facets a load or support acts on: a face's, or (0.11.1) every face of a set.
pub(crate) fn facets_on(m: &Model, ms: &TetMesh, at: &Target) -> Option<Vec<(u32, u8)>> {
    let faces = crate::sets::faces_of(m, ms, at)?;
    Some(faces.iter().flat_map(|&f| ms.faces[f].facets.iter().copied()).collect())
}

/// Solve a 3D solid given as an imported tetrahedral mesh.
pub fn solve(m: &Model) -> Result<SolidResults, String> {
    solve_with(m, None)
}

/// The integration points of the mesh for the nonlinear solvers (0.5.7).
fn cloud(m: &Model, ms: &TetMesh) -> Result<super::solid::Cloud, String> {
    if ms.hex {
        return Err(hex_linear_only());
    }
    let mut cl = super::solid::Cloud { nn: ms.nodes.len(), els: vec![], pts: vec![], mats: vec![] };
    let r = rule(ms.order);
    for (e, el) in ms.tets.iter().enumerate() {
        let mt = material(m, mat_of(ms, e))?;
        let mi = m.materials.iter().position(|x| x.id == mt.id).unwrap_or(0);
        if !cl.mats.contains(&mi) {
            cl.mats.push(mi);
        }
        let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
        for &(x, w) in &r {
            let (g, _, det) = grads(&xyz, ms.order, x);
            if det <= 0.0 {
                return Err("The mesh has an element turned inside out; remesh it.".into());
            }
            cl.pts.push((e, g, w * det, mi));
        }
        cl.els.push(el.iter().map(|&q| q as usize).collect());
    }
    Ok(cl)
}

/// Solve an imported mesh linearly (`nl` None), elastic-plastic (increments, false) or through
/// large deformation (increments, true) (0.5.7: the swept solids' nonlinear solvers, on tetrahedra).
pub fn solve_with(m: &Model, nl: Option<(usize, bool)>) -> Result<SolidResults, String> {
    solve_mode(m, nl.map(|(i, big)| (i, if big { Nl::Large } else { Nl::Plastic })))
}

/// How a meshed solid is solved past the linear (0.7.4).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Nl {
    /// Yielding, small movements.
    Plastic,
    /// Large movements of rubber-like (neo-Hookean) materials.
    Large,
    /// Yielding with large movements (small strains, large rotations): crushing and collapse.
    LargePlastic,
    /// Explicit dynamics (0.9.0): stepped in time; the duration, time step (0: the largest
    /// stable) and the load's factor against time are in `Ex`.
    Explicit,
}

/// An explicit-dynamics step's settings (0.9.0).
pub struct Ex {
    pub duration: f64,
    pub dt: f64,
    pub curve: Vec<[f64; 2]>,
}

/// Explicit dynamics of a meshed solid (0.9.0).
pub fn solve_explicit(m: &Model, ex: &Ex) -> Result<SolidResults, String> {
    solve_ex(m, Some((1, Nl::Explicit)), Some(ex), &[])
}

/// What hexahedral meshes are solved by in this release (0.11.2).
fn hex_linear_only() -> String {
    "Hexahedral meshes are solved by linear static steps, natural frequencies and steady heat conduction in this release: remove the nonlinear or explicit-dynamics step (Solve › Steps), or mesh the solid with tetrahedra (Mesh › Element Type).".into()
}

/// A held set of nodes (0.11.2, for the benchmarks): its id for the reactions, and each node with
/// its movements along x, y, z where they are set (m).
pub(crate) type Pins = [(u32, Vec<(usize, [Option<f64>; 3])>)];

/// A linear solve with some nodes also held (0.11.2, for the benchmarks): each group of `pins`
/// is one support in the reactions and the balance.
pub(crate) fn solve_pinned(m: &Model, pins: &Pins) -> Result<SolidResults, String> {
    solve_ex(m, None, None, pins)
}

/// Yielding with large movements of a meshed solid (0.7.4), the load and any moved faces in
/// `increments` steps.
pub fn solve_large_plastic(m: &Model, increments: usize) -> Result<SolidResults, String> {
    solve_mode(m, Some((increments.max(1), Nl::LargePlastic)))
}

pub(crate) fn solve_mode(m: &Model, nl: Option<(usize, Nl)>) -> Result<SolidResults, String> {
    solve_ex(m, nl, None, &[])
}

/// The load factor at time `t` on the curve `c` (points (t, factor), straight between, level
/// past the ends); none: 1 (the load on at once).
pub(crate) fn factor_at(c: &[[f64; 2]], t: f64) -> f64 {
    match c {
        [] => 1.0,
        [p] => p[1],
        _ => {
            if t <= c[0][0] {
                return c[0][1];
            }
            for w in c.windows(2) {
                if t <= w[1][0] {
                    let s = if w[1][0] > w[0][0] { (t - w[0][0]) / (w[1][0] - w[0][0]) } else { 1.0 };
                    return w[0][1] + s * (w[1][1] - w[0][1]);
                }
            }
            c[c.len() - 1][1]
        }
    }
}

/// Central differences (Bathe §9.2.1) with lumped masses: the movement at the moment it is
/// largest, the inertia force there (−M a), the snapshots for the player and the history.
#[allow(clippy::type_complexity)]
fn integrate(m: &Model, ms: &TetMesh, sys: &System, held: &[bool], el_props: &[[f64; 4]], ex: &Ex, warnings: &mut Vec<String>) -> Result<(Vec<f64>, Vec<f64>, Vec<crate::engine::frames::Snap>, super::solid::History), String> {
    let nn = ms.nodes.len();
    let n = 3 * nn;
    if !(ex.duration > 0.0 && ex.duration.is_finite()) {
        return Err("An explicit-dynamics step needs a length of time above zero (Solve › Steps).".into());
    }
    // Lumped masses (HRZ: each element's consistent diagonal, scaled to its whole mass; Hinton,
    // Rock and Zienkiewicz 1976): positive for quadratic elements too.
    if el_props.iter().any(|p| !(p[3] > 0.0)) {
        return Err("A material of the solid has no density, so it has no mass to move (Home › Materials).".into());
    }
    let pts = rule14();
    let mut mass = vec![0.0; nn];
    for (el, p) in ms.tets.iter().zip(el_props) {
        let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
        let mut d = vec![0.0; el.len()];
        let mut vol = 0.0;
        for &(x, w) in &pts {
            let (_, nf, det) = grads(&xyz, ms.order, x);
            vol += w * det;
            for i in 0..el.len() {
                d[i] += p[3] * nf[i] * nf[i] * w * det;
            }
        }
        let tot: f64 = d.iter().sum();
        for (i, &q) in el.iter().enumerate() {
            mass[q as usize] += d[i] * p[3] * vol / tot.max(1e-300);
        }
    }
    let minv: Vec<f64> = (0..n).map(|i| if held[i] { 0.0 } else { 1.0 / mass[i / 3].max(1e-300) }).collect();
    // The highest frequency (power iteration on M⁻¹K), for the largest stable step 2/ω.
    let mut x: Vec<f64> = (0..n).map(|i| if held[i] { 0.0 } else { 1.0 + 0.37 * ((i * 7919) % 13) as f64 }).collect();
    let mut lam = 0.0;
    for _ in 0..80 {
        let kx = sys.mul(&x);
        let y: Vec<f64> = (0..n).map(|i| minv[i] * kx[i]).collect();
        let ny = y.iter().map(|v| v * v).sum::<f64>().sqrt();
        let nx = x.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-300);
        lam = ny / nx;
        x = y.iter().map(|v| v / ny.max(1e-300)).collect();
    }
    // The power iteration comes from below: a little margin, and 0.9 of the stable step.
    let dt_stable = 2.0 / (1.05 * lam).sqrt().max(1e-300);
    let mut dt = 0.9 * dt_stable;
    if ex.dt > 0.0 {
        if ex.dt > dt {
            warnings.push(format!("The time step asked for ({:.3e} s) is larger than the stable step ({:.3e} s): {:.3e} s was used.", ex.dt, dt_stable, dt));
        } else {
            dt = ex.dt;
        }
    }
    let steps = (ex.duration / dt).ceil() as usize;
    if steps > 400_000 {
        return Err(format!("This would take {steps} time steps (each {dt:.2e} s, set by the smallest element): shorten the time, or mesh coarser."));
    }
    let dt = ex.duration / steps as f64;
    // Starting velocities: the body's, then faces' (a face's wins on its nodes).
    let mut v = vec![0.0; n];
    for l in m.loads.iter().filter(|l| l.at == Target::Body) {
        if let LoadKind::Velocity { v: w } = l.kind {
            for q in 0..nn {
                for c in 0..3 {
                    v[3 * q + c] = w[c];
                }
            }
        }
    }
    for l in &m.loads {
        if let (LoadKind::Velocity { v: w }, Target::Face { .. } | Target::Set { .. }) = (&l.kind, &l.at) {
            for (e, k) in facets_on(m, ms, &l.at).ok_or("A starting velocity is on a face the mesh no longer has.")? {
                for q in ms.facet(e as usize, k as usize) {
                    for c in 0..3 {
                        v[3 * q as usize + c] = w[c];
                    }
                }
            }
        }
    }
    for i in 0..n {
        if held[i] {
            v[i] = 0.0;
        }
    }
    let f0 = &sys.f;
    let mut u = vec![0.0; n];
    let accel = |u: &[f64], t: f64| -> Vec<f64> {
        let ku = sys.mul(u);
        let fa = factor_at(&ex.curve, t);
        (0..n).map(|i| minv[i] * (fa * f0[i] - ku[i])).collect()
    };
    let mut a = accel(&u, 0.0);
    // Velocity at the half step.
    let mut vh: Vec<f64> = (0..n).map(|i| v[i] + 0.5 * dt * a[i]).collect();
    let every = (steps / 120).max(1);
    let mut hist = super::solid::History { dt, dt_stable, steps, ..Default::default() };
    let mut snaps = vec![];
    let energy = |u: &[f64], vel: &[f64]| -> (f64, f64) {
        let ku = sys.mul(u);
        (0.5 * (0..n).map(|i| mass[i / 3] * vel[i] * vel[i]).sum::<f64>(), 0.5 * (0..n).map(|i| u[i] * ku[i]).sum::<f64>())
    };
    let (k0, s0) = energy(&u, &v);
    let mut work = 0.0;
    hist.t.push(0.0);
    hist.umax.push(0.0);
    hist.kinetic.push(k0);
    hist.strain.push(s0);
    hist.work.push(0.0);
    let (mut best, mut best_u, mut best_a, mut best_t) = (0.0f64, u.clone(), a.clone(), 0.0);
    let report = (steps / 200).max(1);
    for s in 1..=steps {
        let t = s as f64 * dt;
        if s % report == 0 || s == steps {
            crate::progress::time(t, ex.duration, s);
        }
        if crate::progress::stopping() {
            warnings.push(format!("Stopped at your request at {:.4} ms of {:.4} ms: the results shown are up to then.", (t - dt) * 1e3, ex.duration * 1e3));
            crate::progress::note("Stopped at your request.");
            break;
        }
        let fa_prev = factor_at(&ex.curve, t - dt);
        let fa_now = factor_at(&ex.curve, t);
        let du: Vec<f64> = (0..n).map(|i| if held[i] { 0.0 } else { dt * vh[i] }).collect();
        for i in 0..n {
            u[i] += du[i];
            work += 0.5 * (fa_prev + fa_now) * f0[i] * du[i];
        }
        a = accel(&u, t);
        // Full-step velocity (for the energy), then on to the next half step.
        let vfull: Vec<f64> = (0..n).map(|i| vh[i] + 0.5 * dt * a[i]).collect();
        for i in 0..n {
            vh[i] += dt * a[i];
            if held[i] {
                vh[i] = 0.0;
            }
        }
        if !u.iter().all(|x| x.is_finite()) {
            return Err("The explicit solve became unstable (the movements grew without bound): use a smaller time step.".into());
        }
        let umax = (0..nn).map(|q| (u[3 * q].powi(2) + u[3 * q + 1].powi(2) + u[3 * q + 2].powi(2)).sqrt()).fold(0.0, f64::max);
        if umax > best {
            best = umax;
            best_u.clone_from(&u);
            best_a.clone_from(&a);
            best_t = t;
        }
        if s % every == 0 || s == steps {
            let (ke, se) = energy(&u, &vfull);
            hist.t.push(t);
            hist.umax.push(umax);
            hist.kinetic.push(ke);
            hist.strain.push(se);
            hist.work.push(work);
            snaps.push(crate::engine::frames::Snap { at: t, u: u.iter().map(|x| *x as f32).collect(), v: vec![] });
        }
    }
    hist.peak = best_t;
    let inertia: Vec<f64> = (0..n).map(|i| if held[i] { 0.0 } else { -mass[i / 3] * best_a[i] }).collect();
    let _ = warnings;
    Ok((best_u, inertia, snaps, hist))
}

fn solve_ex(m: &Model, nl: Option<(usize, Nl)>, ex: Option<&Ex>, pins: &Pins) -> Result<SolidResults, String> {
    solve_ex_t(m, nl, ex, pins, None)
}

/// 0.11.10: a linear static solve of a meshed solid with every node's temperature given (heat and
/// stress together), the stress from its change from the stress-free temperature.
pub(crate) fn solve_temps(m: &Model, temps: &[f64]) -> Result<SolidResults, String> {
    solve_ex_t(m, None, None, &[], Some(temps))
}

/// Does the model warm a meshed solid (a temperature change, fixed temperatures or convection)?
pub(crate) fn warms(m: &Model) -> bool {
    m.loads.iter().any(|l| matches!(l.kind, LoadKind::Warming { .. } | LoadKind::Convection { .. } | LoadKind::Flux { .. } | LoadKind::Heat { .. })) || m.supports.iter().any(|s| matches!(s.kind, SupportKind::Temperature { .. }))
}

fn solve_ex_t(m: &Model, nl: Option<(usize, Nl)>, ex: Option<&Ex>, pins: &Pins, given: Option<&[f64]>) -> Result<SolidResults, String> {
    if m.analysis != Analysis::Solid {
        return Err("Imported meshes are solved as 3D solids.".into());
    }
    let ms = m.volume.as_deref().ok_or("This 3D solid has no imported mesh.")?;
    // 0.11.2: hexahedra are solved linearly (static and frequencies) and in heat conduction only.
    if ms.hex && nl.is_some() {
        return Err(hex_linear_only());
    }
    if ms.hex && !m.contacts.is_empty() {
        return Err("Contact is solved on tetrahedral meshes in this release: mesh the solids with tetrahedra (Mesh › Element Type), or remove the contact.".into());
    }
    let nn = ms.nodes.len();
    // 0.11.10: thermal stress in meshed solids, by linear static solves.
    let thermal = given.is_some() || warms(m);
    if thermal && (nl.is_some() || !m.contacts.is_empty()) {
        return Err("Thermal stress in 3D solids is solved by linear static steps without contact in this release: remove the nonlinear, explicit or contact items (Solve › Steps), or the thermal loads and temperatures.".into());
    }
    let Built { mut sys, mut held, mut sup_nodes, penalties, kpen, mut applied, mut warnings, el_props, mut presc, extra, elim, ref_sups, temps, therm, a0, mixed, upels } = build_t(m, thermal, given, nl.is_some())?;
    if !pins.is_empty() {
        if extra.is_some() {
            return Err("Nodes held one by one cannot be mixed with reference points.".into());
        }
        for (id, group) in pins {
            let mut nodes = vec![];
            for &(q, v) in group {
                for c in 0..3 {
                    if let Some(x) = v[c] {
                        held[3 * q + c] = true;
                        presc[3 * q + c] = x;
                    }
                }
                nodes.push((q, v.map(|x| x.is_some())));
            }
            sup_nodes.push((*id, nodes));
        }
    }
    let large = nl.is_some_and(|x| matches!(x.1, Nl::Large | Nl::LargePlastic));
    if extra.is_some() && (nl.is_some() || !m.contacts.is_empty()) {
        return Err("Reference points, springs and point masses are solved by linear static steps and natural frequencies in this release: remove the other steps (Solve › Steps) and any contact, or the reference points.".into());
    }
    if presc.iter().any(|v| *v != 0.0) && nl.is_some_and(|x| x.1 != Nl::LargePlastic) {
        return Err("A moved face is solved linearly or with a 'Large deformation with yielding' step; change the step (Solve › Steps).".into());
    }
    let mut pl = None;
    // Explicit dynamics (0.9.0): the snapshots and history; the inertia force at the moment shown.
    let mut dynamic: Option<(Vec<crate::engine::frames::Snap>, super::solid::History)> = None;
    // Contact (0.8.0): the contact forces on the nodes, what each contact carried, the pressure.
    let mut contact: Option<(Vec<f64>, Vec<super::contact::ContactOut>, Vec<f64>)> = None;
    if !m.contacts.is_empty() && nl.is_some() {
        return Err("Contact is solved with a linear static step for now: remove the other steps (Solve › Steps), or the contact.".into());
    }
    let (u, stats) = match nl {
        Some((_, Nl::Explicit)) => {
            if !m.contacts.is_empty() {
                return Err("Contact is not yet solved in time: remove the contact or the explicit step.".into());
            }
            if presc.iter().any(|v| *v != 0.0) {
                return Err("Faces moved by set amounts are not yet solved in time: give the solid a starting velocity instead (Supports & Loads › Velocity).".into());
            }
            let t0 = std::time::Instant::now();
            let ex = ex.ok_or("An explicit step needs its time settings.")?;
            let (u, inertia, snaps, hist) = integrate(m, ms, &sys, &held, &el_props, ex, &mut warnings)?;
            // d'Alembert: at the moment shown the loads, the inertia forces and the reactions
            // balance; the loads are the curve's share of them then.
            let fa = factor_at(&ex.curve, hist.peak);
            for (f, i) in sys.f.iter_mut().zip(&inertia) {
                *f = *f * fa + i;
            }
            applied = Tally::default();
            for q in 0..nn {
                applied.add(ms.nodes[q], [sys.f[3 * q], sys.f[3 * q + 1], sys.f[3 * q + 2]]);
            }
            warnings.push(format!("Explicit dynamics: {} time steps of {:.3e} s (the largest stable is {:.3e} s); the stresses shown are at {:.4e} s, when the solid moved most. The balance below counts the inertia forces then.", hist.steps, hist.dt, hist.dt_stable, hist.peak));
            dynamic = Some((snaps, hist));
            let nz = sys.k.len();
            (u, crate::engine::sparse::Stats { equations: held.iter().filter(|h| !**h).count(), nonzeros: nz, residual: None, ms: t0.elapsed().as_secs_f64() * 1e3 })
        }
        Some((inc, big)) => {
            let t0 = std::time::Instant::now();
            let cl = cloud(m, ms)?;
            let p = match big {
                Nl::Large => super::solid::large3(m, &cl, &sys, &held, &penalties, kpen, inc, &mut warnings)?,
                Nl::Plastic => super::solid::plastic3(m, &cl, &sys, &held, inc, &mut warnings)?,
                Nl::LargePlastic => super::solid::plastic_large3(m, &cl, &sys, &held, &presc, &penalties, kpen, inc, &mut warnings)?,
                Nl::Explicit => return Err("Explicit dynamics is solved on its own.".into()),
            };
            for v in sys.f.iter_mut() {
                *v *= p.lam;
            }
            applied = Tally::default();
            for q in 0..nn {
                let x = ms.nodes[q];
                let at = if big != Nl::Plastic { [x[0] + p.u[3 * q], x[1] + p.u[3 * q + 1], x[2] + p.u[3 * q + 2]] } else { x };
                applied.add(at, [sys.f[3 * q], sys.f[3 * q + 1], sys.f[3 * q + 2]]);
            }
            let u = p.u.clone();
            let nz = sys.k.len();
            pl = Some(p);
            (u, crate::engine::sparse::Stats { equations: held.iter().filter(|h| !**h).count(), nonzeros: nz, residual: None, ms: t0.elapsed().as_secs_f64() * 1e3 })
        }
        None if !m.contacts.is_empty() => {
            let (u, st, fnode, outs, cp) = super::contact::solve(m, ms, &sys, &held, &presc, &mut warnings)?;
            contact = Some((fnode, outs, cp));
            (u, st)
        }
        None => match &elim {
            Some(e) => e.solve(&sys, &held, &presc),
            None => sys.solve(&held, &presc),
        }
        .map_err(|e| format!("{e} A 3D solid needs holding so it cannot turn about any axis: a fixed face, rollers on three faces at angles to each other, or a support or spring on a reference point."))?,
    };
    if let Some(res) = stats.residual.filter(|r| *r > super::mixed::residual_limit(m)) {
        warnings.push(format!("The supports barely hold the solid (solved only to {:.0e}): it can probably turn or slide.", res));
    }
    // Reactions and the balance (from the true internal forces past yield; moments about the
    // moved nodes after a large deformation).
    let mut ku = match &pl {
        Some(p) => p.kint.clone(),
        None => sys.mul(&u),
    };
    // 0.11.1: with couplings the supports take Tᵀ(K u − f) (the constraint forces carried
    // through to the unknowns that are not slaves).
    if let Some(e) = &elim {
        let r: Vec<f64> = ku.iter().zip(&sys.f).map(|(k, f)| k - f).collect();
        ku = e.reduce_vec(&r).iter().zip(&sys.f).map(|(r, f)| r + f).collect();
    }
    // The supports take what the elements and the contact springs do not.
    if let Some((fnode, _, _)) = &contact {
        for (k, f) in ku.iter_mut().zip(fnode) {
            *k -= f;
        }
    }
    let pos = |q: usize| { let x = ms.nodes[q]; if large { [x[0] + u[3 * q], x[1] + u[3 * q + 1], x[2] + u[3 * q + 2]] } else { x } };
    let mut taken = vec![false; sys.n];
    let mut reactions = vec![];
    let mut reacted = Tally::default();
    for (sid, nodes) in &sup_nodes {
        let mut r = [0.0; 3];
        for (q, h) in nodes {
            let mut f = [0.0; 3];
            for c in 0..3 {
                if h[c] && !taken[3 * q + c] {
                    taken[3 * q + c] = true;
                    f[c] = ku[3 * q + c] - sys.f[3 * q + c];
                }
            }
            reacted.add(pos(*q), f);
            for c in 0..3 {
                r[c] += f[c];
            }
        }
        for &(s2, q, nv) in &penalties {
            if s2 == *sid {
                let un = (0..3).map(|c| u[3 * q + c] * nv[c]).sum::<f64>();
                let f = nv.map(|c| -kpen * un * c);
                reacted.add(pos(q), f);
                for c in 0..3 {
                    r[c] += f[c];
                }
            }
        }
        reactions.push(SolidReaction { support: *sid, f: r, m: [0.0; 3] });
    }
    // 0.11.1: supports of reference points, and springs to the ground, at the points.
    let mut points = vec![];
    if let Some(ex) = &extra {
        for &(sid, i, h) in &ref_sups {
            let b = super::refs::base(nn, i);
            let mut r = [0.0; 6];
            for k in 0..6 {
                if h[k] && !taken[b + k] {
                    taken[b + k] = true;
                    r[k] = ku[b + k] - sys.f[b + k];
                }
            }
            let (f, mo) = ([r[0], r[1], r[2]], [r[3], r[4], r[5]]);
            reacted.add(ex.at[i], f);
            reacted.turn(mo);
            reactions.push(SolidReaction { support: sid, f, m: mo });
        }
        for (sid, i, f, mo) in super::refs::ground_forces(m, nn, &u) {
            reacted.add(ex.at[i], f);
            reacted.turn(mo);
            reactions.push(SolidReaction { support: sid, f, m: mo });
        }
        for (i, r) in m.refs.iter().enumerate() {
            let b = super::refs::base(nn, i);
            points.push(super::solid::PointOut { id: r.id, at: r.at, u: [u[b], u[b + 1], u[b + 2]], turn: [u[b + 3], u[b + 4], u[b + 5]] });
        }
    }
    // 0.11.11: each mixed element's pressure coefficients.
    let pe: Option<Vec<Vec<f64>>> = (!upels.is_empty()).then(|| upels.iter().zip(&ms.tets).map(|(el, nodes)| el.pressure(&nodes.iter().flat_map(|&q| [u[3 * q as usize], u[3 * q as usize + 1], u[3 * q as usize + 2]]).collect::<Vec<f64>>())).collect());
    // Stresses at each element's nodes, averaged by element volume over the elements of the same
    // material (0.11.9: a node where materials meet has one value per material, `Split`).
    let refs = node_ref(ms.order);
    let split = super::accuracy::Split::new(nn, &ms.tets, |e| mat_of(ms, e));
    let nd = split.len();
    let did = |e: usize, q: u32| split.id(q, mat_of(ms, e));
    let mut acc = vec![[0.0f64; 6]; nd];
    let mut wsum = vec![0.0f64; nd];
    // Each node's yield stress, for the safety factor: the lowest of its elements' (0.6.0).
    let mut fy_node = vec![f64::INFINITY; nd];
    for (e, (el, p)) in ms.tets.iter().zip(&el_props).enumerate() {
        for &q in el {
            if p[2] > 0.0 {
                fy_node[did(e, q)] = fy_node[did(e, q)].min(p[2]);
            }
        }
    }
    if ms.hex && pl.is_none() {
        // 0.11.2: each hexahedron's stresses at its nodes (its incompatible modes recovered from
        // its node movements), weighted by its volume, on every core and gathered in order.
        use rayon::prelude::*;
        let per: Vec<(f64, Vec<[f64; 6]>)> = (0..ms.tets.len())
            .into_par_iter()
            .map(|e| {
                let el = &ms.tets[e];
                let [lam, mu, _, _] = el_props[e];
                let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
                let d: Vec<f64> = el.iter().flat_map(|&q| [u[3 * q as usize], u[3 * q as usize + 1], u[3 * q as usize + 2]]).collect();
                if let Some(up) = upels.get(e) {
                    return (super::hex::volume(&xyz).abs(), super::hex::nodal_stress_up(&xyz, mu, up, &d));
                }
                if let Some(dm) = material(m, mat_of(ms, e)).ok().and_then(|x| x.ortho()) {
                    let modes = if ms.full { None } else { super::hex::stiffness_d(&xyz, &dm, true).ok().and_then(|s| s.modes) };
                    return (super::hex::volume(&xyz).abs(), super::hex::nodal_stress_d(&xyz, &dm, modes.as_deref(), &d));
                }
                let modes = if ms.full { None } else { super::hex::stiffness(&xyz, lam, mu, true).ok().and_then(|s| s.modes) };
                if let Some(th) = &therm {
                    return (super::hex::volume(&xyz).abs(), super::hex::nodal_stress_thermal(&xyz, lam, mu, modes.as_deref(), a0.get(e).and_then(|a| a.as_ref()), &d, &th[e]));
                }
                (super::hex::volume(&xyz).abs(), super::hex::nodal_stress(&xyz, lam, mu, modes.as_deref(), &d))
            })
            .collect();
        for (e, (el, (vol, st))) in ms.tets.iter().zip(per).enumerate() {
            for (&q, s) in el.iter().zip(st) {
                let n = did(e, q);
                for r in 0..6 {
                    acc[n][r] += s[r] * vol;
                }
                wsum[n] += vol;
            }
        }
    }
    for (k, (el, &[lam, mu, _, _])) in ms.tets.iter().zip(&el_props).enumerate().filter(|_| pl.is_none() && !ms.hex) {
        let od = material(m, mat_of(ms, k)).ok().and_then(|x| x.ortho());
        let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
        let vol = grads(&xyz, ms.order, [0.25; 3]).2.abs() / 6.0;
        for (q, &x) in refs.iter().enumerate() {
            let (gd, _, _) = grads(&xyz, ms.order, x);
            let mut e = [0.0; 6];
            for (i, gi) in gd.iter().enumerate() {
                let ui = [u[3 * el[i] as usize], u[3 * el[i] as usize + 1], u[3 * el[i] as usize + 2]];
                e[0] += gi[0] * ui[0];
                e[1] += gi[1] * ui[1];
                e[2] += gi[2] * ui[2];
                e[3] += gi[1] * ui[0] + gi[0] * ui[1];
                e[4] += gi[2] * ui[1] + gi[1] * ui[2];
                e[5] += gi[2] * ui[0] + gi[0] * ui[2];
            }
            let tr = e[0] + e[1] + e[2];
            let mut s = match &od {
                Some(d) => super::elastic::stress_d(d, e),
                None => [lam * tr + 2.0 * mu * e[0], lam * tr + 2.0 * mu * e[1], lam * tr + 2.0 * mu * e[2], mu * e[3], mu * e[4], mu * e[5]],
            };
            if let Some(pe) = &pe {
                // 0.11.11, mixed: 2G e′ − p m (an even thermal strain enters through p).
                s = super::mixed::stress(mu, e, pe[k][0]);
            } else if let Some(th) = &therm {
                // σ = D (ε − ε₀) (0.11.10; isotropic materials only take thermal stress).
                for v in s.iter_mut().take(3) {
                    *v -= (3.0 * lam + 2.0 * mu) * th[k][q];
                }
            }
            let n = did(k, el[q]);
            for r in 0..6 {
                acc[n][r] += s[r] * vol;
            }
            wsum[n] += vol;
        }
    }
    if let Some(p) = &pl {
        // Past yield or through large deformation: the solver's own stresses at the nodes.
        for i in 0..nd {
            acc[i] = p.stress[split.base(i)];
            wsum[i] = 1.0;
        }
    }
    let mut keys = vec!["ux", "uy", "uz", "umag", "sx", "sy", "sz", "txy", "tyz", "tzx", "vm", "s1", "s3", "sf"];
    let mut all: Vec<Vec<f64>> = vec![Vec::with_capacity(nd); keys.len()];
    for i in 0..nd {
        let q = split.base(i);
        let st = stress_set(acc[i].map(|v| v / wsum[i].max(1e-300)), if fy_node[i].is_finite() { fy_node[i] } else { 0.0 });
        let d = [u[3 * q], u[3 * q + 1], u[3 * q + 2]];
        for (c, v) in [d[0], d[1], d[2], dot(d, d).sqrt(), st[0], st[1], st[2], st[3], st[4], st[5], st[6], st[7], st[8], st[9]].iter().enumerate() {
            all[c].push(*v);
        }
    }
    let _ = principal;
    let by_base = |v: &[f64]| (0..nd).map(|i| v[split.base(i)]).collect::<Vec<f64>>();
    if let Some(p) = pl.as_ref().filter(|p| !p.peeq.is_empty()) {
        keys.push("peeq");
        all.push(by_base(&p.peeq));
    }
    if let Some((_, _, cp)) = &contact {
        keys.push("cp");
        all.push(by_base(cp));
    }
    if let Some(pe) = &pe {
        // 0.11.11: the pressure (positive in compression) at the nodes, by element volume within
        // one material: each element's own field at its nodes.
        let mut acc = vec![0.0; nd];
        let mut w = vec![0.0; nd];
        for (e, el) in ms.tets.iter().enumerate() {
            let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
            let vol = if ms.hex { super::hex::volume(&xyz).abs() } else { grads(&xyz, ms.order, [0.25; 3]).2.abs() / 6.0 };
            let at: Vec<[f64; 3]> = if ms.hex { super::hex::node_ref(el.len()) } else { node_ref(ms.order) };
            for (&q, x) in el.iter().zip(at) {
                let p: f64 = if ms.hex { super::hex::up_np(&xyz, x).iter().zip(&pe[e]).map(|(a, b)| a * b).sum() } else { pe[e][0] };
                acc[did(e, q)] += p * vol;
                w[did(e, q)] += vol;
            }
        }
        keys.push("p");
        all.push(acc.iter().zip(&w).map(|(a, w)| a / w.max(1e-300)).collect());
    }
    // 0.11.9: the accuracy card of a linear static result, and each element's estimated error.
    let reach0 = ms.nodes.iter().map(|p| dot(*p, *p).sqrt()).fold(0.0, f64::max) + ms.size();
    let bal = {
        let scale = [applied.scale, applied.scale * reach0];
        let fb = if scale[0] > 0.0 { (0..3).map(|k| (applied.sum[k] + reacted.sum[k]).abs()).fold(0.0, f64::max) / scale[0] } else { 0.0 };
        let mo = if scale[1] > 0.0 { (3..6).map(|k| (applied.sum[k] + reacted.sum[k]).abs()).fold(0.0, f64::max) / scale[1] } else { 0.0 };
        fb.max(mo)
    };
    // 0.11.10: with thermal stress the temperatures are a result too (no estimate yet: the
    // recovery is built for mechanical loads only).
    if let Some(t) = &temps {
        keys.push("t");
        all.push(by_base(t));
    }
    let accuracy = if pl.is_none() && dynamic.is_none() && therm.is_none() {
        let (card, err) = estimate(m, ms, &split, &u, bal, (!upels.is_empty()).then_some(&upels[..]))?;
        let mut node_err = vec![0.0; nd];
        let mut cnt = vec![0.0; nd];
        for (e, el) in ms.tets.iter().enumerate() {
            for &q in el {
                node_err[did(e, q)] += err[e];
                cnt[did(e, q)] += 1.0;
            }
        }
        for (v, c) in node_err.iter_mut().zip(&cnt) {
            *v /= f64::max(*c, 1.0);
        }
        keys.push("err");
        all.push(node_err);
        Some(Box::new(card))
    } else {
        None
    };
    let (surface, ids) = surface_split(ms, Some(&split));
    let shown: Vec<[f64; 3]> = (0..nd).map(|i| ms.nodes[split.base(i)]).collect();
    let fields = keys
        .iter()
        .zip(&all)
        .map(|(key, v)| {
            let (mut imin, mut imax) = (0, 0);
            for i in 0..v.len() {
                if v[i] < v[imin] {
                    imin = i;
                }
                if v[i] > v[imax] {
                    imax = i;
                }
            }
            Field3 { key, min: v[imin], max: v[imax], at_min: shown[imin], at_max: shown[imax], v: ids.iter().map(|&n| v[n]).collect() }
        })
        .collect();
    let ids_base: Vec<usize> = ids.iter().map(|&n| split.base(n)).collect();
    let ub = |i: usize| { let q = split.base(i); [u[3 * q], u[3 * q + 1], u[3 * q + 2]] };
    let vtets: Vec<[u32; 4]> = {
        let ct = corner_tets(ms);
        let per = ct.len() / ms.tets.len().max(1);
        ct.into_iter().enumerate().map(|(i, t)| t.map(|q| did(i / per.max(1), q) as u32)).collect()
    };
    let size = ms.size();
    let umax = (0..nn).map(|q| (u[3 * q].powi(2) + u[3 * q + 1].powi(2) + u[3 * q + 2].powi(2)).sqrt()).fold(0.0, f64::max);
    if umax > 0.1 * size && pl.is_none() {
        warnings.push(format!("The largest movement is {:.0} % of the solid's size: far beyond small deflections, so this linear answer is not reliable. Check the supports, loads and units.", umax / size * 100.0));
    }
    let reach = ms.nodes.iter().map(|p| dot(*p, *p).sqrt()).fold(0.0, f64::max) + size;
    let scale = [applied.scale, applied.scale * reach];
    let fb = if scale[0] > 0.0 { (0..3).map(|k| (applied.sum[k] + reacted.sum[k]).abs()).fold(0.0, f64::max) / scale[0] } else { 0.0 };
    let mo = if scale[1] > 0.0 { (3..6).map(|k| (applied.sum[k] + reacted.sum[k]).abs()).fold(0.0, f64::max) / scale[1] } else { 0.0 };
    let quality = quality(ms);
    Ok(SolidResults {
        disp: ids.iter().map(|&n| ub(n)).collect(),
        surface,
        fields,
        reactions,
        applied: applied.sum,
        reacted: reacted.sum,
        scale,
        imbalance: fb.max(mo),
        stats,
        warnings,
        elements: ms.tets.len(),
        nodes: nn,
        layers: 0,
        order: ms.order,
        size: mean_edge(ms),
        quality,
        volume: Volume { nodes: shown, disp: (0..nd).map(ub).collect(), tets: vtets, v: all },
        frames: match &dynamic {
            Some((snaps, _)) => crate::engine::frames::Frames::from_snaps("time", "", snaps, &ids_base, 3),
            None => pl.as_ref().and_then(|p| crate::engine::frames::Frames::from_snaps("load", "vm", &p.snaps, &ids_base, 3)),
        },
        path: pl.map(|p| p.path),
        large,
        contact: contact.map(|c| c.1).unwrap_or_default(),
        history: dynamic.map(|d| Box::new(d.1)),
        points,
        accuracy,
        time: None,
        mixed,
        beams: if extra.is_some() { super::joints::results(m, nn, &u) } else { vec![] },
    })
}

/// 0.11.9: the recovery-based error estimate of a meshed solid's linear result (`accuracy`).
/// Sampling points: the centroid of 4-node tetrahedra, the 4-point rule of 10-node ones, the
/// 2 × 2 × 2 Gauss points of 8-node bricks (a linear fit) and the 3 × 3 × 3 of 20-node ones (a
/// cubic fit); σ* by patch recovery within each material; ‖e‖ₑ² and ‖u‖ₑ² by the 4-point rule (4-node), the 14-point rule
/// (10-node; the integrand is of degree 4) or 3 × 3 × 3 Gauss points (bricks).
fn estimate(m: &Model, ms: &TetMesh, split: &super::accuracy::Split, u: &[f64], imbalance: f64, up: Option<&[super::mixed::UpEl]>) -> Result<(super::accuracy::Accuracy, Vec<f64>), String> {
    use super::accuracy as acc;
    use rayon::prelude::*;
    let ne = ms.tets.len();
    let nd = if ms.hex { ms.tets.first().map(|e| e.len()).unwrap_or(8) } else { 0 };
    let mats: Vec<&crate::model::Material> = (0..ne).map(|e| material(m, mat_of(ms, e))).collect::<Result<_, _>>()?;
    // Each element: its stress at a point (natural coordinates), the point, det J and N.
    let at = |e: usize, modes: Option<&[f64]>, x: [f64; 3]| -> ([f64; 3], [f64; 6], f64, Vec<f64>) {
        let el = &ms.tets[e];
        let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
        let d: Vec<f64> = el.iter().flat_map(|&q| [u[3 * q as usize], u[3 * q as usize + 1], u[3 * q as usize + 2]]).collect();
        let (strain, n, det) = if ms.hex {
            let (_, n, det) = super::hex::grads(&xyz, x);
            (super::hex::strain(&xyz, modes, &d, x), n, det)
        } else {
            let (g, n, det) = grads(&xyz, ms.order, x);
            let mut e6 = [0.0; 6];
            for (i, gi) in g.iter().enumerate() {
                let ui = [d[3 * i], d[3 * i + 1], d[3 * i + 2]];
                e6[0] += gi[0] * ui[0];
                e6[1] += gi[1] * ui[1];
                e6[2] += gi[2] * ui[2];
                e6[3] += gi[1] * ui[0] + gi[0] * ui[1];
                e6[4] += gi[2] * ui[1] + gi[1] * ui[2];
                e6[5] += gi[2] * ui[0] + gi[0] * ui[2];
            }
            (e6, n, det)
        };
        let mut p = [0.0; 3];
        for (ni, q) in n.iter().zip(&xyz) {
            for c in 0..3 {
                p[c] += ni * q[c];
            }
        }
        if let Some(up) = up {
            // 0.11.11, mixed: 2G e′ − p m with the element's own pressure there.
            let pc = up[e].pressure(&d);
            let pp: f64 = if ms.hex { super::hex::up_np(&xyz, x).iter().zip(&pc).map(|(a, b)| a * b).sum() } else { pc[0] };
            let g = mats[e].e / (2.0 * (1.0 + mats[e].nu));
            return (p, super::mixed::stress(g, strain, pp), det, n);
        }
        (p, super::elastic::stress_d(&mats[e].d6(), strain), det, n)
    };
    // An 8-node brick's incompatible modes, recovered from its node movements.
    let modes = |e: usize| -> Option<Vec<f64>> {
        if let Some(up) = up {
            return up[e].x.clone();
        }
        if !ms.hex || ms.full || nd != 8 {
            return None;
        }
        let xyz: Vec<[f64; 3]> = ms.tets[e].iter().map(|&q| ms.nodes[q as usize]).collect();
        super::hex::stiffness_d(&xyz, &mats[e].d6(), true).ok().and_then(|s| s.modes)
    };
    let sample_at: Vec<[f64; 3]> = if ms.hex { super::hex::gauss(if nd == 20 { 3 } else { 2 }).into_iter().map(|g| g.0).collect() } else if ms.order == 2 { rule(2).into_iter().map(|g| g.0).collect() } else { vec![[0.25; 3]] };
    let integ: Vec<([f64; 3], f64)> = if ms.hex { super::hex::gauss(3) } else if ms.order == 2 { rule14() } else { rule(2) };
    let per: Vec<(Vec<([f64; 3], [f64; 6])>, Option<Vec<f64>>)> = (0..ne)
        .into_par_iter()
        .map(|e| {
            let md = modes(e);
            (sample_at.iter().map(|&x| { let (p, s, _, _) = at(e, md.as_deref(), x); (p, s) }).collect(), md)
        })
        .collect();
    let (samples, modes_of): (acc::Samples, Vec<Option<Vec<f64>>>) = per.into_iter().unzip();
    // 20-node bricks: a cubic through their 27 Gauss points (measured on Lamé's cylinder, a
    // quadratic through Barlow's 2 × 2 × 2 points overestimated the error two to three times).
    let degree = if ms.hex { if nd == 20 { 3 } else { 1 } } else { ms.order as usize };
    let rm = acc::Mesh { dim: 3, nodes: &ms.nodes, els: &ms.tets, corners: if ms.hex { 8 } else { 4 }, degree, mat: &(0..ne).map(|e| mat_of(ms, e)).collect::<Vec<_>>(), comps: 6 };
    let star = acc::recover(&rm, split, &samples);
    let sums: Vec<(f64, f64, [f64; 3])> = (0..ne)
        .into_par_iter()
        .map(|e| {
            let c = acc::inverse(&mats[e].d6(), 6);
            let (mut e2, mut u2) = (0.0, 0.0);
            let me = mat_of(ms, e);
            for &(x, w) in &integ {
                let (_, sh, det, n) = at(e, modes_of[e].as_deref(), x);
                let mut ds = [0.0; 6];
                for (q, nq) in n.iter().enumerate() {
                    let s = &star[split.id(ms.tets[e][q], me)];
                    for r in 0..6 {
                        ds[r] += nq * s[r];
                    }
                }
                for r in 0..6 {
                    ds[r] -= sh[r];
                }
                e2 += w * det.abs() * acc::energy(&c, &ds, 6);
                u2 += w * det.abs() * acc::energy(&c, &sh, 6);
            }
            let k = if ms.hex { 8 } else { 4 };
            let mut mid = [0.0; 3];
            for &q in ms.tets[e].iter().take(k) {
                for c in 0..3 {
                    mid[c] += ms.nodes[q as usize][c] / k as f64;
                }
            }
            (e2, u2, mid)
        })
        .collect();
    let err2: Vec<f64> = sums.iter().map(|x| x.0).collect();
    let u2: Vec<f64> = sums.iter().map(|x| x.1).collect();
    let centres: Vec<[f64; 3]> = sums.iter().map(|x| x.2).collect();
    Ok(acc::card(&err2, &u2, &centres, imbalance))
}

/// 0.11.9, for the benchmarks: a meshed solid's true error in the energy norm squared against an
/// exact stress field (xx, yy, zz, xy, yz, zx), from the result's own movements.
pub(crate) fn error_against(m: &Model, r: &SolidResults, exact: &dyn Fn([f64; 3]) -> [f64; 6]) -> Result<f64, String> {
    let ms = m.volume.as_deref().ok_or("no mesh")?;
    // The movements of the mesh's nodes (the shown nodes past them copy them).
    let u: Vec<f64> = r.volume.disp.iter().take(ms.nodes.len()).flat_map(|d| *d).collect();
    let integ: Vec<([f64; 3], f64)> = if ms.hex { super::hex::gauss(3) } else if ms.order == 2 { rule14() } else { rule(2) };
    let mut total = 0.0;
    for (e, el) in ms.tets.iter().enumerate() {
        let mt = material(m, mat_of(ms, e))?;
        let c = super::accuracy::inverse(&mt.d6(), 6);
        let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
        let d: Vec<f64> = el.iter().flat_map(|&q| [u[3 * q as usize], u[3 * q as usize + 1], u[3 * q as usize + 2]]).collect();
        let modes = if ms.hex && !ms.full && el.len() == 8 { super::hex::stiffness_d(&xyz, &mt.d6(), true).ok().and_then(|s| s.modes) } else { None };
        for &(x, w) in &integ {
            let (strain, n, det) = if ms.hex {
                let (_, n, det) = super::hex::grads(&xyz, x);
                (super::hex::strain(&xyz, modes.as_deref(), &d, x), n, det)
            } else {
                let (g, n, det) = grads(&xyz, ms.order, x);
                let mut e6 = [0.0; 6];
                for (i, gi) in g.iter().enumerate() {
                    e6[0] += gi[0] * d[3 * i];
                    e6[1] += gi[1] * d[3 * i + 1];
                    e6[2] += gi[2] * d[3 * i + 2];
                    e6[3] += gi[1] * d[3 * i] + gi[0] * d[3 * i + 1];
                    e6[4] += gi[2] * d[3 * i + 1] + gi[1] * d[3 * i + 2];
                    e6[5] += gi[2] * d[3 * i] + gi[0] * d[3 * i + 2];
                }
                (e6, n, det)
            };
            let mut p = [0.0; 3];
            for (ni, q) in n.iter().zip(&xyz) {
                for k in 0..3 {
                    p[k] += ni * q[k];
                }
            }
            let sh = super::elastic::stress_d(&mt.d6(), strain);
            let ex = exact(p);
            let ds: [f64; 6] = std::array::from_fn(|k| ex[k] - sh[k]);
            total += w * det.abs() * super::accuracy::energy(&c, &ds, 6);
        }
    }
    Ok(total)
}

/// A 14-point rule exact to degree 5 (positive weights; Walkington 2000), for the consistent mass
/// of quadratic elements (N_i N_j is of degree 4). Points (ξ, η, ζ) and weights summing to 1/6.
fn rule14() -> Vec<([f64; 3], f64)> {
    let mut out = vec![];
    for (a, w) in [(0.092_735_250_310_891_2, 0.073_493_043_116_361_96), (0.310_885_919_263_300_6, 0.112_687_925_718_015_85)] {
        let b = 1.0 - 3.0 * a;
        for p in [[a, a, a], [b, a, a], [a, b, a], [a, a, b]] {
            out.push((p, w / 6.0));
        }
    }
    let (b, c) = (0.045_503_704_125_649_7, 0.5 - 0.045_503_704_125_649_7);
    for p in [[b, b, c], [b, c, b], [c, b, b], [c, c, b], [c, b, c], [b, c, c]] {
        out.push((p, 0.042_546_020_777_081_47 / 6.0));
    }
    out
}

/// The lowest natural frequencies of an imported mesh (0.5.6), with consistent masses (density ×
/// volume) and the supports as for a static solve.
pub fn modes(m: &Model, count: usize) -> Result<super::solid::SolidModes, String> {
    let t0 = std::time::Instant::now();
    let ms = m.volume.as_deref().ok_or("This 3D solid has no imported mesh.")?;
    let b = build(m)?;
    if b.el_props.iter().any(|p| !(p[3] > 0.0)) {
        return Err("A material of the solid has no density, so it has no mass to vibrate (Home › Materials).".into());
    }
    let pts = rule14();
    let mut mass = vec![];
    for (el, p) in ms.tets.iter().zip(&b.el_props) {
        let rho = p[3];
        let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
        let nd = el.len();
        let mut me = vec![0.0; nd * nd];
        if ms.hex {
            // 0.11.2: hexahedra, by their full rule (exact for parallelepipeds).
            me = super::hex::mass(&xyz, rho);
        } else {
            for &(x, w) in &pts {
                let (_, n, det) = grads(&xyz, ms.order, x);
                for i in 0..nd {
                    for j in 0..nd {
                        me[i * nd + j] += rho * n[i] * n[j] * w * det;
                    }
                }
            }
        }
        for i in 0..nd {
            for j in 0..nd {
                for c in 0..3 {
                    mass.push((3 * el[i] as usize + c, 3 * el[j] as usize + c, me[i * nd + j]));
                }
            }
        }
    }
    // 0.11.1: the point masses, and the couplings eliminated from K and M alike (Tᵀ K T, Tᵀ M T).
    if let Some(ex) = &b.extra {
        mass.extend(ex.m.iter().copied());
    }
    let (found, iterations) = match &b.elim {
        Some(e) => {
            let (k, mr, held) = (e.reduce(&b.sys)?, e.reduce_full(&mass), e.held(&b.held));
            let (mut found, it) = crate::modal::lowest(&k, &mr, &held, count)?;
            for md in found.iter_mut() {
                e.expand(&mut md.shape);
                // Scaled again so the largest movement of a node is 1.
                let big = md.shape[..3 * ms.nodes.len()].iter().fold(0.0f64, |a, v| a.max(v.abs()));
                if big > 0.0 {
                    md.shape.iter_mut().for_each(|v| *v /= big);
                }
            }
            (found, it)
        }
        None => crate::modal::lowest(&b.sys, &mass, &b.held, count)?,
    };
    let residuals: Vec<f64> = found.iter().map(|md| md.residual).collect();
    let mut warnings = b.warnings;
    warnings.extend(crate::modal::note("natural frequencies", iterations, &residuals));
    // 0.11.1: each mode's damping ratio from the dashpots, ζ = φᵀCφ / (2ω φᵀMφ) (exact for one
    // mass; for several, the modal estimate that leaves out the coupling between modes).
    let damping: Vec<f64> = match &b.extra {
        Some(ex) if !ex.c.is_empty() => found
            .iter()
            .map(|md| {
                let quad = |t: &[(usize, usize, f64)]| t.iter().map(|&(i, j, v)| md.shape[i] * v * md.shape[j]).sum::<f64>();
                let w = md.lambda.max(0.0).sqrt();
                if w > 0.0 { quad(&ex.c) / (2.0 * w * quad(&mass)) } else { 0.0 }
            })
            .collect(),
        _ => vec![],
    };
    let (surface, ids) = surface(ms);
    let modes = found.into_iter().map(|md| super::solid::SolidMode { f: md.f, disp: ids.iter().map(|&n| [md.shape[3 * n], md.shape[3 * n + 1], md.shape[3 * n + 2]]).collect() }).collect();
    let free = match &b.elim {
        Some(e) => e.held(&b.held).iter().filter(|h| !**h).count(),
        None => b.held.iter().filter(|h| !**h).count(),
    };
    Ok(super::solid::SolidModes { surface, modes, equations: free, iterations, ms: t0.elapsed().as_secs_f64() * 1e3, warnings, residuals, damping })
}

/// Steady heat conduction in an imported mesh (0.5.6): fixed temperatures on faces, heat flux
/// and convection on faces, heat made inside; temperatures, heat flux and the heat balance.
pub fn heat(m: &Model) -> Result<super::solid::SolidHeatResults, String> {
    let ms = m.volume.as_deref().ok_or("This 3D solid has no imported mesh.")?;
    super::quality::refuse(ms)?;
    let has_t = m.supports.iter().any(|s| matches!(s.kind, SupportKind::Temperature { .. }));
    let has_conv = m.loads.iter().any(|l| matches!(l.kind, LoadKind::Convection { h, .. } if h > 0.0));
    if !has_t && !has_conv {
        return Err("Fix a temperature on a face, or add convection to a fluid: without one the temperatures have no level to settle at (Loads tab).".into());
    }
    heat_on(m, ms, None)
}

/// Steady heat conduction through a meshed solid with a heat made element by element (0.11.13,
/// Joule heating; `heat::Src`).
pub(crate) fn heat_src(m: &Model, src: crate::heat::Src) -> Result<super::solid::SolidHeatResults, String> {
    let ms = m.volume.as_deref().ok_or("This 3D solid has no imported mesh.")?;
    super::quality::refuse(ms)?;
    heat_on(m, ms, src)
}

fn heat_on(m: &Model, ms: &TetMesh, src: crate::heat::Src) -> Result<super::solid::SolidHeatResults, String> {
    let a = heat_asm(m, ms, false, src)?;
    let (u, stats) = a.sys.solve(&a.held, &a.fixed)?;
    Ok(heat_finish(m, ms, a, &u, &u, None, stats))
}

/// 0.11.10: heat in time through a meshed solid (`transient`): the temperatures at each time
/// kept, the flux and flows at the end (over the last time step, with the heat stored).
pub fn heat_time(m: &Model, s: &super::transient::Settings) -> Result<(super::solid::SolidHeatResults, super::transient::Kept), String> {
    use super::transient::{at_factor, run, Lin};
    let ms = m.volume.as_deref().ok_or("This 3D solid has no imported mesh.")?;
    super::quality::refuse(ms)?;
    let set = heat_asm(m, ms, true, None)?;
    let rest = heat_asm(&at_factor(m, s.start, 0.0), ms, false, None)?;
    let r = run(Lin { sys: &set.sys, held: &set.held, fixed: &set.fixed }, Lin { sys: &rest.sys, held: &rest.held, fixed: &rest.fixed }, &set.cap, s)?;
    let (u_th, store) = r.theta_point(&set.cap, true, s.theta);
    let end = heat_asm(&at_factor(m, s.start, r.lam_theta), ms, false, None)?;
    let stored: f64 = store.iter().sum();
    let mut out = heat_finish(m, ms, end, &r.last, &u_th, Some(&store), r.stats.clone());
    let (_, ids) = surface(ms);
    out.frames = r.frames(&ids);
    out.time = Some(r.info(s, &set.cap, true, stored));
    out.warnings.extend(r.warnings.iter().cloned());
    Ok((out, r.kept()))
}

/// The temperatures at every node of a meshed solid in steady heat conduction, for thermal
/// stress (0.11.10).
pub(crate) fn temperatures(m: &Model) -> Result<Vec<f64>, String> {
    let ms = m.volume.as_deref().ok_or("This 3D solid has no imported mesh.")?;
    let a = heat_asm(m, ms, false, None)?;
    Ok(a.sys.solve(&a.held, &a.fixed)?.0)
}

/// A meshed solid's heat conduction, assembled (0.11.10: shared by the steady solve and the
/// solve in time; the capacity ∫ ρ c Nᵢ Nⱼ in the lower triangle when asked for).
pub(crate) struct HeatAsm {
    pub sys: System,
    pub held: Vec<bool>,
    pub fixed: Vec<f64>,
    pub cap: Vec<(usize, usize, f64)>,
    el_k: Vec<f64>,
    fload: Vec<(u32, f64)>,
    conv: Vec<(u32, f64, f64, Vec<(f64, Vec<(usize, f64)>)>)>,
    sup_nodes: Vec<(u32, Vec<usize>)>,
    warnings: Vec<String>,
}

pub(crate) fn heat_asm(m: &Model, ms: &TetMesh, with_cap: bool, src: crate::heat::Src) -> Result<HeatAsm, String> {
    let mut kc: HashMap<u32, (f64, f64)> = HashMap::new();
    let mut el_k = Vec::with_capacity(ms.tets.len());
    let mut el_c = Vec::with_capacity(ms.tets.len());
    for e in 0..ms.tets.len() {
        let id = mat_of(ms, e);
        if let Some(&(k, c)) = kc.get(&id) {
            el_k.push(k);
            el_c.push(c);
            continue;
        }
        let mt = material(m, id)?;
        if mt.k <= 0.0 {
            return Err(format!("{}: heat conduction needs a thermal conductivity above zero (Home › Materials).", mt.name));
        }
        let c = if with_cap { super::transient::capacity_of(mt)? } else { 0.0 };
        kc.insert(id, (mt.k, c));
        el_k.push(mt.k);
        el_c.push(c);
    }
    let mut cap = vec![];
    if with_cap {
        // The consistent capacity: the full rule for bricks (exact for parallelepipeds), the
        // 14-point rule for tetrahedra (degree 5: exact for NᵢNⱼ of 10-node ones).
        let crule = if ms.hex { super::hex::rule(ms.per()) } else { rule14() };
        for (el, &c) in ms.tets.iter().zip(&el_c) {
            let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
            for &(x, w) in &crule {
                let (_, n, det) = if ms.hex { super::hex::grads(&xyz, x) } else { grads(&xyz, ms.order, x) };
                let w = w * det * c;
                for i in 0..el.len() {
                    for j in 0..=i {
                        let (r, cc) = (el[i] as usize, el[j] as usize);
                        let v = n[i] * n[j] * w;
                        if r >= cc {
                            cap.push((r, cc, v));
                        } else {
                            cap.push((cc, r, v));
                        }
                    }
                }
            }
        }
    }
    let nn = ms.nodes.len();
    let mut sys = System::lower(nn);
    let mut warnings = vec![];
    let gen: Vec<(u32, f64)> = m.loads.iter().filter_map(|l| if let (LoadKind::Heat { q }, Target::Body) = (&l.kind, &l.at) { Some((l.id, *q)) } else { None }).collect();
    let mut fgen = vec![0.0; gen.len()];
    let rule = if ms.hex { super::hex::rule(ms.per()) } else if gen.is_empty() && src.is_none() { rule(ms.order) } else { rule14() };
    let mut fsrc = 0.0;
    // 0.11.2: hexahedra with their own shape functions and full rule.
    let at = |xyz: &[[f64; 3]], x: [f64; 3]| if ms.hex { super::hex::grads(xyz, x) } else { grads(xyz, ms.order, x) };
    for (e, (el, &kk)) in ms.tets.iter().zip(&el_k).enumerate() {
        let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
        let nd = el.len();
        for &(x, w) in &rule {
            let (g, n, det) = at(&xyz, x);
            if det <= 0.0 {
                return Err("The mesh has an element turned inside out; remesh it.".into());
            }
            let w = w * det;
            if let Some((_, sv)) = src {
                // The heat made, interpolated from the element's nodes.
                let q = w * n.iter().zip(&sv[e]).map(|(a, b)| a * b).sum::<f64>();
                for i in 0..nd {
                    sys.f[el[i] as usize] += n[i] * q;
                    fsrc += n[i] * q;
                }
            }
            for i in 0..nd {
                for j in 0..=i {
                    let (r, c) = (el[i] as usize, el[j] as usize);
                    let v = kk * dot(g[i], g[j]) * w;
                    if r >= c {
                        sys.add(r, c, v);
                    } else {
                        sys.add(c, r, v);
                    }
                }
                for (gi, &(_, q)) in gen.iter().enumerate() {
                    sys.f[el[i] as usize] += n[i] * q * w;
                    fgen[gi] += n[i] * q * w;
                }
            }
        }
    }
    if !ms.ties.is_empty() {
        let mut dg = vec![0.0; nn];
        for &(i, j, v) in &sys.k {
            if i == j {
                dg[i] += v;
            }
        }
        let mean = dg.iter().sum::<f64>() / nn.max(1) as f64;
        tie(&mut sys, ms, 1, 1e4 * mean);
    }
    let face = |at: &Target| facets_on(m, ms, at);
    let points = |fs: &[(u32, u8)]| fs.iter().flat_map(|&(e, k)| facet_points(ms, e as usize, k as usize)).collect::<Vec<_>>();
    let mut fload: Vec<(u32, f64)> = gen.iter().zip(&fgen).map(|((id, _), q)| (*id, *q)).collect();
    fload.extend(src.map(|(id, _)| (id, fsrc)));
    let mut conv: Vec<(u32, f64, f64, Vec<(f64, Vec<(usize, f64)>)>)> = vec![];
    for l in &m.loads {
        match (&l.kind, face(&l.at)) {
            (LoadKind::Flux { q } | LoadKind::Current { i: q }, Some(fs)) => {
                // 0.11.13: a whole current, spread evenly over the face's area.
                let pts = points(&fs);
                let q = if matches!(l.kind, LoadKind::Current { .. }) { let a: f64 = pts.iter().map(|(_, nv, ns)| dot(*nv, *nv).sqrt() * ns.iter().map(|x| x.1).sum::<f64>()).sum(); if a > 0.0 { q / a } else { 0.0 } } else { *q };
                let mut total = 0.0;
                for (_, nv, ns) in pts {
                    let da = dot(nv, nv).sqrt();
                    for (n, w) in ns {
                        sys.f[n] += w * q * da;
                        total += w * q * da;
                    }
                }
                fload.push((l.id, total));
            }
            (LoadKind::Convection { h, t_inf }, Some(fs)) => {
                let mut pts = vec![];
                for (_, nv, ns) in points(&fs) {
                    let da = dot(nv, nv).sqrt();
                    for &(a, sa) in &ns {
                        sys.f[a] += sa * h * t_inf * da;
                        for &(b2, sb) in &ns {
                            if a >= b2 {
                                sys.add(a, b2, sa * sb * h * da);
                            }
                        }
                    }
                    pts.push((da, ns));
                }
                conv.push((l.id, *h, *t_inf, pts));
            }
            (LoadKind::Heat { .. }, _) if l.at == Target::Body => {}
            _ => warnings.push("A load that does not act in heat conduction on an imported mesh (forces, pressures, gravity, or a heat load off its faces) was left out.".into()),
        }
    }
    let mut held = vec![false; nn];
    let mut fixed = vec![0.0; nn];
    let mut sup_nodes: Vec<(u32, Vec<usize>)> = vec![];
    for s in &m.supports {
        let (SupportKind::Temperature { t: tv }, Some(fs)) = (&s.kind, face(&s.at)) else {
            warnings.push("A support that is not a fixed temperature on a face does not act in heat conduction; it was left out.".into());
            continue;
        };
        let mut nodes: Vec<usize> = fs.iter().flat_map(|&(e, k)| ms.facet(e as usize, k as usize)).map(|q| q as usize).collect();
        nodes.sort_unstable();
        nodes.dedup();
        let own: Vec<usize> = nodes.into_iter().filter(|&n| !held[n]).collect();
        for &n in &own {
            held[n] = true;
            fixed[n] = *tv;
        }
        sup_nodes.push((s.id, own));
    }
    Ok(HeatAsm { sys, held, fixed, cap, el_k, fload, conv, sup_nodes, warnings })
}

/// The flows, balance and flux of a solved meshed solid: temperatures `u` shown, the flows from
/// `uf` with `store` the heat going into storage at each node (in time; the same `u` and none
/// when steady).
fn heat_finish(m: &Model, ms: &TetMesh, a: HeatAsm, u: &[f64], uf: &[f64], store: Option<&[f64]>, stats: crate::sparse::Stats) -> super::solid::SolidHeatResults {
    use crate::heat::Flow;
    let _ = m;
    let HeatAsm { sys, el_k, fload, conv, sup_nodes, warnings, .. } = a;
    let nn = ms.nodes.len();
    let ku = sys.mul(uf);
    let work = [(0..nn).map(|n| uf[n] * ku[n]).sum(), (0..nn).map(|n| uf[n] * sys.f[n]).sum()];
    let st = |n: usize| store.map_or(0.0, |s| s[n]);
    let supports: Vec<Flow> = sup_nodes.iter().map(|(id, ns)| Flow { id: *id, q: ns.iter().map(|&n| ku[n] + st(n) - sys.f[n]).sum::<f64>() }).collect();
    let mut loads: Vec<Flow> = fload.into_iter().map(|(id, q)| Flow { id, q }).collect();
    for (id, h, t_inf, pts) in &conv {
        let q: f64 = pts.iter().map(|(da, ns)| h * (t_inf - ns.iter().map(|&(n, s)| s * uf[n]).sum::<f64>()) * da).sum();
        loads.push(Flow { id: *id, q });
    }
    let stored: f64 = store.map_or(0.0, |s| s.iter().sum());
    let total: f64 = supports.iter().chain(loads.iter()).map(|f| f.q).sum::<f64>() - stored;
    let size: f64 = supports.iter().chain(loads.iter()).map(|f| f.q.abs()).sum::<f64>() + stored.abs();
    let imbalance = if size > 0.0 { total.abs() / size } else { 0.0 };
    // Heat flux −k ∇T at each element's nodes, averaged by volume.
    let g = elem_grads(ms, u);
    let (qv, _) = smooth3(ms, &g, |k, g| g.map(|v| el_k[k] * v));
    let all: Vec<Vec<f64>> = vec![u.to_vec(), qv.iter().map(|q| q[0]).collect(), qv.iter().map(|q| q[1]).collect(), qv.iter().map(|q| q[2]).collect(), qv.iter().map(|q| dot(*q, *q).sqrt()).collect()];
    let (surface, fields, volume) = fields3(ms, &["t", "qx", "qy", "qz", "qmag"], all);
    super::solid::SolidHeatResults { surface, fields, supports, loads, imbalance, stats, warnings, elements: ms.tets.len(), nodes: nn, layers: 0, order: ms.order, size: mean_edge(ms), quality: quality(ms), volume, frames: None, time: None, elec: None, work }
}

/// Nodal values as results over the surface (min, max and where over every node) and the whole
/// solid for cutting, in the order of `keys`.
pub(crate) fn fields3(ms: &TetMesh, keys: &[&'static str], all: Vec<Vec<f64>>) -> (Surface, Vec<Field3>, Volume) {
    let (surface, ids) = surface(ms);
    let fields = keys.iter().zip(&all).map(|(key, v)| {
        let (mut imin, mut imax) = (0, 0);
        for i in 0..v.len() {
            if v[i] < v[imin] {
                imin = i;
            }
            if v[i] > v[imax] {
                imax = i;
            }
        }
        Field3 { key, min: v[imin], max: v[imax], at_min: ms.nodes[imin], at_max: ms.nodes[imax], v: ids.iter().map(|&n| v[n]).collect() }
    }).collect();
    let volume = Volume { nodes: ms.nodes.clone(), disp: vec![[0.0; 3]; ms.nodes.len()], tets: corner_tets(ms), v: all };
    (surface, fields, volume)
}

/// −∇u at each element's nodes (in the element's order; 8-node bricks from their Gauss points
/// out to the corners), with the element's volume (0.11.13: shared by the heat flux, the electric
/// fields and the Joule heat).
pub(crate) fn elem_grads(ms: &TetMesh, u: &[f64]) -> Vec<(f64, Vec<[f64; 3]>)> {
    let refs = node_ref(ms.order);
    let at = |xyz: &[[f64; 3]], x: [f64; 3]| if ms.hex { super::hex::grads(xyz, x) } else { grads(xyz, ms.order, x) };
    ms.tets
        .iter()
        .map(|el| {
            let xyz: Vec<[f64; 3]> = el.iter().map(|&q| ms.nodes[q as usize]).collect();
            let minus = |x: [f64; 3]| {
                let (g, _, _) = at(&xyz, x);
                let mut d = [0.0; 3];
                for (i, gi) in g.iter().enumerate() {
                    for c in 0..3 {
                        d[c] -= gi[c] * u[el[i] as usize];
                    }
                }
                d
            };
            if ms.hex {
                let vals = if el.len() == 8 { super::hex::extrapolate(8, &super::hex::gauss(2).into_iter().map(|p| minus(p.0)).collect::<Vec<_>>()) } else { super::hex::node_ref(el.len()).into_iter().map(minus).collect() };
                (super::hex::volume(&xyz).abs(), vals)
            } else {
                (grads(&xyz, ms.order, [0.25; 3]).2.abs() / 6.0, refs.iter().map(|&x| minus(x)).collect())
            }
        })
        .collect()
}

/// Values `f(element, −∇u)` at each element's nodes, averaged at the nodes by volume, and each
/// element's mean.
pub(crate) fn smooth3<const D: usize>(ms: &TetMesh, g: &[(f64, Vec<[f64; 3]>)], f: impl Fn(usize, [f64; 3]) -> [f64; D]) -> (Vec<[f64; D]>, Vec<[f64; D]>) {
    let nn = ms.nodes.len();
    let (mut acc, mut wsum) = (vec![[0.0; D]; nn], vec![0.0; nn]);
    let mut el = vec![[0.0; D]; g.len()];
    for (k, (e, (vol, at))) in ms.tets.iter().zip(g).enumerate() {
        for (q, d) in at.iter().enumerate() {
            let v = f(k, *d);
            let n = e[q] as usize;
            for c in 0..D {
                acc[n][c] += v[c] * vol;
                el[k][c] += v[c] / at.len() as f64;
            }
            wsum[n] += vol;
        }
    }
    (acc.iter().zip(&wsum).map(|(a, w)| a.map(|v| v / w.max(1e-300))).collect(), el)
}

/// The outer surface for drawing: the facets (quadratic ones split in four), and the lines where
/// one face meets another. Returns it with the solid's node behind each surface node.
pub fn surface(ms: &TetMesh) -> (Surface, Vec<usize>) {
    surface_split(ms, None)
}

/// 0.11.9: the surface on the nodes split by material (`ids` are then the split nodes' numbers),
/// so each side of an interface shows its own stresses.
pub(crate) fn surface_split(ms: &TetMesh, split: Option<&super::accuracy::Split>) -> (Surface, Vec<usize>) {
    let (s, ids, _) = surface_faces_by(ms, split);
    (s, ids)
}

/// The surface as `surface` gives it, with the face each drawn triangle belongs to.
fn surface_faces(ms: &TetMesh) -> (Surface, Vec<usize>, Vec<u32>) {
    surface_faces_by(ms, None)
}

fn surface_faces_by(ms: &TetMesh, split: Option<&super::accuracy::Split>) -> (Surface, Vec<usize>, Vec<u32>) {
    let mut ids: Vec<usize> = vec![];
    let mut at: HashMap<usize, u32> = HashMap::new();
    let mut idx = |n: usize, ids: &mut Vec<usize>| *at.entry(n).or_insert_with(|| {
        ids.push(n);
        (ids.len() - 1) as u32
    });
    let mut tris = vec![];
    let mut tface = vec![];
    // Each triangle's piece (0.10.21): its solid when the mesh knows them, else its material.
    let by_body = !ms.bodies.is_empty() && ms.el_body.len() == ms.tets.len();
    let mut pieces: Vec<String> = if by_body { ms.bodies.clone() } else { vec![] };
    let mut piece = vec![];
    let mut owner: HashMap<(u32, u32), Vec<(usize, [u32; 3])>> = HashMap::new();
    // 0.11.2: the elements' own edges on the surface, for drawing a hexahedral mesh's lines (the
    // drawn triangles' diagonals are not element edges).
    let mut sides: Vec<(u32, u32)> = vec![];
    let mut mids: HashMap<(u32, u32), u32> = HashMap::new();
    for (fi, fs) in ms.faces.iter().enumerate() {
        for &(e, k) in &fs.facets {
            let f0 = ms.facet(e as usize, k as usize);
            // The facet's nodes as shown (split by the element's material where materials meet);
            // its mesh nodes say which element edges are the same.
            let f: Vec<u32> = match split {
                Some(sp) => f0.iter().map(|&q| sp.id(q, mat_of(ms, e as usize)) as u32).collect(),
                None => f0.clone(),
            };
            let pc = if by_body {
                ms.el_body[e as usize]
            } else {
                let name = format!("#{}", mat_of(ms, e as usize));
                match pieces.iter().position(|x| *x == name) {
                    Some(i) => i as u32,
                    None => {
                        pieces.push(name);
                        (pieces.len() - 1) as u32
                    }
                }
            };
            let parts: Vec<[u32; 3]> = match f.len() {
                6 => vec![[f[0], f[3], f[5]], [f[3], f[1], f[4]], [f[5], f[4], f[2]], [f[3], f[4], f[5]]],
                // 0.11.2: quadrilaterals, the 8-node ones as four corner triangles and the middle.
                4 => vec![[f[0], f[1], f[2]], [f[0], f[2], f[3]]],
                8 => vec![[f[0], f[4], f[7]], [f[1], f[5], f[4]], [f[2], f[6], f[5]], [f[3], f[7], f[6]], [f[4], f[5], f[6]], [f[4], f[6], f[7]]],
                _ => vec![[f[0], f[1], f[2]]],
            };
            for p in parts {
                tris.push(p.map(|q| idx(q as usize, &mut ids)));
                tface.push(fi as u32);
                piece.push(pc);
            }
            let nc = ms.facet_corners();
            for r in 0..nc {
                let (a, b, mid) = (r, (r + 1) % nc, nc + r);
                let key = (f0[a].min(f0[b]), f0[a].max(f0[b]));
                let m = if f.len() > nc { f[mid] } else { u32::MAX };
                owner.entry(key).or_default().push((fi, [f[a], m, f[b]]));
                if ms.hex {
                    sides.push((f[a].min(f[b]), f[a].max(f[b])));
                    if m != u32::MAX {
                        mids.insert((f[a].min(f[b]), f[a].max(f[b])), m);
                    }
                }
            }
        }
    }
    let mut lines = vec![];
    let mut keys: Vec<_> = owner.keys().copied().collect();
    keys.sort_unstable();
    for key in keys {
        let o = &owner[&key];
        if o.len() == 2 && o[0].0 != o[1].0 {
            let [a, mid, b] = o[0].1;
            if mid == u32::MAX {
                lines.push([idx(a as usize, &mut ids), idx(b as usize, &mut ids)]);
            } else {
                let m = idx(mid as usize, &mut ids);
                lines.push([idx(a as usize, &mut ids), m]);
                lines.push([m, idx(b as usize, &mut ids)]);
            }
        }
    }
    sides.sort_unstable();
    sides.dedup();
    let mut edges = vec![];
    for (a, b) in sides {
        match mids.get(&(a, b)) {
            Some(&m) => {
                let m = idx(m as usize, &mut ids);
                edges.push([idx(a as usize, &mut ids), m]);
                edges.push([m, idx(b as usize, &mut ids)]);
            }
            None => edges.push([idx(a as usize, &mut ids), idx(b as usize, &mut ids)]),
        }
    }
    let nodes = ids.iter().map(|&n| ms.nodes[split.map(|sp| sp.base(n)).unwrap_or(n)]).collect();
    if pieces.len() < 2 {
        (pieces, piece) = (vec![], vec![]);
    }
    (Surface { nodes, tris, lines, piece, pieces, edges }, ids, tface)
}

/// What the window needs of an imported mesh to draw it and pick its faces (the whole mesh stays
/// in the engine): the outer surface, the face of each drawn triangle, the faces' names and sizes.
#[derive(Serialize)]
pub struct Preview {
    pub order: u8,
    /// 0.11.2: the elements, as people say them ("10-node tetrahedra", "20-node hexahedra").
    pub kind: String,
    pub elements: usize,
    pub nodes: usize,
    pub material: u32,
    pub source: String,
    pub faces: Vec<FacePreview>,
    pub surface: Surface,
    pub tface: Vec<u32>,
    /// The mesh's quality and statistics (0.10.3).
    pub quality: Quality,
    /// 0.11.4: the quality report (metrics, validity, volume) and how the mesh was made.
    pub report: super::quality::Report,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub method: String,
    /// 0.11.5: Automatic's choice of elements and its reason.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub choice: String,
}
#[derive(Serialize)]
pub struct FacePreview {
    pub name: String,
    pub facets: usize,
    pub area: f64,
}

pub fn preview(ms: &TetMesh) -> Preview {
    let (surface, _, tface) = surface_faces(ms);
    let faces = ms.faces.iter().map(|f| FacePreview { name: f.name.clone(), facets: f.facets.len(), area: f.facets.iter().flat_map(|&(e, k)| facet_points(ms, e as usize, k as usize)).map(|(_, nv, _)| dot(nv, nv).sqrt()).sum() }).collect();
    Preview { order: ms.order, kind: ms.kind(), elements: ms.tets.len(), nodes: ms.nodes.len(), material: ms.material, source: ms.source.clone(), faces, surface, tface, quality: quality(ms), report: super::quality::report(ms), method: ms.method.clone(), choice: ms.choice.clone() }
}

/// The model as the window gets it: an imported mesh replaced by its preview.
pub fn for_window(m: &Model) -> serde_json::Value {
    let mut v = serde_json::to_value(m).unwrap_or_default();
    if let (Some(ms), Some(o)) = (&m.volume, v.as_object_mut()) {
        o.insert("volume".into(), serde_json::to_value(preview(ms)).unwrap_or_default());
    }
    // Assemblies (0.6.0): the parts meshed and joined, for the 3D view and face picking.
    if !m.parts.is_empty() {
        if let Some(o) = v.as_object_mut() {
            match super::assembly::preview(m) {
                Ok(p) => o.insert("assembly".into(), p),
                Err(e) => o.insert("assembly_error".into(), e.into()),
            };
            // Each part's exact volume (0.6.3), for the Inspector.
            let vols: serde_json::Map<String, serde_json::Value> = m.parts.iter().filter_map(|p| Some((p.id.to_string(), super::modelling::volume(m, p.id)?.into()))).collect();
            o.insert("part_volume".into(), vols.into());
        }
    }
    v
}

/// The elements as tetrahedra on corner nodes for the cutting plane: quadratic ones split in eight.
fn corner_tets(ms: &TetMesh) -> Vec<[u32; 4]> {
    let mut out = vec![];
    if ms.hex {
        // 0.11.2: each hexahedron in six tetrahedra about its diagonal 0–6, on its corners.
        for el in &ms.tets {
            for [a, b] in [[1, 2], [2, 3], [3, 7], [7, 4], [4, 5], [5, 1]] {
                out.push([el[0], el[a], el[b], el[6]]);
            }
        }
        return out;
    }
    for el in &ms.tets {
        if el.len() == 4 {
            out.push([el[0], el[1], el[2], el[3]]);
            continue;
        }
        let (c0, c1, c2, c3, m01, m12, m20, m03, m13, m23) = (el[0], el[1], el[2], el[3], el[4], el[5], el[6], el[7], el[8], el[9]);
        out.extend([[c0, m01, m20, m03], [m01, c1, m12, m13], [m20, m12, c2, m23], [m03, m13, m23, c3], [m01, m12, m20, m13], [m01, m20, m03, m13], [m20, m12, m23, m13], [m20, m23, m03, m13]]);
    }
    out
}

/// The mean length of the elements' corner-to-corner edges (m).
pub fn mean_edge(ms: &TetMesh) -> f64 {
    let mut s = 0.0;
    let edges: &[(usize, usize)] = if ms.hex { &super::hex::EDGES } else { &EDGES };
    for el in &ms.tets {
        for &(a, b) in edges {
            let d = sub(ms.nodes[el[a] as usize], ms.nodes[el[b] as usize]);
            s += dot(d, d).sqrt();
        }
    }
    s / (edges.len() * ms.tets.len()).max(1) as f64
}

/// The mesh's quality in the terms the window shows: the smallest angle of any face of any
/// element, the largest ratio of longest edge to the height a regular element would need, and the
/// share of elements with every face angle over 30°.
fn quality(ms: &TetMesh) -> Quality {
    let mut acc = super::mesh::QualityAcc::new();
    if ms.hex {
        // 0.11.2: hexahedra: the smallest corner angle of any face (90° for a brick), and the
        // longest edge over the shortest.
        for (e, el) in ms.tets.iter().enumerate() {
            let p = |i: usize| ms.nodes[el[i] as usize];
            let mut worst = 180.0f64;
            for f in super::hex::FACES {
                for r in 0..4 {
                    let (a, b, c) = (p(f[r]), p(f[(r + 1) % 4]), p(f[(r + 3) % 4]));
                    let (u, v) = (sub(b, a), sub(c, a));
                    let cosv = dot(u, v) / (dot(u, u) * dot(v, v)).sqrt().max(1e-300);
                    worst = worst.min(cosv.clamp(-1.0, 1.0).acos().to_degrees());
                }
            }
            let ls: Vec<f64> = super::hex::EDGES.iter().map(|&(a, b)| { let d = sub(p(a), p(b)); dot(d, d).sqrt() }).collect();
            let (lmax, lmin) = (ls.iter().copied().fold(0.0, f64::max), ls.iter().copied().fold(f64::INFINITY, f64::min));
            let at = [0, 1, 2].map(|k| (0..8).map(|i| p(i)[k]).sum::<f64>() / 8.0);
            acc.add(e, worst, lmax / lmin.max(1e-300), at, &ls);
        }
        return acc.done();
    }
    for (e, el) in ms.tets.iter().enumerate() {
        let p = |i: usize| ms.nodes[el[i] as usize];
        let mut worst = 180.0f64;
        for f in FACES {
            for r in 0..3 {
                let (a, b, c) = (p(f[r]), p(f[(r + 1) % 3]), p(f[(r + 2) % 3]));
                let (u, v) = (sub(b, a), sub(c, a));
                let cosv = dot(u, v) / (dot(u, u) * dot(v, v)).sqrt().max(1e-300);
                worst = worst.min(cosv.clamp(-1.0, 1.0).acos().to_degrees());
            }
        }
        let ls: Vec<f64> = EDGES.iter().map(|&(a, b)| { let d = sub(p(a), p(b)); dot(d, d).sqrt() }).collect();
        let lmax = ls.iter().copied().fold(0.0, f64::max);
        let v = dot(cross(sub(p(1), p(0)), sub(p(2), p(0))), sub(p(3), p(0))).abs() / 6.0;
        // A regular tetrahedron of edge l has volume l³/(6√2).
        let ideal = lmax.powi(3) / (6.0 * 2f64.sqrt());
        let at = [0, 1, 2].map(|k| (p(0)[k] + p(1)[k] + p(2)[k] + p(3)[k]) / 4.0);
        acc.add(e, worst, (ideal / v.max(1e-300)).cbrt(), at, &ls);
    }
    acc.done()
}

#[cfg(test)]
mod tests {
    /// 0.11.3: two prescribed movements of one node direction (a fixed face and a
    /// moved face sharing an edge, or two moved faces) kept the last one with no word. Different
    /// values are refused, naming both; the same value, and fixed faces sharing an edge, are fine.
    #[test]
    fn clashing_prescribed_movements_are_refused_and_equal_ones_kept() {
        use crate::model::{Load, Support};
        let ms = grid([2, 2, 2], 2, |q| q).unwrap();
        let on = |f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: ms.face_where(f).expect("face") };
        let (x0, x1, y1, y0) = (on(&|q| q[0].abs() < 1e-9), on(&|q| (q[0] - 1.0).abs() < 1e-9), on(&|q| (q[1] - 1.0).abs() < 1e-9), on(&|q| q[1].abs() < 1e-9));
        let mut m = Model::new(Analysis::Solid);
        m.volume = Some(Box::new(ms.clone()));
        m.supports.push(Support { id: 10, at: x0.clone(), kind: SupportKind::Fixed });
        m.supports.push(Support { id: 11, at: y0.clone(), kind: SupportKind::hold(false, true, false) });
        let mv = |id, at: &Target, dx: f64, dy: f64| Load { case: 0, id, at: at.clone(), kind: LoadKind::Settlement { dx, dy, dz: 0.0 } };
        m.loads.push(mv(20, &x1, 1e-3, 0.0));
        m.next = 30;
        let r = solve(&m);
        assert!(r.is_ok(), "two held faces sharing an edge, a moved face: fine {:?}", r.err());
        // The same movement twice (a moved face on a set and on its own): fine.
        m.loads.push(mv(21, &x1, 1e-3, 0.0));
        assert!(solve(&m).is_ok());
        // Two fixed faces sharing an edge: fine.
        let mut both = m.clone();
        both.supports[1].kind = SupportKind::Fixed;
        both.loads.clear();
        both.loads.push(Load { case: 0, id: 23, at: x1.clone(), kind: LoadKind::Traction { fx: 1e3, fy: 0.0, fz: 0.0, total: true } });
        assert!(solve(&both).is_ok());
        // A different one on the same face: refused, naming both.
        m.loads[1] = mv(21, &x1, 2e-3, 0.0);
        let e = solve(&m).unwrap_err();
        assert!(e.contains("Load 21") && e.contains("load 20 moves them 1.0000 mm") && e.contains("along x"), "{e}");
        // A moved face sharing an edge with a fixed one: refused, naming the support.
        m.loads.truncate(1);
        m.loads.push(mv(22, &y1, 0.0, -1e-3));
        let e = solve(&m).unwrap_err();
        assert!(e.contains("Load 22") && e.contains("support 10 holds them still") && e.contains("along y"), "{e}");
    }

    /// 0.11.3: a material the mesh names but the model does not have was the first
    /// material, with no word. Now the solve and the model's check name it, and a material the
    /// mesh uses cannot be deleted.
    #[test]
    fn a_missing_material_of_the_mesh_is_named_not_replaced() {
        use crate::doc::{Doc, Op};
        use crate::model::Material;
        let mut m = crate::examples::get("elbow").unwrap();
        assert!(crate::solve_for(&m, None).is_ok(), "the elbow solves with its one material");
        let mut two = Material::steel(m.next);
        two.name = "Second steel".into();
        two.e *= 0.5;
        m.next += 1;
        let id = two.id;
        m.materials.push(two);
        m.volume.as_mut().unwrap().material = id;
        assert!(m.check().is_ok());
        // Deleting the mesh's material is refused (it was allowed, and the solve took material 1).
        let mut d = Doc::new(m.clone());
        let e = d.apply(Op::Delete { ids: vec![id] }).unwrap_err();
        assert!(e.contains("Second steel") && e.contains("still used"), "{e}");
        // An element's own material counts too.
        let mut per = m.clone();
        let v = per.volume.as_mut().unwrap();
        v.material = per.materials[0].id;
        v.mats = vec![per.materials[0].id; v.tets.len()];
        v.mats[0] = id;
        assert!(Doc::new(per).apply(Op::Delete { ids: vec![id] }).is_err());
        // A mesh naming a material the model lacks: the check and the solve say which.
        let mut lost = m.clone();
        lost.materials.retain(|x| x.id != id);
        assert!(lost.check().unwrap_err().contains(&format!("material {id}")));
        let e = crate::solve_for(&lost, None).unwrap_err();
        assert!(e.contains(&format!("material {id} does not exist")), "{e}");
        assert!(material(&lost, id).is_err() && material(&lost, 0).is_ok());
        // A file that lost it opens with the first material, and says so.
        let (back, warn) = crate::model::from_json(&serde_json::to_string(&lost).unwrap()).unwrap();
        assert_eq!(back.volume.as_ref().unwrap().material, back.materials[0].id);
        assert!(warn.iter().any(|w| w.contains("material of the imported mesh was missing")), "{warn:?}");
        // No material given (0) with one material in the model: that one, as before.
        let mut none = crate::examples::get("elbow").unwrap();
        none.volume.as_mut().unwrap().material = 0;
        assert!(none.check().is_ok() && crate::solve_for(&none, None).is_ok());
    }

    use super::*;

    #[test]
    fn each_drawn_triangle_knows_its_solid() {
        // Two bars end to end (display groups, 0.10.21): every surface triangle names the solid of
        // its element, and the end faces at x = 0 and x = 1 belong to Bar1 and Bar2.
        let mut ms = grid([4, 1, 1], 2, |q| q).unwrap();
        ms.bodies = vec!["Bar1".into(), "Bar2".into()];
        ms.el_body = ms.tets.iter().map(|el| u32::from(el.iter().take(4).map(|&n| ms.nodes[n as usize][0]).sum::<f64>() / 4.0 > 0.5)).collect();
        let (s, _) = surface(&ms);
        assert_eq!(s.pieces, ["Bar1", "Bar2"]);
        assert_eq!(s.piece.len(), s.tris.len());
        for (t, &p) in s.tris.iter().zip(&s.piece) {
            let x = t.iter().map(|&n| s.nodes[n as usize][0]).sum::<f64>() / 3.0;
            assert_eq!(p, u32::from(x > 0.5), "triangle at x = {x}");
        }
        // One solid: nothing to group.
        ms.bodies.clear();
        ms.el_body.clear();
        let (s, _) = surface(&ms);
        assert!(s.pieces.is_empty() && s.piece.is_empty());
    }

    #[test]
    fn the_fourteen_point_rule_is_exact_to_degree_five() {
        // ∫ ξ^a η^b ζ^c over the unit tetrahedron = a! b! c! / (a + b + c + 3)!.
        let f = |n: u32| (1..=n).map(|k| k as f64).product::<f64>();
        for a in 0..=5u32 {
            for b in 0..=5 - a {
                for c in 0..=5 - a - b {
                    let got: f64 = rule14().iter().map(|(p, w)| w * p[0].powi(a as i32) * p[1].powi(b as i32) * p[2].powi(c as i32)).sum();
                    let want = f(a) * f(b) * f(c) / f(a + b + c + 3);
                    assert!((got - want).abs() < 1e-13, "{a} {b} {c}: {got} {want}");
                }
            }
        }
    }

    #[test]
    fn a_unit_cube_has_six_faces_and_its_volume() {
        for order in [1, 2] {
            let m = grid([2, 2, 2], order, |p| p).unwrap();
            assert_eq!(m.faces.len(), 6, "{:?}", m.faces.iter().map(|f| f.facets.len()).collect::<Vec<_>>());
            let v: f64 = (0..m.tets.len()).map(|t| m.vol6(t) / 6.0).sum();
            assert!((v - 1.0).abs() < 1e-12, "{v}");
            // Every facet's normal points out of the cube.
            for f in &m.faces {
                for &(e, k) in &f.facets {
                    let ff = m.facet(e as usize, k as usize);
                    let p = |i: usize| m.nodes[ff[i] as usize];
                    let n = cross(sub(p(1), p(0)), sub(p(2), p(0)));
                    let c = [0, 1, 2].map(|j| (p(0)[j] + p(1)[j] + p(2)[j]) / 3.0 - 0.5);
                    assert!(dot(n, c) > 0.0);
                }
            }
        }
    }

    #[test]
    fn shape_functions_sum_to_one_and_reproduce_a_linear_field() {
        let xyz: Vec<[f64; 3]> = node_ref(2).iter().map(|p| [2.0 * p[0] + 0.3 * p[1], p[1] + 0.1, 1.5 * p[2] + 0.2 * p[0]]).collect();
        let (g, n, det) = grads(&xyz, 2, [0.2, 0.3, 0.1]);
        assert!((n.iter().sum::<f64>() - 1.0).abs() < 1e-14 && det > 0.0);
        // d/dx of x is 1, of y is 0.
        let dx: f64 = g.iter().zip(&xyz).map(|(gi, p)| gi[0] * p[0]).sum();
        let dy: f64 = g.iter().zip(&xyz).map(|(gi, p)| gi[0] * p[1]).sum();
        assert!((dx - 1.0).abs() < 1e-12 && dy.abs() < 1e-12);
    }

    #[test]
    fn gmsh_and_inp_files_read_to_the_same_mesh() {
        // One quadratic tetrahedron, with a named face, in both formats.
        let msh = "$MeshFormat\n2.2 0 8\n$EndMeshFormat\n$PhysicalNames\n1\n2 7 \"Base\"\n$EndPhysicalNames\n$Nodes\n10\n1 0 0 0\n2 10 0 0\n3 0 10 0\n4 0 0 10\n5 5 0 0\n6 5 5 0\n7 0 5 0\n8 0 0 5\n9 0 5 5\n10 5 0 5\n$EndNodes\n$Elements\n2\n1 9 2 7 1 1 3 2 7 6 5\n2 11 2 1 1 1 2 3 4 5 6 7 8 9 10\n$EndElements\n";
        let a = read_msh(msh, 1e-3).unwrap();
        let inp = "*NODE\n1, 0, 0, 0\n2, 10, 0, 0\n3, 0, 10, 0\n4, 0, 0, 10\n5, 5, 0, 0\n6, 5, 5, 0\n7, 0, 5, 0\n8, 0, 0, 5\n9, 5, 0, 5\n10, 0, 5, 5\n*ELEMENT, TYPE=C3D10, ELSET=ALL\n1, 1, 2, 3, 4, 5, 6, 7, 8, 9,\n 10\n*SURFACE, NAME=Base\nALL, S1\n";
        let b = read_inp(inp, 1e-3).unwrap();
        // 0.11.3: a surface on a missing element set, a missing element or a tetrahedron's S5 came
        // out short with no word; each is refused, naming it.
        for (bad, says) in [("NONE, S1", "element set NONE"), ("7, S1", "element 7"), ("ALL, S5", "face S5")] {
            let e = read_inp(&inp.replace("ALL, S1", bad), 1e-3).unwrap_err();
            assert!(e.contains("surface Base") && e.contains(says), "{bad}: {e}");
        }
        assert_eq!((a.order, b.order, a.tets.len(), b.tets.len()), (2, 2, 1, 1));
        assert_eq!(a.faces[0].name, "Base");
        assert_eq!(b.faces[0].name, "Base");
        // The same nodes in the same places.
        let pos = |m: &TetMesh| { let mut v: Vec<[i64; 3]> = m.tets[0].iter().map(|&i| m.nodes[i as usize].map(|c| (c * 1e6).round() as i64)).collect(); v.sort(); v };
        assert_eq!(pos(&a), pos(&b));
        // Each mid-node sits halfway along its edge.
        for m in [&a, &b] {
            for (i, (p, q)) in EDGES.iter().enumerate() {
                let (x, y, z) = (m.nodes[m.tets[0][*p] as usize], m.nodes[m.tets[0][*q] as usize], m.nodes[m.tets[0][4 + i] as usize]);
                assert!((0..3).all(|c| ((x[c] + y[c]) / 2.0 - z[c]).abs() < 1e-12), "edge {i}");
            }
        }
        // 4.1 format: the same tetrahedron.
        let v4 = "$MeshFormat\n4.1 0 8\n$EndMeshFormat\n$Nodes\n1 4 1 4\n3 1 0 4\n1\n2\n3\n4\n0 0 0\n10 0 0\n0 10 0\n0 0 10\n$EndNodes\n$Elements\n1 1 1 1\n3 1 4 1\n1 1 2 3 4\n$EndElements\n";
        let c = read_msh(v4, 1e-3).unwrap();
        assert_eq!((c.order, c.tets.len(), c.faces.len()), (1, 1, 4));
        // What cannot be read says why.
        assert!(read_msh("$MeshFormat\n4.1 1 8\n$EndMeshFormat\n", 1.0).unwrap_err().contains("binary"));
        // 0.11.2: a brick of one node eight times over is flat; reduced integration is refused.
        assert!(read_inp("*NODE\n1,0,0,0\n*ELEMENT, TYPE=C3D8\n1,1,1,1,1,1,1,1,1\n", 1.0).unwrap_err().contains("flat"));
        assert!(read_inp("*NODE\n1,0,0,0\n*ELEMENT, TYPE=C3D8R\n1,1,1,1,1,1,1,1,1\n", 1.0).unwrap_err().contains("reduced integration"));
        // 0.11.3: modified, hybrid and coupled forms were read as plain elements; refused now, by name.
        for (ty, why) in [("C3D10M", "modified"), ("C3D10H", "hybrid"), ("C3D4H", "hybrid"), ("C3D8H", "hybrid"), ("C3D20H", "hybrid"), ("C3D10T", "temperature"), ("C3D20RH", "reduced")] {
            let e = read_inp(&format!("*NODE\n1,0,0,0\n*ELEMENT, TYPE={ty}\n1,1,1,1,1\n"), 1.0).unwrap_err();
            assert!(e.contains(ty) && e.contains(why), "{ty}: {e}");
        }
    }

    #[test]
    fn gmsh_hexahedra_are_read_with_their_mid_nodes_on_their_edges() {
        // 0.11.2: a 2 × 3 × 5 mm brick as Gmsh 4.12 writes it (20 nodes, its own order of
        // mid-edge nodes), a named quadrilateral face; and the same as C3D20 in an .inp file.
        let msh = "$MeshFormat\n2.2 0 8\n$EndMeshFormat\n$PhysicalNames\n2\n2 1 \"Base\"\n3 2 \"v\"\n$EndPhysicalNames\n$Nodes\n20\n1 0 0 5\n2 0 0 0\n3 0 3 5\n4 0 3 0\n5 2 0 5\n6 2 0 0\n7 2 3 5\n8 2 3 0\n9 0 0 2.5\n10 0 1.5 5\n11 0 3 2.5\n12 0 1.5 0\n13 2 0 2.5\n14 2 1.5 5\n15 2 3 2.5\n16 2 1.5 0\n17 1 0 0\n18 1 0 5\n19 1 3 0\n20 1 3 5\n$EndNodes\n$Elements\n2\n1 16 2 1 5 2 4 8 6 12 19 16 17\n2 17 2 2 1 3 1 2 4 7 5 6 8 10 11 20 9 18 12 17 19 14 15 13 16\n$EndElements\n";
        let a = read_msh(msh, 1e-3).unwrap();
        assert!(a.hex && a.order == 2 && a.tets.len() == 1 && a.per() == 20);
        let mid_ok = |m: &TetMesh| super::super::hex::EDGES.iter().enumerate().all(|(i, &(p, q))| { let (x, y, z) = (m.nodes[m.tets[0][p] as usize], m.nodes[m.tets[0][q] as usize], m.nodes[m.tets[0][8 + i] as usize]); (0..3).all(|c| ((x[c] + y[c]) / 2.0 - z[c]).abs() < 1e-12) });
        assert!(mid_ok(&a), "{:?}", a.tets[0]);
        assert!((super::super::hex::volume(&a.tets[0].iter().map(|&q| a.nodes[q as usize]).collect::<Vec<_>>()) - 30e-9).abs() < 1e-18);
        let base = a.faces.iter().find(|f| f.name == "Base").expect("named face");
        assert_eq!(base.facets.len(), 1);
        assert!(a.facet(base.facets[0].0 as usize, base.facets[0].1 as usize).iter().all(|&q| a.nodes[q as usize][2] == 0.0));
        assert_eq!(a.faces.len(), 6);
        // The quadrilateral faces' area and outward normals.
        let area: f64 = a.faces.iter().flat_map(|f| f.facets.iter()).flat_map(|&(e, k)| facet_points(&a, e as usize, k as usize)).map(|(_, n, _)| dot(n, n).sqrt()).sum();
        assert!((area - 2.0 * (6.0 + 10.0 + 15.0) * 1e-6).abs() < 1e-15);
        // As C3D20, S1 the element's ζ = −1 face (here the face x = 0, by Gmsh's corner order).
        let mut inp = String::from("*NODE\n");
        for (i, p) in a.nodes.iter().enumerate() {
            inp += &format!("{}, {}, {}, {}\n", i + 1, p[0] * 1e3, p[1] * 1e3, p[2] * 1e3);
        }
        let ids: Vec<String> = a.tets[0].iter().map(|n| (n + 1).to_string()).collect();
        inp += &format!("*ELEMENT, TYPE=C3D20, ELSET=E\n1, {}\n{}\n*SURFACE, NAME=Bottom\nE, S1\n", ids[..15].join(", "), ids[15..].join(", "));
        let b = read_inp(&inp, 1e-3).unwrap();
        assert!(b.hex && mid_ok(&b) && !b.full);
        let bot = b.faces.iter().find(|f| f.name == "Bottom").expect("S1");
        assert!(b.facet(bot.facets[0].0 as usize, bot.facets[0].1 as usize).iter().all(|&q| b.nodes[q as usize][0] == 0.0));
        // C3D8 is full integration; mixing it with tetrahedra is refused.
        let c8 = "*NODE\n1,0,0,0\n2,1,0,0\n3,1,1,0\n4,0,1,0\n5,0,0,1\n6,1,0,1\n7,1,1,1\n8,0,1,1\n*ELEMENT, TYPE=C3D8\n1,1,2,3,4,5,6,7,8\n";
        assert!(read_inp(c8, 1.0).is_ok_and(|m| m.hex && m.full && m.order == 1));
        assert!(read_inp(&c8.replace("C3D8", "C3D8I"), 1.0).is_ok_and(|m| m.hex && !m.full));
        assert!(read_inp(&format!("{c8}*ELEMENT, TYPE=C3D4\n2,1,2,3,5\n"), 1.0).unwrap_err().contains("mixes"));
        // A Gmsh mesh with a prism (a hex-dominant mesh) is refused, saying so.
        let prism = msh.replace("$Elements\n2\n", "$Elements\n3\n3 6 2 2 1 1 2 3 4 5 6\n");
        assert!(read_msh(&prism, 1.0).unwrap_err().contains("prisms"));
        // A brick mirrored (numbered the other way round) is turned back, not refused.
        let mirrored = c8.replace("1,1,2,3,4,5,6,7,8", "1,1,4,3,2,5,8,7,6");
        let m = read_inp(&mirrored, 1.0).unwrap();
        assert!(super::super::hex::worst_jacobian(&m.tets[0].iter().map(|&q| m.nodes[q as usize]).collect::<Vec<_>>()) > 0.99);
    }
}
