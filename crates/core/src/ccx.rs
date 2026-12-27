//! Side by side with CalculiX (0.10.22): the same mesh, material, supports and loads solved by
//! Datum Mesh and by CalculiX (`ccx`, an open solver under the GPL, run here as a separate program
//! for checking only; it is never part of the app), the movements compared node by node, and the
//! natural frequencies mode by mode. The CalculiX input is written from the mesh and the model's
//! loads by this module, independently of Datum Mesh's own load vectors: pressures go to CalculiX as
//! face loads, an edge force as the textbook 1/6, 2/3, 1/6 split of a uniform load on a quadratic
//! edge. Needs `ccx` on the PATH:
//!
//!   cargo test -p datum-core --lib ccx -- --ignored --nocapture
//!
//! writes `docs/verification/calculix.md`.

use crate::doc::{Doc, Item};
use crate::model::{Analysis, Load, LoadKind, Model, Support, SupportKind, Target};
use crate::solids::tet::{grid, TetMesh};
use std::collections::HashMap;
use std::fmt::Write;
use std::path::Path;

/// One line of the record: the case, what is compared, the two values, how far apart.
struct Row {
    case: String,
    what: String,
    ours: f64,
    theirs: f64,
    diff: f64,
    unit: &'static str,
}

fn add(d: &mut Doc, it: Item) {
    d.apply(crate::doc::Op::Add { item: it }).expect("add");
}

/// Run CalculiX on `inp` in `dir` and return its .dat text.
fn ccx(dir: &Path, name: &str, inp: &str) -> String {
    std::fs::write(dir.join(format!("{name}.inp")), inp).unwrap();
    let out = std::process::Command::new("ccx").arg("-i").arg(name).current_dir(dir).output().expect("ccx on the PATH");
    let log = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(!log.contains("*ERROR"), "CalculiX: {}", log[log.find("*ERROR").unwrap()..].chars().take(400).collect::<String>());
    std::fs::read_to_string(dir.join(format!("{name}.dat"))).unwrap_or_default()
}

/// The node values printed under a heading of the .dat file (node id, then values).
fn table(dat: &str, heading: &str) -> HashMap<usize, Vec<f64>> {
    let mut out = HashMap::new();
    let mut on = false;
    for line in dat.lines() {
        if line.trim_start().starts_with(heading) {
            on = true;
            continue;
        }
        if !on {
            continue;
        }
        let t: Vec<&str> = line.split_whitespace().collect();
        if t.is_empty() {
            if !out.is_empty() {
                break;
            }
            continue;
        }
        match t[0].parse::<usize>() {
            Ok(n) => {
                out.insert(n, t[1..].iter().filter_map(|x| x.replace('D', "E").parse::<f64>().ok()).collect());
            }
            Err(_) => {
                if !out.is_empty() {
                    break;
                }
            }
        }
    }
    out
}

/// The frequencies (Hz) in the .dat file's eigenvalue table.
fn frequencies(dat: &str) -> Vec<f64> {
    let mut out = vec![];
    let mut on = false;
    for line in dat.lines() {
        if line.contains("E I G E N V A L U E   O U T P U T") {
            on = true;
            continue;
        }
        if on {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.len() >= 5 && t[0].parse::<usize>().is_ok() {
                out.push(t[3].replace('D', "E").parse::<f64>().unwrap());
            } else if !out.is_empty() {
                break;
            }
        }
    }
    out
}

/// The largest difference of two movement fields over the largest movement.
fn compare(ours: &[[f64; 3]], theirs: &HashMap<usize, Vec<f64>>) -> (f64, f64, f64) {
    let (mut big, mut bigt, mut diff) = (0.0f64, 0.0f64, 0.0f64);
    for (i, u) in ours.iter().enumerate() {
        let t = theirs.get(&(i + 1)).unwrap_or_else(|| panic!("CalculiX printed no movement for node {}", i + 1));
        let t = [t[0], t[1], *t.get(2).unwrap_or(&0.0)];
        big = big.max((u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt());
        bigt = bigt.max((t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt());
        diff = diff.max(((u[0] - t[0]).powi(2) + (u[1] - t[1]).powi(2) + (u[2] - t[2]).powi(2)).sqrt());
    }
    (big, bigt, diff / bigt.max(1e-300))
}

// ---------- 3D: tetrahedra ----------

/// The nodes of each CalculiX face of a tetrahedron (corners, by local index): faces 1 to 4.
const CFACES: [[usize; 3]; 4] = [[0, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]];

/// The CalculiX input for a meshed solid: nodes, elements (corner order checked), material,
/// supports by node, pressures by element face, then a static step or a frequency step.
fn inp3(m: &Model, ms: &TetMesh, freq: usize) -> String {
    let mut s = String::from("*HEADING\nDatum Mesh side by side\n*NODE, NSET=NALL\n");
    for (i, p) in ms.nodes.iter().enumerate() {
        let _ = writeln!(s, "{}, {:.12e}, {:.12e}, {:.12e}", i + 1, p[0], p[1], p[2]);
    }
    // 0.11.2: hexahedra as C3D8 (full integration), C3D8I (incompatible modes) or C3D20, whose
    // node order is ours.
    let typ = match (ms.hex, ms.order, ms.full) {
        (true, 2, _) => "C3D20",
        (true, _, true) => "C3D8",
        (true, _, false) => "C3D8I",
        (false, 2, _) => "C3D10",
        _ => "C3D4",
    };
    let _ = writeln!(s, "*ELEMENT, TYPE={typ}, ELSET=EALL");
    for (e, el) in ms.tets.iter().enumerate() {
        // At most 16 entries on a line (the 20-node bricks run on to a second line).
        let ids: Vec<String> = el.iter().map(|n| (n + 1).to_string()).collect();
        let _ = writeln!(s, "{}, {}", e + 1, ids[..ids.len().min(15)].join(", "));
        if ids.len() > 15 {
            let _ = writeln!(s, "{}", ids[15..].join(", "));
        }
    }
    let mat = &m.materials[0];
    let _ = writeln!(s, "*MATERIAL, NAME=M\n*ELASTIC\n{:.12e}, {}\n*DENSITY\n{:.12e}\n*SOLID SECTION, ELSET=EALL, MATERIAL=M", mat.e, mat.nu, mat.rho.max(1e-12));
    let _ = writeln!(s, "*STEP\n{}\n*BOUNDARY", if freq > 0 { format!("*FREQUENCY\n{freq}") } else { "*STATIC".into() });
    for sp in &m.supports {
        let Target::Face { face } = sp.at.clone() else { continue };
        for &(e, k) in &ms.faces[face as usize].facets {
            let f = ms.facet(e as usize, k as usize);
            let c: Vec<[f64; 3]> = f[..3].iter().map(|&q| ms.nodes[q as usize]).collect();
            let n = [(c[1][1] - c[0][1]) * (c[2][2] - c[0][2]) - (c[1][2] - c[0][2]) * (c[2][1] - c[0][1]), (c[1][2] - c[0][2]) * (c[2][0] - c[0][0]) - (c[1][0] - c[0][0]) * (c[2][2] - c[0][2]), (c[1][0] - c[0][0]) * (c[2][1] - c[0][1]) - (c[1][1] - c[0][1]) * (c[2][0] - c[0][0])];
            let axis = (0..3).max_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs())).unwrap() + 1;
            for &q in &f {
                match sp.kind {
                    SupportKind::Fixed => {
                        let _ = writeln!(s, "{}, 1, 3", q + 1);
                    }
                    _ => {
                        let _ = writeln!(s, "{}, {axis}, {axis}", q + 1);
                    }
                }
            }
        }
    }
    if freq == 0 {
        let _ = writeln!(s, "*DLOAD");
        for l in &m.loads {
            let (Target::Face { face }, LoadKind::Pressure { p }) = (l.at.clone(), l.kind.clone()) else { continue };
            for &(e, k) in &ms.faces[face as usize].facets {
                let el = &ms.tets[e as usize];
                let corners: Vec<u32> = ms.facet(e as usize, k as usize)[..ms.facet_corners()].to_vec();
                let same = |f: &[usize]| { let mut a: Vec<u32> = f.iter().map(|&i| el[i]).collect(); let mut b = corners.clone(); a.sort(); b.sort(); a == b };
                let cf = if ms.hex { crate::solids::hex::FACES.iter().position(|f| same(f)) } else { CFACES.iter().position(|f| same(f)) }.unwrap() + 1;
                let _ = writeln!(s, "{}, P{cf}, {:.12e}", e + 1, p);
            }
        }
        s += "*NODE PRINT, NSET=NALL\nU\n";
    }
    s += "*END STEP\n";
    s
}

fn solid_model(ms: TetMesh) -> Doc {
    let mut d = Doc::new(Model::new(Analysis::Solid));
    d.m.materials[0].e = 200e9;
    d.m.materials[0].nu = 0.3;
    d.m.materials[0].rho = 7850.0;
    d.m.volume = Some(Box::new(ms));
    d
}
fn face(d: &Doc, f: &dyn Fn([f64; 3]) -> bool) -> Target {
    Target::Face { face: d.m.volume.as_ref().unwrap().face_where(f).expect("face") }
}

/// A static solid case: Datum Mesh's movements against CalculiX's.
fn solid_static(dir: &Path, name: &str, case: &str, d: &Doc, rows: &mut Vec<Row>) {
    let ms = d.m.volume.as_ref().unwrap();
    let r = crate::solids::tet::solve(&d.m).expect("solve");
    assert_eq!(r.volume.nodes, ms.nodes, "the results' nodes are the mesh's");
    let t = table(&ccx(dir, name, &inp3(&d.m, ms, 0)), "displacements");
    let (big, bigt, diff) = compare(&r.volume.disp, &t);
    let what = format!("Largest movement ({} {}, {} nodes)", ms.tets.len(), ms.kind(), ms.nodes.len());
    rows.push(Row { case: case.into(), what, ours: big, theirs: bigt, diff, unit: "m" });
}

// ---------- 2D: triangles ----------

/// The CalculiX input for a plane part (plane stress, or axisymmetric): 6-node triangles.
fn inp2(m: &Model, r: &crate::plane::PlaneResults) -> String {
    let ms = &r.mesh;
    let axi = m.analysis == Analysis::Axi;
    let mut s = String::from("*HEADING\nDatum Mesh side by side\n*NODE, NSET=NALL\n");
    for (i, p) in ms.nodes.iter().enumerate() {
        let _ = writeln!(s, "{}, {:.12e}, {:.12e}", i + 1, p[0], p[1]);
    }
    assert_eq!(ms.order, 2, "6-node triangles");
    let _ = writeln!(s, "*ELEMENT, TYPE={}, ELSET=EALL", if axi { "CAX6" } else if m.analysis == Analysis::Strain { "CPE6" } else { "CPS6" });
    // Corners counter-clockwise, as CalculiX wants them.
    let mut tris = vec![];
    for t in &ms.tris {
        let p = |i: usize| ms.nodes[t[i] as usize];
        let a = (p(1)[0] - p(0)[0]) * (p(2)[1] - p(0)[1]) - (p(2)[0] - p(0)[0]) * (p(1)[1] - p(0)[1]);
        tris.push(if a > 0.0 { t.clone() } else { vec![t[0], t[2], t[1], t[5], t[4], t[3]] });
    }
    for (e, t) in tris.iter().enumerate() {
        let _ = writeln!(s, "{}, {}", e + 1, t.iter().map(|n| (n + 1).to_string()).collect::<Vec<_>>().join(", "));
    }
    let mat = &m.materials[0];
    let _ = writeln!(s, "*MATERIAL, NAME=M\n*ELASTIC\n{:.12e}, {}\n*SOLID SECTION, ELSET=EALL, MATERIAL=M\n{}", mat.e, mat.nu, if axi { String::new() } else if m.analysis == Analysis::Strain { "1.0".into() } else { format!("{:.12e}", m.thickness) });
    let _ = writeln!(s, "*STEP\n*STATIC\n*BOUNDARY");
    // Each boundary edge of the mesh, by the model's shape edge.
    let on = |t: &Target| -> Vec<&crate::mesh::BEdge> { match t { Target::Edge { shape, edge } => ms.edges.iter().filter(|b| b.shape == *shape && b.edge == *edge).collect(), _ => vec![] } };
    for sp in &m.supports {
        for b in on(&sp.at) {
            let (p, q) = (ms.nodes[b.n[0] as usize], ms.nodes[b.n[2] as usize]);
            let axis = if (q[0] - p[0]).abs() > (q[1] - p[1]).abs() { 2 } else { 1 };
            for &n in &b.n {
                let _ = match sp.kind {
                    SupportKind::Fixed | SupportKind::Pinned => writeln!(s, "{}, 1, 2", n + 1),
                    _ => writeln!(s, "{}, {axis}, {axis}", n + 1),
                };
            }
        }
    }
    let mut face_of: HashMap<(u32, u32), (usize, usize)> = HashMap::new();
    for (e, t) in tris.iter().enumerate() {
        for f in 0..3 {
            let (a, b) = (t[f], t[(f + 1) % 3]);
            face_of.insert((a.min(b), a.max(b)), (e + 1, f + 1));
        }
    }
    let mut cl: HashMap<u32, [f64; 2]> = HashMap::new();
    s += "*DLOAD\n";
    for l in &m.loads {
        let edges = on(&l.at);
        match l.kind {
            LoadKind::Pressure { p } => {
                for b in edges {
                    let (e, f) = face_of[&(b.n[0].min(b.n[2]), b.n[0].max(b.n[2]))];
                    let _ = writeln!(s, "{e}, P{f}, {p:.12e}");
                }
            }
            LoadKind::Traction { fx, fy, total: true, .. } => {
                // A uniform load on a 3-node edge: 1/6, 2/3, 1/6 of its share at the end, middle, end.
                let len = |b: &crate::mesh::BEdge| { let (p, q) = (ms.nodes[b.n[0] as usize], ms.nodes[b.n[2] as usize]); (q[0] - p[0]).hypot(q[1] - p[1]) };
                let all: f64 = edges.iter().map(|b| len(b)).sum();
                for b in &edges {
                    let sh = len(b) / all;
                    for (k, w) in [(0, 1.0 / 6.0), (1, 2.0 / 3.0), (2, 1.0 / 6.0)] {
                        let c = cl.entry(b.n[k]).or_default();
                        c[0] += fx * sh * w;
                        c[1] += fy * sh * w;
                    }
                }
            }
            _ => panic!("load kind not written for CalculiX"),
        }
    }
    if !cl.is_empty() {
        s += "*CLOAD\n";
        let mut keys: Vec<_> = cl.keys().copied().collect();
        keys.sort();
        for n in keys {
            for (k, v) in cl[&n].iter().enumerate() {
                if *v != 0.0 {
                    let _ = writeln!(s, "{}, {}, {v:.12e}", n + 1, k + 1);
                }
            }
        }
    }
    s += "*NODE PRINT, NSET=NALL\nU\n*END STEP\n";
    s
}

fn plane_static(dir: &Path, name: &str, case: &str, m: &Model, rows: &mut Vec<Row>) {
    let r = crate::plane::solve(m).expect("solve");
    let t = table(&ccx(dir, name, &inp2(m, &r)), "displacements");
    let ours: Vec<[f64; 3]> = r.disp.iter().map(|d| [d[0], d[1], 0.0]).collect();
    let (big, bigt, diff) = compare(&ours, &t);
    rows.push(Row { case: case.into(), what: format!("Largest movement ({} 6-node triangles, {} nodes)", r.mesh.tris.len(), r.mesh.nodes.len()), ours: big, theirs: bigt, diff, unit: "m" });
}

#[test]
#[ignore = "needs CalculiX (ccx) on the PATH"]
fn side_by_side_with_calculix() {
    let dir = std::env::temp_dir().join(format!("dm-ccx-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut rows = vec![];
    // 1. A cantilever 1 × 0.1 × 0.1 m, fixed at x = 0, 1 MPa on its top face: bending with shear.
    for order in [2u8, 1] {
        let mut d = solid_model(grid([20, 2, 2], order, |q| [q[0], 0.1 * q[1], 0.1 * q[2]]).unwrap());
        let root = face(&d, &|q| q[0].abs() < 1e-9);
        let top = face(&d, &|q| (q[1] - 0.1).abs() < 1e-9);
        add(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
        add(&mut d, Item::Load(Load { case: 0, id: 0, at: top, kind: LoadKind::Pressure { p: 1e6 } }));
        solid_static(&dir, &format!("cant{order}"), "Cantilever 1 × 0.1 × 0.1 m, fixed at one end, 1 MPa on its top", &d, &mut rows);
    }
    // 2. A quarter of a thick cylinder (a = 0.1, b = 0.2 m, 0.05 m long, plane strain by symmetry
    //    on both ends), 100 MPa inside: curved faces, a mesh mapped from a cube.
    {
        let (a, b) = (0.1, 0.2);
        let ms = grid([6, 8, 2], 2, |q| { let r = a + (b - a) * q[0]; let t = std::f64::consts::FRAC_PI_2 * q[1]; [r * t.cos(), 0.05 * q[2], r * t.sin()] }).unwrap();
        let mut d = solid_model(ms);
        for f in [face(&d, &|q| q[2].abs() < 1e-9), face(&d, &|q| q[0].abs() < 1e-9), face(&d, &|q| q[1].abs() < 1e-9), face(&d, &|q| (q[1] - 0.05).abs() < 1e-9)] {
            add(&mut d, Item::Support(Support { id: 0, at: f, kind: SupportKind::Symmetry }));
        }
        let inner = face(&d, &|q| (q[0].hypot(q[2]) - a).abs() < 1e-6);
        add(&mut d, Item::Load(Load { case: 0, id: 0, at: inner, kind: LoadKind::Pressure { p: 100e6 } }));
        solid_static(&dir, "cyl", "Quarter thick cylinder a = 0.1, b = 0.2 m, 100 MPa inside, plane strain", &d, &mut rows);
    }
    // 3. The cantilever's natural frequencies, free at the far end (consistent mass both sides).
    {
        let mut d = solid_model(grid([20, 2, 2], 2, |q| [q[0], 0.1 * q[1], 0.1 * q[2]]).unwrap());
        let root = face(&d, &|q| q[0].abs() < 1e-9);
        add(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
        let ours = crate::solids::tet::modes(&d.m, 4).expect("modes");
        let theirs = frequencies(&ccx(&dir, "freq", &inp3(&d.m, d.m.volume.as_ref().unwrap(), 4)));
        for (i, (o, t)) in ours.modes.iter().zip(&theirs).enumerate() {
            rows.push(Row { case: "Cantilever 1 × 0.1 × 0.1 m, 10-node tetrahedra, steel".into(), what: format!("Natural frequency {}", i + 1), ours: o.f, theirs: *t, diff: (o.f - t).abs() / t, unit: "Hz" });
        }
    }
    // 4. The L-bracket example (plane stress) and 5. the pressure vessel (axisymmetric), on Datum
    //    Mesh's own meshes.
    plane_static(&dir, "bracket", "L-bracket example, plane stress, 1.5 kN on its free end", &crate::examples::get("bracket").unwrap(), &mut rows);
    // The same bracket in plane strain: CalculiX expands plane elements into a slice of 3D ones, which
    // is exact for plane strain; in plane stress its clamped edge also stops the slice thinning there.
    let mut strain = crate::examples::get("bracket").unwrap();
    strain.analysis = Analysis::Strain;
    plane_static(&dir, "bracket2", "L-bracket example, plane strain, 1.5 kN on its free end", &strain, &mut rows);
    plane_static(&dir, "vessel", "Pressure vessel example, axisymmetric, 2 MPa inside", &crate::examples::get("vessel").unwrap(), &mut rows);

    let ver = std::process::Command::new("ccx").arg("-v").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let mut md = format!("# Datum Mesh side by side with CalculiX\n\nThe same mesh, material, supports and loads solved by Datum Mesh {} and by CalculiX ({}), an open solver run as a separate program for this check only. The CalculiX input is written from the mesh: pressures as CalculiX face loads, an edge force split 1/6, 2/3, 1/6 on each quadratic edge, so Datum Mesh's own load vectors are checked too. \"Difference\" is the largest difference of the movement at any node over the largest movement (for frequencies, the relative difference). Written by `cargo test -p datum-core --lib ccx -- --ignored` (`crates/core/src/ccx.rs`). SI units.\n\n| Case | Quantity | Datum Mesh | CalculiX | Difference |\n| --- | --- | --- | --- | --- |\n", env!("CARGO_PKG_VERSION"), ver.lines().last().unwrap_or("ccx"));
    for r in &rows {
        let _ = writeln!(md, "| {} | {} | {:.6e} {} | {:.6e} {} | {:.1e} |", r.case, r.what, r.ours, r.unit, r.theirs, r.unit, r.diff);
    }
    md += "\nThe plane-stress L-bracket differs by 0.7 %: CalculiX solves a plane part as a slice of 3D elements as thick as the part, so along the clamped edge the slice cannot thin as plane stress lets it, and it is a little stiffer there. The same bracket in plane strain, where that slice is exact, agrees to the digits shown.\n\nNot compared here: stresses (CalculiX prints them at its integration points, Datum Mesh at the nodes, smoothed), plasticity, contact, large movement and dynamics.\n";
    md += &rate_table();
    let hrows = hex_rows(&dir);
    md += "\n## Hexahedra (0.11.2)\n\nThe same comparison on hexahedral meshes: Datum Mesh's 8-node brick with full integration against CalculiX's C3D8, its 8-node brick with incompatible modes (the default) against C3D8I, and its 20-node brick against C3D20 (both 3 × 3 × 3 Gauss points). The distorted cantilever has every inner node moved off the grid, so no element is a parallelepiped.\n\n| Case | Quantity | Datum Mesh | CalculiX | Difference |\n| --- | --- | --- | --- | --- |\n";
    for r in &hrows {
        let _ = writeln!(md, "| {} | {} | {:.6e} {} | {:.6e} {} | {:.1e} |", r.case, r.what, r.ours, r.unit, r.theirs, r.unit, r.diff);
    }
    md += HEX_NOTE;
    println!("{md}");
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/verification/calculix.md"), &md).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    for r in rows.iter().filter(|r| !r.case.contains("plane stress")) {
        assert!(r.diff < 1e-3, "{}: {} differs by {:.2} %", r.case, r.what, r.diff * 100.0);
    }
    // The incompatible-mode bricks: movements on regular meshes only, and no frequencies (below).
    for r in hrows.iter().filter(|r| !r.what.contains("C3D8I") || (!r.case.contains("distorted") && !r.what.contains("frequency"))) {
        assert!(r.diff < 1e-3, "{}: {} differs by {:.2} %", r.case, r.what, r.diff * 100.0);
    }
}

/// What the hexahedra's comparison shows, under its table (0.11.2).
const HEX_NOTE: &str = "\nOn the regular meshes the full-integration and 20-node bricks agree with CalculiX's to rounding, movements and frequencies; the incompatible-mode bricks agree too, since on parallelepipeds every form of the nine modes is the same element. On the distorted mesh the incompatible-mode bricks are compared but not required to agree: the modes can be corrected for distortion in more than one published way (Datum Mesh uses Taylor, Beresford and Wilson's, which passes the patch test on any shape, benchmark 48), and the table says how far apart the two forms are there.\n\nThe incompatible-mode bricks' natural frequencies differ from C3D8I's by 0.02 to 0.3 %, some above and some below, although their stiffness agrees to rounding (the static rows). Datum Mesh condenses the nine modes out of the stiffness and gives them no mass: its mass is the 8-node brick's own, which with full integration gives C3D8's frequencies to rounding. How CalculiX's C3D8I enters a frequency solve is not known here, so this difference is recorded, not resolved; Datum Mesh's frequencies are checked against the exact axial frequencies of a bar in benchmark 48.\n";

/// 0.11.2: hexahedral meshes against CalculiX: a cantilever regular and distorted in each of the
/// three bricks, a thick cylinder in 20-node bricks with curved faces, and frequencies.
fn hex_rows(dir: &Path) -> Vec<Row> {
    use crate::solids::tet::hex_grid;
    let mut rows = vec![];
    // Every inner node moved off the grid by a smooth field (no element a parallelepiped).
    let wavy = |q: [f64; 3]| {
        let (s, t, w) = (q[0], q[1], q[2]);
        let b = |v: f64| v * (1.0 - v);
        [s + 0.15 * b(t) * b(w) * (6.0 * std::f64::consts::PI * s).sin() / 6.0, 0.1 * (t + 0.6 * b(t) * (s - 0.5) * (1.0 - 2.0 * w)), 0.1 * (w + 0.6 * b(w) * b(s) * (1.0 - 2.0 * t))]
    };
    for distorted in [false, true] {
        for (order, full, name) in [(1u8, true, "8-node bricks, full integration (C3D8)"), (1, false, "8-node bricks, incompatible modes (C3D8I)"), (2, false, "20-node bricks (C3D20)")] {
            let mut ms = if distorted { hex_grid([20, 2, 2], order, wavy) } else { hex_grid([20, 2, 2], order, |q| [q[0], 0.1 * q[1], 0.1 * q[2]]) }.unwrap();
            ms.full = full;
            let mut d = solid_model(ms);
            let root = face(&d, &|q| q[0].abs() < 1e-9);
            let top = face(&d, &|q| (q[1] - 0.1).abs() < 1e-9);
            add(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
            add(&mut d, Item::Load(Load { case: 0, id: 0, at: top, kind: LoadKind::Pressure { p: 1e6 } }));
            let case = format!("Cantilever 1 × 0.1 × 0.1 m{}, fixed at one end, 1 MPa on its top", if distorted { ", distorted mesh" } else { "" });
            let n0 = rows.len();
            solid_static(dir, &format!("hx{}{}{}", order, full as u8, distorted as u8), &case, &d, &mut rows);
            rows[n0].what = format!("{} — {name}", rows[n0].what);
        }
    }
    // The thick cylinder in 20-node bricks, mid-edge nodes on the arcs.
    {
        let (a, b) = (0.1, 0.2);
        let ms = hex_grid([4, 8, 1], 2, |q| { let r = a + (b - a) * q[0]; let t = std::f64::consts::FRAC_PI_2 * q[1]; [r * t.cos(), 0.05 * q[2], r * t.sin()] }).unwrap();
        let mut d = solid_model(ms);
        for f in [face(&d, &|q| q[2].abs() < 1e-9), face(&d, &|q| q[0].abs() < 1e-9), face(&d, &|q| q[1].abs() < 1e-9), face(&d, &|q| (q[1] - 0.05).abs() < 1e-9)] {
            add(&mut d, Item::Support(Support { id: 0, at: f, kind: SupportKind::Symmetry }));
        }
        let inner = face(&d, &|q| (q[0].hypot(q[2]) - a).abs() < 1e-6);
        add(&mut d, Item::Load(Load { case: 0, id: 0, at: inner, kind: LoadKind::Pressure { p: 100e6 } }));
        solid_static(dir, "hcyl", "Quarter thick cylinder a = 0.1, b = 0.2 m, 100 MPa inside, plane strain (C3D20)", &d, &mut rows);
    }
    // Frequencies of the regular cantilever, each brick.
    for (order, full, name) in [(1u8, true, "8-node bricks, full integration (C3D8)"), (1u8, false, "8-node bricks, incompatible modes (C3D8I)"), (2, false, "20-node bricks (C3D20)")] {
        let mut ms = hex_grid([20, 2, 2], order, |q| [q[0], 0.1 * q[1], 0.1 * q[2]]).unwrap();
        ms.full = full;
        let mut d = solid_model(ms);
        let root = face(&d, &|q| q[0].abs() < 1e-9);
        add(&mut d, Item::Support(Support { id: 0, at: root, kind: SupportKind::Fixed }));
        let ours = crate::solids::tet::modes(&d.m, 4).expect("modes");
        let theirs = frequencies(&ccx(dir, &format!("hf{order}{}", full as u8), &inp3(&d.m, d.m.volume.as_ref().unwrap(), 4)));
        for (i, (o, t)) in ours.modes.iter().zip(&theirs).enumerate() {
            rows.push(Row { case: "Cantilever 1 × 0.1 × 0.1 m, steel, fixed at one end".into(), what: format!("Natural frequency {} — {name}", i + 1), ours: o.f, theirs: *t, diff: (o.f - t).abs() / t, unit: "Hz" });
        }
    }
    rows
}

/// 0.10.26: the thick cylinder on finer meshes, Datum Mesh and CalculiX each against Lamé: the
/// largest error of the radial movement over the bore's, and the order it falls at, as a table.
fn rate_table() -> String {
    let mut md = String::from("\n## Convergence on a smooth problem\n\nThe quarter thick cylinder (a = 0.1, b = 0.2 m, plane strain, 100 MPa inside) on meshes 2, 4, 8 (and 16) elements through the wall, each program's largest error of the radial movement against Lamé's answer, over the bore's movement, and the order it falls at between meshes.\n\n| Elements | Through the wall | Datum Mesh error | CalculiX error | Datum Mesh order | CalculiX order |\n| --- | --- | --- | --- | --- | --- |\n");
    let (a, b, p) = (0.1, 0.2, 100e6);
    for order in [1u8, 2] {
        let mut prev = None;
        for n in [2usize, 4, 8, 16] {
            if order == 2 && n == 16 { break; }
            let ms = grid([n, 2 * n, 1], order, |q| { let r = a + (b - a) * q[0]; let t = std::f64::consts::FRAC_PI_2 * q[1]; [r * t.cos(), 0.02 * q[2], r * t.sin()] }).unwrap();
            let mut d = solid_model(ms);
            d.m.materials[0].rho = 0.0;
            for f in [face(&d, &|q| q[2].abs() < 1e-9), face(&d, &|q| q[0].abs() < 1e-9), face(&d, &|q| q[1].abs() < 1e-9), face(&d, &|q| (q[1] - 0.02).abs() < 1e-9)] {
                add(&mut d, Item::Support(Support { id: 0, at: f, kind: SupportKind::Symmetry }));
            }
            let inner = face(&d, &|q| (q[0].hypot(q[2]) - a).abs() < 1e-6);
            add(&mut d, Item::Load(Load { case: 0, id: 0, at: inner, kind: LoadKind::Pressure { p } }));
            let r = crate::solids::tet::solve(&d.m).unwrap();
            let dir = std::env::temp_dir().join(format!("dm-rate-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let t = table(&ccx(&dir, &format!("r{order}{n}"), &inp3(&d.m, d.m.volume.as_ref().unwrap(), 0)), "displacements");
            let (e, nu) = (200e9, 0.3);
            let exact = |rr: f64| (1.0 + nu) / e * p * a * a / (b * b - a * a) * ((1.0 - 2.0 * nu) * rr + b * b / rr);
            // the largest error of the radial movement over every node, over the bore's movement
            let mut err = 0.0f64;
            for (q, u) in r.volume.nodes.iter().zip(&r.volume.disp) {
                let rr = q[0].hypot(q[2]);
                let ur = (u[0] * q[0] + u[2] * q[2]) / rr;
                err = err.max((ur - exact(rr)).abs());
            }
            err /= exact(a);
            let mut errc = 0.0f64;
            for (i, q) in r.volume.nodes.iter().enumerate() {
                let rr = q[0].hypot(q[2]);
                let u = &t[&(i + 1)];
                errc = errc.max(((u[0] * q[0] + u[2] * q[2]) / rr - exact(rr)).abs());
            }
            errc /= exact(a);
            let rate = prev.map(|(e0, c0): (f64, f64)| ((e0 / err).log2(), (c0 / errc).log2()));
            let _ = writeln!(md, "| {}-node | {n} | {err:.3e} | {errc:.3e} | {} | {} |", if order == 2 { 10 } else { 4 }, rate.map_or("".into(), |x| format!("{:.2}", x.0)), rate.map_or("".into(), |x| format!("{:.2}", x.1)));
            prev = Some((err, errc));
        }
    }
    md
}
