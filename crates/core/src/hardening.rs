//! The family hardening standard (FAMILY §11): failed edits change nothing; random models and
//! edits never panic and keep their invariants; damaged files open as far as possible or give a
//! clear error; and a speed gate on a large model.

#[cfg(test)]
mod tests {
    use crate::doc::{Doc, Item, Op, Settings};
    use crate::examples;
    use crate::sketch::{How, Make};
    use crate::model::{self, Analysis, Dir, Geom, Load, LoadKind, MemberKind, Model, Node, Shape, Support, SupportKind, Target};

    /// A small deterministic generator (no extra crate).
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n.max(1) as u64) as usize
        }
        fn f(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * (self.next() % 1_000_000) as f64 / 1e6
        }
        fn id(&mut self, m: &Model) -> u32 {
            // Mostly real ids, sometimes ones that do not exist.
            if self.below(8) == 0 {
                return self.below(1000) as u32;
            }
            let all: Vec<u32> = m.nodes.iter().map(|x| x.id).chain(m.members.iter().map(|x| x.id)).chain(m.shapes.iter().map(|x| x.id)).chain(m.supports.iter().map(|x| x.id)).chain(m.loads.iter().map(|x| x.id)).collect();
            if all.is_empty() { 1 } else { all[self.below(all.len())] }
        }
    }

    fn random_op(r: &mut Rng, m: &Model) -> Op {
        let p = |r: &mut Rng| [(r.f(-5.0, 5.0) * 2.0).round() / 2.0, (r.f(-5.0, 5.0) * 2.0).round() / 2.0];
        let target = |r: &mut Rng, m: &Model| match r.below(5) {
            0 => Target::Node { id: r.id(m) },
            1 => Target::Member { id: r.id(m) },
            2 => Target::Edge { shape: r.id(m), edge: r.below(5) as u32 },
            3 => Target::Point { x: r.f(-5.0, 5.0), y: r.f(-5.0, 5.0) },
            _ => Target::Body,
        };
        let shape = |r: &mut Rng, m: &Model| if m.shapes.is_empty() || r.below(8) == 0 { r.id(m) } else { m.shapes[r.below(m.shapes.len())].id };
        match r.below(18) {
            16 => Op::Add { item: Item::Case(crate::model::Case { id: 0, name: if r.below(4) == 0 { " ".into() } else { "Dead".into() }, ..Default::default() }) },
            17 => {
                let parts = (0..r.below(3)).map(|_| crate::model::Factor { case: if m.cases.is_empty() || r.below(5) == 0 { r.below(500) as u32 } else { m.cases[r.below(m.cases.len())].id }, f: r.f(-1.0, 2.0) }).collect();
                Op::Add { item: Item::Combo(crate::model::Combo { id: 0, name: "ULS".into(), parts, auto: false }) }
            }
            12 => {
                let (s, cs) = (shape(r, m), (0..r.below(4)).map(|_| r.below(7) as u32).collect());
                if r.below(2) == 0 { Op::Fillet { shape: s, corners: cs, r: r.f(-0.1, 1.0) } } else { Op::Chamfer { shape: s, corners: cs, d: r.f(-0.1, 1.0) } }
            }
            13 => Op::Combine { a: shape(r, m), b: shape(r, m), how: [How::Union, How::Subtract, How::Intersect][r.below(3)] },
            14 => match r.below(3) {
                0 => Op::Offset { shape: shape(r, m), d: r.f(-1.0, 1.0) },
                1 => Op::Pattern { ids: vec![shape(r, m)], times: r.below(4) as u32, step: [r.f(-2.0, 2.0), 0.0], turn: r.f(-1.0, 1.0), about: p(r) },
                _ => Op::Make { make: [Make::Slot { a: p(r), b: p(r), w: r.f(-0.2, 1.0) }, Make::Rounded { a: p(r), b: p(r), r: r.f(-0.2, 1.0) }, Make::Polygon { c: p(r), r: r.f(-0.2, 2.0), n: r.below(9) as u32, turn: 0.3 }][r.below(3)].clone(), hole: r.below(2) == 0, material: None, part: 0 },
            },
            0..=2 => Op::AddMember { from: p(r), to: p(r), kind: if r.below(2) == 0 { MemberKind::Beam } else { MemberKind::Truss }, section: None, material: None, z: [0.0; 2] },
            3 => Op::Add { item: Item::Node(Node { id: 0, x: p(r)[0], y: p(r)[1], z: 0.0 }) },
            4 => {
                let c = p(r);
                let g = match r.below(3) {
                    0 => Geom::Circle { c, r: r.f(-0.5, 2.0) },
                    1 => Geom::rect(c[0], c[1], c[0] + r.f(-2.0, 2.0), c[1] + r.f(-2.0, 2.0)),
                    _ => {
                        let n = 3 + r.below(5);
                        Geom::Poly { pts: (0..n).map(|_| p(r)).collect(), bulge: (0..n).map(|_| if r.below(3) == 0 { r.f(-1.2, 1.2) } else { 0.0 }).collect() }
                    }
                };
                Op::Add { item: Item::Shape(Shape { material: 1, hole: r.below(3) == 0, geom: g, ..Shape::default() }) }
            }
            5 => Op::Add { item: Item::Support(Support { id: 0, at: target(r, m), kind: [SupportKind::Fixed, SupportKind::Pinned, SupportKind::RollerX, SupportKind::Roller, SupportKind::Spring { kx: r.f(-1.0, 1e6), ky: 0.0, kr: 0.0, kz: 0.0, krx: 0.0, kry: 0.0 }, SupportKind::Temperature { t: 300.0 }][r.below(6)].clone() }) },
            6 => Op::Add { item: Item::Load(Load { case: 0, id: 0, at: target(r, m), kind: [LoadKind::Force { fx: 1.0, fy: -2.0, fz: 0.0 }, LoadKind::Moment { m: 3.0, mx: 0.0, my: 0.0 }, LoadKind::Dist { w1: 1.0, w2: 2.0, dir: Dir::Local }, LoadKind::Pressure { p: 1e5 }, LoadKind::Gravity { gx: 0.0, gy: -9.81, gz: 0.0 }, LoadKind::Convection { h: r.f(-5.0, 50.0), t_inf: 290.0 }][r.below(6)].clone() }) },
            7 => Op::Move { ids: vec![r.id(m), r.id(m)], dx: r.f(-1.0, 1.0).round(), dy: 0.5, dz: 0.0 },
            8 => Op::Delete { ids: vec![r.id(m)] },
            9 => match r.below(6) {
                0 => Op::Delete { ids: vec![r.id(m)] },
                1 => Op::JoinCrossings { ids: m.members.iter().map(|b| b.id).collect() },
                // 0.10.3: the member edits, with silly values now and then.
                2 => Op::SplitMember { ids: vec![r.id(m)], at: vec![r.f(-0.2, 1.2), r.f(0.0, 1.0)] },
                3 => Op::ReverseMember { ids: vec![r.id(m), r.id(m)] },
                4 => if r.below(2) == 0 { Op::MergeMembers { ids: vec![r.id(m), r.id(m)] } } else { Op::CombosByRule { rule: crate::model::ComboRule { g_unfav: r.f(-0.5, 2.0), g_fav: 1.0, q: r.f(0.0, 2.0), strength: r.below(2) == 0, strength_fav: r.below(2) == 0, service: r.below(2) == 0, long_term: r.below(2) == 0 } } },
                _ => Op::MergeNodes { ids: vec![], tol: r.f(-0.1, 0.6) },
            },
            10 => {
                let mut n = m.nodes.first().cloned().unwrap_or(Node { id: 1, x: 0.0, y: 0.0, z: 0.0 });
                n.x = if r.below(4) == 0 { f64::NAN } else { r.f(-3.0, 3.0) };
                Op::Set { item: Item::Node(n) }
            }
            _ => Op::SetSettings { s: Settings { analysis: [Analysis::Frame, Analysis::Stress, Analysis::Heat][r.below(3)], units: if r.below(5) == 0 { "x".into() } else { "US".into() }, grid: r.f(-0.1, 1.0), thickness: 0.01, mesh: m.mesh.clone(), t_ref: if r.below(4) == 0 { Some(r.f(250.0, 400.0)) } else { None }, revolve: if r.below(4) == 0 { Some(r.f(-1.0, 7.0)) } else { None }, rigid_floors: None, shear: if r.below(2) == 0 { Some(r.below(2) == 0) } else { None }, study: if r.below(6) == 0 { Some("tr\u{1F600}uss ".repeat(r.below(8))) } else { None }, material: if r.below(5) == 0 { Some(r.below(20) as u32) } else { None } } },
        }
    }

    #[test]
    fn the_engine_is_ours_by_name() {
        // 0.10.15 (the user): the geometry engine in geometry/ is adapted from open-source code
        // and renamed for Datum Mesh. Its origin is credited only in the licence and notice files,
        // which the licences require; no other file in the repository names the projects it came
        // from (the names are built from pieces here so this file does not name them either).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let old: Vec<String> = [["solid", "craft"], ["field", "craft"], ["solid", "core"], ["tangency", "-labs"], ["tangency", "labs"], ["bher", "bruck"]]
            .iter()
            .map(|p| p.concat())
            .collect();
        let credit = |name: &str| name.starts_with("LICENSE") || name.starts_with("NOTICE") || name.starts_with("ATTRIBUTION") || name == "THIRD-PARTY-LICENSES.txt";
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if p.is_dir() {
                    // Build output, third-party code, the credits folder and installed packages.
                    if !(name.starts_with("target") || name.starts_with('.') || ["vendor", "attribution", "node_modules", "dist", "gen", "gmsh", "shots"].contains(&name.as_str()) || p.ends_with("src-tauri/cli")) {
                        walk(&p, out);
                    }
                } else {
                    out.push(p);
                }
            }
        }
        let mut files = vec![];
        walk(&root, &mut files);
        assert!(files.len() > 2000, "{}", files.len());
        let mut found = vec![];
        for f in &files {
            let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if credit(&name) || name.ends_with(".lock") {
                continue;
            }
            let lower = name.to_lowercase();
            if old.iter().any(|o| lower.contains(o.as_str())) {
                found.push(format!("{} (its name)", f.display()));
            }
            let Ok(text) = std::fs::read_to_string(f) else { continue };
            let text = text.to_lowercase();
            if let Some(o) = old.iter().find(|o| text.contains(o.as_str())) {
                found.push(format!("{} names “{o}”", f.display()));
            }
        }
        assert!(found.is_empty(), "the old names outside the credit files:\n{}", found.join("\n"));
    }

    #[test]
    fn public_words_name_no_commercial_product() {
        // FAMILY §13: the repository is public, so everything people read in it (README, change
        // log, notices, the site, the docs, the notes for Claude, the window's text and the
        // engine's messages and comments) never names, compares with or says it copies a
        // commercial product (0.5.5: an import named a commercial program for .inp). The names are in
        // tools/commercial-names.txt, shared with the window checks; whole words, any case.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let names: Vec<String> = include_str!("../../../tools/commercial-names.txt").lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
        assert!(names.len() > 30 && names.iter().all(|n| !n.contains(char::is_uppercase)));
        let mut files = vec![];
        for f in ["README.md", "CHANGELOG.md", "NOTICE", "CLAUDE.md", "docs/site.json", "ui/index.html"] {
            files.push(root.join(f));
        }
        fn walk(dir: &std::path::Path, ext: &[&str], out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, ext, out);
                } else if p.extension().is_some_and(|x| ext.iter().any(|y| x == *y)) {
                    out.push(p);
                }
            }
        }
        walk(&root.join("docs"), &["md", "json"], &mut files);
        walk(&root.join("ui/src"), &["ts", "tsx", "css"], &mut files);
        walk(&root.join("crates/core/src"), &["rs"], &mut files);
        walk(&root.join("crates/core/examples"), &["rs"], &mut files);
        walk(&root.join("src-tauri/src"), &["rs"], &mut files);
        assert!(files.len() > 60, "{}", files.len());
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap_or_default().to_lowercase();
            for n in &names {
                for (at, _) in text.match_indices(n.as_str()) {
                    let (before, after) = (text[..at].chars().next_back(), text[at + n.len()..].chars().next());
                    assert!(word(before) || word(after), "{} names “{n}” (FAMILY §13)", f.display());
                }
            }
        }
    }

    #[test]
    fn damaged_mesh_files_never_crash_the_readers() {
        // 0.5.5: meshes come from other programs; damaged ones are refused with a reason.
        let msh = "$MeshFormat\n2.2 0 8\n$EndMeshFormat\n$Nodes\n4\n1 0 0 0\n2 1 0 0\n3 0 1 0\n4 0 0 1\n$EndNodes\n$Elements\n1\n1 4 2 1 1 1 2 3 4\n$EndElements\n";
        let inp = "*NODE\n1, 0, 0, 0\n2, 1, 0, 0\n3, 0, 1, 0\n4, 0, 0, 1\n*ELEMENT, TYPE=C3D4, ELSET=A\n1, 1, 2, 3, 4\n*SURFACE, NAME=S\nA, S1\n*NSET, NSET=N, GENERATE\n1, 4, 1\n";
        assert!(crate::solids::tet::read_msh(msh, 1.0).is_ok() && crate::solids::tet::read_inp(inp, 1.0).is_ok());
        let mut r = Rng(5);
        for text in [msh, inp] {
            for _ in 0..3000 {
                let mut b: Vec<u8> = text.bytes().collect();
                for _ in 0..r.below(5) + 1 {
                    let k = r.below(b.len());
                    match r.below(3) {
                        0 => b[k] = b"09- \n,$*.e"[r.below(10)],
                        1 => { b.remove(k); }
                        _ => b.insert(k, b"17\n "[r.below(4)]),
                    }
                }
                let t = String::from_utf8_lossy(&b);
                for m in [crate::solids::tet::read_msh(&t, 1.0), crate::solids::tet::read_inp(&t, 1.0)].into_iter().flatten() {
                    assert!(m.tets.iter().all(|e| e.iter().all(|&i| (i as usize) < m.nodes.len())));
                }
            }
        }
    }

    #[test]
    fn damaged_hexahedral_mesh_files_never_crash_the_readers() {
        // 0.11.2: hexahedra from other programs; truncated, damaged or inverted ones are refused
        // with a reason, and every mesh accepted is whole, with a positive Jacobian everywhere.
        use crate::solids::{hex, tet};
        let msh = "$MeshFormat\n2.2 0 8\n$EndMeshFormat\n$Nodes\n8\n1 0 0 0\n2 1 0 0\n3 1 1 0\n4 0 1 0\n5 0 0 1\n6 1 0 1\n7 1 1 1\n8 0 1 1\n$EndNodes\n$Elements\n2\n1 5 2 1 1 1 2 3 4 5 6 7 8\n2 3 2 7 1 1 4 3 2\n$EndElements\n";
        let g = tet::hex_grid([2, 1, 1], 2, |q| q).unwrap();
        let mut inp = String::from("*NODE\n");
        for (i, p) in g.nodes.iter().enumerate() {
            inp += &format!("{}, {}, {}, {}\n", i + 1, p[0], p[1], p[2]);
        }
        inp += "*ELEMENT, TYPE=C3D20, ELSET=A\n";
        for (e, el) in g.tets.iter().enumerate() {
            let ids: Vec<String> = el.iter().map(|n| (n + 1).to_string()).collect();
            inp += &format!("{}, {}\n{}\n", e + 1, ids[..15].join(", "), ids[15..].join(", "));
        }
        inp += "*SURFACE, NAME=S\nA, S3\n*NSET, NSET=N, GENERATE\n1, 4, 1\n";
        let a = tet::read_msh(msh, 1.0).unwrap();
        assert!(a.hex && a.order == 1 && a.faces.iter().any(|f| f.name == "Surface 7"));
        let b = tet::read_inp(&inp, 1.0).unwrap();
        assert!(b.hex && b.order == 2 && b.faces.iter().any(|f| f.name == "S"));
        // Folded: a corner pulled through the opposite face; refused, not solved.
        let folded = msh.replace("7 1 1 1", "7 -0.5 -0.5 -0.5");
        assert!(tet::read_msh(&folded, 1.0).unwrap_err().contains("inside out"));
        // Truncated anywhere: an error or a smaller whole mesh, never a panic.
        for cut in (0..inp.len()).step_by(7) {
            if let Ok(m) = tet::read_inp(&inp[..cut], 1.0) {
                assert!(m.tets.iter().all(|e| e.len() == m.per()));
            }
        }
        let mut r = Rng(17);
        for text in [msh.to_string(), inp.clone()] {
            for _ in 0..3000 {
                let mut b: Vec<u8> = text.bytes().collect();
                for _ in 0..r.below(5) + 1 {
                    let k = r.below(b.len());
                    match r.below(3) {
                        0 => b[k] = b"09- \n,$*.e"[r.below(10)],
                        1 => { b.remove(k); }
                        _ => b.insert(k, b"17\n "[r.below(4)]),
                    }
                }
                let t = String::from_utf8_lossy(&b);
                for m in [tet::read_msh(&t, 1.0), tet::read_inp(&t, 1.0)].into_iter().flatten() {
                    assert!(m.tets.iter().all(|e| e.len() == m.per() && e.iter().all(|&i| (i as usize) < m.nodes.len())));
                    if m.hex {
                        assert!(m.tets.iter().all(|e| hex::worst_jacobian(&e.iter().map(|&q| m.nodes[q as usize]).collect::<Vec<_>>()) > 0.0));
                    }
                }
            }
        }
    }

    #[test]
    fn datum_link_files_never_crash_the_reader() {
        // 0.5.4: packets come from other programs; random and damaged ones are refused, never panic.
        let good = r#"{"datum_link":1,"from":{"app":"atlas"},"to":"mesh","kind":"material","data":{"name":"Steel","e":2e11,"nu":0.3,"rho":7850,"fy":3.55e8}}"#;
        let mut r = Rng(11);
        for _ in 0..3000 {
            let mut b: Vec<u8> = good.bytes().collect();
            for _ in 0..r.below(6) + 1 {
                let k = r.below(b.len());
                b[k] = [b'0', b'-', b'"', b'{', b'}', b'e', b'9', b'.', b',', 0xFF][r.below(10)];
            }
            if let Ok((_, crate::link::Incoming::Material(m))) = crate::link::read(&String::from_utf8_lossy(&b)) {
                assert!(m.e > 0.0 && m.nu > -1.0 && m.nu < 0.5 && m.rho >= 0.0 && m.fy >= 0.0);
            }
        }
    }

    #[test]
    fn failed_edits_change_nothing() {
        let mut d = Doc::new(examples::get("portal").unwrap());
        let before = d.m.clone();
        let n = d.m.nodes[0].id;
        let bad = vec![
            Op::Add { item: Item::Node(Node { id: 0, x: 0.0, y: 0.0, z: 0.0 }) },
            Op::Add { item: Item::Node(Node { id: 0, x: f64::NAN, y: 0.0, z: 0.0 }) },
            Op::AddMember { from: [1.0, 1.0], to: [1.0, 1.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] },
            Op::AddMember { from: [0.0, 0.0], to: [0.0, 5.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] },
            Op::AddMember { from: [0.0, 0.0], to: [1.0, 5.0], kind: MemberKind::Beam, section: Some(999), material: None, z: [0.0; 2] },
            Op::Move { ids: vec![999], dx: 1.0, dy: 0.0, dz: 0.0 },
            Op::Move { ids: vec![n], dx: f64::INFINITY, dy: 0.0, dz: 0.0 },
            Op::Set { item: Item::Node(Node { id: 999, x: 0.0, y: 0.0, z: 0.0 }) },
            Op::Delete { ids: vec![1] },
            Op::Add { item: Item::Support(Support { id: 0, at: Target::Member { id: d.m.members[0].id }, kind: SupportKind::Fixed }) },
            Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Node { id: n }, kind: LoadKind::Pressure { p: 1.0 } }) },
            Op::Add { item: Item::Shape(Shape { material: 1, geom: Geom::Poly { pts: vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]], bulge: vec![0.0; 3] }, ..Shape::default() }) },
            Op::SetMeta { name: "  ".into(), notes: String::new() },
            // A batch that fails half way must undo its first half too.
            Op::Batch(vec![Op::AddMember { from: [20.0, 0.0], to: [21.0, 0.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }, Op::Delete { ids: vec![2] }]),
        ];
        for op in bad {
            let desc = format!("{op:?}");
            assert!(d.apply(op).is_err(), "should fail: {desc}");
            assert_eq!(d.m, before, "a failed edit changed the model: {desc}");
            assert!(!d.dirty && !d.can_undo());
        }
    }

    #[test]
    fn random_edits_never_panic_and_keep_the_model_valid() {
        for seed in 1..=40u64 {
            let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut d = Doc::new(Model::new(if seed % 2 == 0 { Analysis::Frame } else { Analysis::Stress }));
            for _ in 0..150 {
                let op = random_op(&mut r, &d.m);
                let before = d.m.clone();
                if d.apply(op).is_err() {
                    assert_eq!(d.m, before);
                }
                d.m.check().unwrap();
                if r.below(10) == 0 {
                    d.undo();
                    d.m.check().unwrap();
                }
                if r.below(15) == 0 {
                    d.redo();
                }
            }
            // And whatever we made saves and opens unchanged.
            let (back, warn) = model::from_json(&model::to_json(&d.m)).unwrap();
            assert_eq!(back, d.m, "seed {seed}");
            assert!(warn.is_empty(), "{warn:?}");
        }
    }

    #[test]
    fn damaged_files_open_as_far_as_possible_or_say_why() {
        let mut r = Rng(7);
        for ex in examples::list() {
            let text = model::to_json(&examples::get(ex.id).unwrap());
            let bytes = text.as_bytes();
            // Cut short at every few bytes: a clear error, never a panic.
            for cut in (0..bytes.len()).step_by(37) {
                let s = String::from_utf8_lossy(&bytes[..cut]);
                if let Ok((m, _)) = model::from_json(&s) {
                    m.check().unwrap();
                }
            }
            // Garbled bytes.
            for _ in 0..200 {
                let mut b = bytes.to_vec();
                for _ in 0..1 + r.below(4) {
                    let i = r.below(b.len());
                    b[i] = b"0123456789-.e,:{}[]\"aZ \n"[r.below(24)];
                }
                if let Ok((m, _)) = model::from_json(&String::from_utf8_lossy(&b)) {
                    m.check().unwrap();
                }
            }
        }
        // Hand-made damage: bad items are left out and named; the rest opens.
        let mut v: serde_json::Value = serde_json::from_str(&model::to_json(&examples::get("portal").unwrap())).unwrap();
        v["members"][0]["a"] = serde_json::json!(4242);
        v["nodes"][1] = serde_json::json!({"id": "x"});
        v["loads"][0]["kind"] = serde_json::json!({"kind": "warp", "x": 1});
        v["grid"] = serde_json::json!("big");
        v["materials"] = serde_json::json!([]);
        let (m, warn) = model::from_json(&v.to_string()).unwrap();
        m.check().unwrap();
        assert!(m.members.len() < 4 && !m.members.is_empty() && m.materials.len() == 1);
        assert!(warn.iter().any(|w| w.contains("grid")) && warn.iter().any(|w| w.contains("loads")) && warn.iter().any(|w| w.contains("nodes")), "{warn:?}");
        // Duplicate ids and a counter that is behind are repaired.
        let (m, _) = model::from_json(r#"{"nodes":[{"id":5,"x":0,"y":0},{"id":5,"x":1,"y":0}],"next":1}"#).unwrap();
        m.check().unwrap();
        assert_eq!(m.nodes.len(), 2);
        // Settings with values that cannot be read open with their defaults (0.1.1 review: a
        // negative counter or an unknown analysis refused the whole file).
        let (m, warn) = model::from_json(r#"{"analysis":"cfd","next":-4,"units":"SI","nodes":[{"id":3,"x":0,"y":0}],"thickness":-1,"grid":0}"#).unwrap_or_else(|e| panic!("{e}"));
        m.check().unwrap();
        assert_eq!(m.analysis, Analysis::Frame);
        assert!(m.next > 3 && m.nodes.len() == 1);
        assert!(warn.iter().any(|w| w.contains("analysis")) && warn.iter().any(|w| w.contains("next")), "{warn:?}");
        // A file from a newer version says so.
        assert!(model::from_json(r#"{"format": 7}"#).unwrap_err().contains("newer"));
    }

    #[test]
    fn a_metal_model_is_refused_with_a_rubber_or_orthotropic_one() {
        // 0.11.7: the return mapping assumes isotropic elasticity, so a material cannot take both.
        let mut m = Model::new(Analysis::Solid);
        m.materials[0].metal = Some(crate::solids::j2::Metal { back: vec![crate::solids::j2::BackStress { c: 10e9, gamma: 0.0 }], ..Default::default() });
        m.check().unwrap();
        m.materials[0].elastic = Some(crate::solids::elastic::Elastic::NeoHookean { c10: 0.4e6 });
        assert!(m.check().unwrap_err().contains("isotropic elasticity only"));
    }

    #[test]
    fn a_repaired_file_is_not_solved_until_its_repairs_are_accepted() {
        // 0.11.6: a damaged file opened with a warning and solved as if whole, though it had lost
        // a load. Its repairs now stay with the model, refuse every solve, survive a save, and are
        // accepted by an undoable edit.
        use crate::doc::{Doc, Op};
        let good = crate::examples::get("portal").unwrap();
        let (clean, warn) = model::from_json(&model::to_json(&good)).unwrap();
        assert!(warn.is_empty() && clean.repairs.is_empty(), "{warn:?}");
        assert!(crate::solve_for(&clean, None).is_ok());
        let mut v: serde_json::Value = serde_json::from_str(&model::to_json(&good)).unwrap();
        v["loads"][0]["kind"] = serde_json::json!({"kind": "warp"});
        let (m, warn) = model::from_json(&v.to_string()).unwrap();
        assert_eq!(m.loads.len(), good.loads.len() - 1);
        assert_eq!(m.repairs, warn);
        let e = crate::solve_for(&m, None).unwrap_err();
        assert!(e.contains("repaired when it was opened") && e.contains("could not be read and were left out"), "{e}");
        assert!(crate::modes(&m, 3).unwrap_err().contains("accept the repairs"));
        assert!(crate::buckling(&m, 1).unwrap_err().contains("accept the repairs"));
        // Saved before accepting: still waiting when opened again, listed once.
        let (again, _) = model::from_json(&model::to_json(&m)).unwrap();
        assert_eq!(again.repairs, m.repairs);
        let mut d = Doc::new(m);
        d.apply(Op::AcceptRepairs {}).unwrap();
        assert!(d.m.repairs.is_empty());
        assert!(crate::solve_for(&d.m, None).is_ok());
        assert!(d.apply(Op::AcceptRepairs {}).unwrap_err().contains("Nothing waits"));
        d.undo();
        assert!(!d.m.repairs.is_empty(), "accepting is undone like any edit");
        assert!(!model::to_json(&clean).contains("repairs"), "a whole file does not carry the field");
    }

    #[test]
    fn random_frames_solve_or_say_why_and_always_balance() {
        // Random frames with random supports and loads: the solver never panics; when it answers,
        // the reactions balance the loads and every member's curve meets its nodes.
        let mut solved = 0;
        for seed in 1..=120u64 {
            let mut r = Rng(seed.wrapping_mul(0x2545_F491_4F6C_DD1D));
            let mut d = Doc::new(Model::new(Analysis::Frame));
            for _ in 0..(3 + r.below(10)) {
                let op = random_op(&mut r, &d.m);
                if matches!(op, Op::AddMember { .. } | Op::Add { item: Item::Support(_) | Item::Load(_) } | Op::Delete { .. } | Op::JoinCrossings { .. }) {
                    let _ = d.apply(op);
                }
            }
            // Give most models a fixed support so some solve.
            if let Some(n) = d.m.nodes.first().map(|n| n.id) {
                if r.below(4) > 0 {
                    let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id: n }, kind: SupportKind::Fixed }) });
                }
            }
            // Hinges on some member ends (0.3.3).
            for mb in d.m.members.clone() {
                if r.below(4) == 0 {
                    let _ = d.apply(Op::Set { item: Item::Member(crate::model::Member { hinge: [r.below(2) == 0, r.below(2) == 0], ..mb }) });
                }
            }
            // Buckling never panics; when it answers, the factors are positive and rising.
            if let Ok(b) = crate::frame::buckling(&d.m, 3) {
                assert!(b.modes.iter().all(|x| x.lambda > 0.0) && b.modes.windows(2).all(|w| w[1].lambda >= w[0].lambda * (1.0 - 1e-6)), "seed {seed}: {:?}", b.modes.iter().map(|x| x.lambda).collect::<Vec<_>>());
                assert!(b.bars.iter().all(|x| x.n < 0.0 && x.lambda > 0.0), "seed {seed}");
            }
            let Ok(res) = crate::frame::solve(&d.m) else { continue };
            solved += 1;
            let scale = res.applied[0].abs().max(res.applied[1].abs()).max(1.0);
            assert!((res.applied[0] + res.reacted[0]).abs() < 1e-6 * scale && (res.applied[1] + res.reacted[1]).abs() < 1e-6 * scale, "seed {seed}: {:?} vs {:?}", res.applied, res.reacted);
            for (mr, mb) in res.members.iter().zip(&d.m.members) {
                let ia = d.m.nodes.iter().position(|n| n.id == mb.a).unwrap();
                let ib = d.m.nodes.iter().position(|n| n.id == mb.b).unwrap();
                let (da, db) = (mr.d[0], *mr.d.last().unwrap());
                let tol = 1e-9 + 1e-6 * res.disp.iter().map(|x| x[0].abs().max(x[1].abs())).fold(0.0, f64::max);
                assert!((da[0] - res.disp[ia][0]).abs() < tol && (da[1] - res.disp[ia][1]).abs() < tol && (db[0] - res.disp[ib][0]).abs() < tol && (db[1] - res.disp[ib][1]).abs() < tol, "seed {seed}: member ends do not meet their nodes");
            }
        }
        assert!(solved >= 8, "only {solved} random frames solved");
    }

    #[test]
    fn random_space_frames_solve_or_say_why_and_balance() {
        // Random 3D frames on a small grid: random beams and bars, supports, forces, moments and
        // member loads in any direction, sections rolled. Solving never panics; when it answers,
        // the six sums balance and each member's drawn curve meets its nodes.
        let mut solved = 0;
        for seed in 1..=150u64 {
            let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5EED);
            let mut d = Doc::new(Model::new(Analysis::Space));
            // Grown from a fixed node, each member starting at a node already there (mostly beams;
            // a truss bar now and then, which may leave a loose end: those say why).
            let p = |r: &mut Rng| [r.below(3) as f64, r.below(3) as f64, r.below(3) as f64];
            let root = p(&mut r);
            for k in 0..(2 + r.below(8)) {
                let a = if k == 0 || d.m.nodes.is_empty() { root } else { d.m.nodes[r.below(d.m.nodes.len())].at() };
                let b = p(&mut r);
                let kind = if r.below(5) == 0 { MemberKind::Truss } else { MemberKind::Beam };
                let _ = d.apply(Op::AddMember { from: [a[0], a[1]], to: [b[0], b[1]], kind, section: None, material: None, z: [a[2], b[2]] });
            }
            if let Some(n) = d.m.nodes.iter().find(|n| n.at() == root).map(|n| n.id) {
                let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id: n }, kind: SupportKind::Fixed }) });
            }
            if d.m.members.is_empty() {
                continue;
            }
            let mut ms = d.m.members.clone();
            for mb in ms.iter_mut() {
                mb.roll = r.f(-3.0, 3.0);
                // Some hinged ends (0.3.3).
                mb.hinge = if r.below(6) == 0 { [r.below(2) == 0, r.below(2) == 0] } else { [false; 2] };
                let _ = d.apply(Op::Set { item: Item::Member(mb.clone()) });
            }
            for _ in 0..(1 + r.below(3)) {
                let n = d.m.nodes[r.below(d.m.nodes.len())].id;
                let kind = [SupportKind::Fixed, SupportKind::Fixed, SupportKind::Pinned, SupportKind::RollerX, SupportKind::Spring { kx: 1e6, ky: 1e6, kr: 1e5, kz: 1e6, krx: 1e5, kry: 1e5 }][r.below(5)].clone();
                let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id: n }, kind }) });
            }
            for _ in 0..(1 + r.below(4)) {
                let kind = match r.below(6) {
                    0 => LoadKind::Force { fx: r.f(-1e3, 1e3), fy: r.f(-1e3, 1e3), fz: r.f(-1e3, 1e3) },
                    1 => LoadKind::Moment { m: r.f(-1e3, 1e3), mx: r.f(-1e3, 1e3), my: r.f(-1e3, 1e3) },
                    2 => LoadKind::Dist { w1: r.f(-1e3, 1e3), w2: r.f(-1e3, 1e3), dir: [Dir::X, Dir::Y, Dir::Z, Dir::Local][r.below(4)] },
                    3 => {
                        let from = r.f(0.0, 0.5);
                        LoadKind::Patch { w1: r.f(-1e3, 1e3), w2: r.f(-1e3, 1e3), dir: [Dir::X, Dir::Y, Dir::Z, Dir::Local][r.below(4)], from, to: from + r.f(0.01, 0.5), projected: r.below(2) == 0 }
                    }
                    4 => LoadKind::Concentrated { f: r.f(-1e3, 1e3), dir: [Dir::X, Dir::Y, Dir::Z, Dir::Local][r.below(4)], at: r.f(0.0, 1.0) },
                    _ => LoadKind::Gravity { gx: 0.0, gy: -9.81, gz: r.f(-2.0, 2.0) },
                };
                let at = match kind {
                    LoadKind::Dist { .. } | LoadKind::Patch { .. } | LoadKind::Concentrated { .. } => Target::Member { id: d.m.members[r.below(d.m.members.len())].id },
                    LoadKind::Gravity { .. } => Target::Body,
                    _ => Target::Node { id: d.m.nodes[r.below(d.m.nodes.len())].id },
                };
                let _ = d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at, kind }) });
            }
            // Frequencies and buckling never panic; when they answer, they rise.
            if let Ok(f) = crate::space::modes(&d.m, 3) {
                assert!(f.modes.iter().all(|x| x.f >= 0.0 && x.f.is_finite()) && f.modes.windows(2).all(|w| w[1].f >= w[0].f * (1.0 - 1e-6)), "seed {seed}");
            }
            if let Ok(b) = crate::space::buckling(&d.m, 3) {
                assert!(b.modes.iter().all(|x| x.lambda > 0.0) && b.modes.windows(2).all(|w| w[1].lambda >= w[0].lambda * (1.0 - 1e-6)), "seed {seed}");
            }
            let Ok(res) = crate::space::solve(&d.m) else { continue };
            solved += 1;
            assert!(res.imbalance < 1e-6, "seed {seed}: imbalance {:e}, {:?} vs {:?}", res.imbalance, res.applied, res.reacted);
            for (mr, mb) in res.members.iter().zip(&d.m.members) {
                let ia = d.m.nodes.iter().position(|n| n.id == mb.a).unwrap();
                let ib = d.m.nodes.iter().position(|n| n.id == mb.b).unwrap();
                let (da, db) = (mr.d[0], *mr.d.last().unwrap());
                let tol = 1e-9 + 1e-6 * res.disp.iter().map(|x| x[0].abs().max(x[1].abs()).max(x[2].abs())).fold(0.0, f64::max);
                for k in 0..3 {
                    assert!((da[k] - res.disp[ia][k]).abs() < tol && (db[k] - res.disp[ib][k]).abs() < tol, "seed {seed}: member ends do not meet their nodes");
                }
            }
        }
        assert!(solved >= 50, "only {solved} random 3D frames solved");
    }

    #[test]
    fn random_solids_solve_or_say_why_and_balance() {
        // Random extruded and revolved parts (0.3.2: a third revolved, some touching the axis,
        // some a full turn): a plate or a disc with holes, any thickness, linear or quadratic,
        // supports (held directions and lines too) and loads on edges and on the end faces, gravity. Solving never panics; when it
        // answers, loads and reactions balance in all six sums and the surface is well formed.
        let mut solved = 0;
        for seed in 1..=60u64 {
            let mut r = Rng(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x50_11D);
            let mut d = Doc::new(Model::new(Analysis::Solid));
            let (w, h) = (r.f(0.05, 1.0), r.f(0.05, 1.0));
            let rev = r.below(3) == 0;
            // A revolved section sits right of the axis, on it or a little way off.
            let x0 = if rev { if r.below(2) == 0 { w / 2.0 } else { w / 2.0 + r.f(0.0, 0.3) } } else { 0.0 };
            let base = if r.below(3) == 0 { Geom::Circle { c: [x0 + if rev { 0.001 } else { 0.0 }, 0.0], r: w / 2.0 } } else { Geom::rect(x0 - w / 2.0, -h / 2.0, x0 + w / 2.0, h / 2.0) };
            let s = d.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: base, ..Shape::default() }) }).unwrap()[0];
            for _ in 0..r.below(3) {
                let c = [x0 + r.f(-w / 3.0, w / 3.0), r.f(-h / 3.0, h / 3.0)];
                let _ = d.apply(Op::Add { item: Item::Shape(Shape { material: 1, hole: true, geom: Geom::Circle { c, r: r.f(0.002, w.min(h) / 5.0) }, ..Shape::default() }) });
            }
            d.m.thickness = r.f(0.005, 0.3);
            if rev {
                d.m.revolve = [std::f64::consts::FRAC_PI_2, std::f64::consts::PI, std::f64::consts::TAU, r.f(0.2, 6.2)][r.below(4)];
                d.m.mesh.layers = 2 + r.below(10) as u32;
            }
            d.m.mesh.order = if r.below(4) == 0 { 1 } else { 2 };
            d.m.mesh.size = w.max(h).max(d.m.thickness) / r.f(3.0, 6.0);
            let edges = d.m.shape(s).unwrap().geom.edges();
            let target = |r: &mut Rng| if r.below(3) == 0 { Target::End { front: r.below(2) == 0 } } else { Target::Edge { shape: s, edge: r.below(edges) as u32 } };
            for _ in 0..1 + r.below(3) {
                let mut at = target(&mut r);
                if let (Target::Edge { shape, edge }, 0) = (&at, r.below(4)) {
                    at = Target::Line { shape: *shape, edge: *edge, at: r.f(0.0, 1.0) };
                }
                let kind = [SupportKind::Fixed, SupportKind::Fixed, SupportKind::Roller, SupportKind::Symmetry, SupportKind::Pinned, SupportKind::hold(r.below(2) == 0, r.below(2) == 0, true)][r.below(6)].clone();
                let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at, kind }) });
            }
            for _ in 0..1 + r.below(3) {
                let at = target(&mut r);
                let kind = match r.below(3) {
                    0 => LoadKind::Pressure { p: r.f(-1e7, 1e7) },
                    1 => LoadKind::Traction { fx: r.f(-1e4, 1e4), fy: r.f(-1e4, 1e4), total: true, fz: r.f(-1e4, 1e4) },
                    _ => LoadKind::Traction { fx: 0.0, fy: r.f(-1e5, 1e5), total: false, fz: r.f(-1e5, 1e5) },
                };
                let _ = d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at, kind }) });
            }
            if r.below(3) == 0 {
                let _ = d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Gravity { gx: 0.0, gy: -9.81, gz: r.f(-5.0, 5.0) } }) });
            }
            let Ok(res) = crate::solid::solve(&d.m) else { continue };
            solved += 1;
            let barely = res.warnings.iter().any(|w| w.contains("barely hold"));
            assert!(res.imbalance < 1e-6 || barely, "seed {seed}: imbalance {:e} {:?} {:?}", res.imbalance, res.applied, res.reacted);
            assert!(res.surface.tris.iter().flatten().all(|&i| (i as usize) < res.surface.nodes.len()), "seed {seed}");
            assert!(res.fields.iter().all(|f| f.v.len() == res.surface.nodes.len() && f.v.iter().all(|v| v.is_finite())), "seed {seed}");
            let vol = &res.volume;
            assert!(vol.tets.iter().flatten().all(|&i| (i as usize) < vol.nodes.len()) && vol.v.iter().all(|f| f.len() == vol.nodes.len() && f.iter().all(|v| v.is_finite())), "seed {seed}: volume");
        }
        assert!(solved >= 30, "only {solved} random solids solved");
    }

    #[test]
    fn random_parts_mesh_and_solve_or_say_why_and_balance() {
        // Random plates with random holes, arcs, supports and loads, as stress, strain and heat
        // models: meshing and solving never panic; when they answer, loads and reactions (or heat
        // in and out) balance and every element is the right way round.
        let mut solved = 0;
        for seed in 1..=60u64 {
            let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xABCD);
            let analysis = [Analysis::Stress, Analysis::Strain, Analysis::Heat, Analysis::Axi][r.below(4)];
            let mut d = Doc::new(Model::new(analysis));
            let w = r.f(0.05, 2.0);
            let h = r.f(0.05, 2.0);
            let base = if r.below(3) == 0 { Geom::Circle { c: [0.0, 0.0], r: w / 2.0 } } else {
                let mut g = Geom::rect(-w / 2.0, -h / 2.0, w / 2.0, h / 2.0);
                if let Geom::Poly { bulge, .. } = &mut g {
                    for b in bulge.iter_mut() {
                        if r.below(3) == 0 {
                            *b = r.f(-0.9, 0.9);
                        }
                    }
                }
                g
            };
            let s = d.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: base, ..Shape::default() }) }).unwrap()[0];
            for _ in 0..r.below(4) {
                let c = [r.f(-w / 2.0, w / 2.0), r.f(-h / 2.0, h / 2.0)];
                let _ = d.apply(Op::Add { item: Item::Shape(Shape { material: 1, hole: true, geom: Geom::Circle { c, r: r.f(0.001, w.min(h) / 3.0) }, ..Shape::default() }) });
            }
            let edges = d.m.shape(s).unwrap().geom.edges() as u32;
            for _ in 0..1 + r.below(3) {
                let at = Target::Edge { shape: s, edge: r.below(edges as usize) as u32 };
                let kind = if analysis == Analysis::Heat { SupportKind::Temperature { t: r.f(250.0, 400.0) } } else { [SupportKind::Fixed, SupportKind::Roller, SupportKind::Symmetry, SupportKind::Pinned][r.below(4)].clone() };
                let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at, kind }) });
            }
            for _ in 0..1 + r.below(3) {
                let at = Target::Edge { shape: s, edge: r.below(edges as usize) as u32 };
                let kind = match (analysis, r.below(4)) {
                    (Analysis::Heat, 0) => LoadKind::Flux { q: r.f(-1e4, 1e4) },
                    (Analysis::Heat, _) => LoadKind::Convection { h: r.f(0.0, 100.0), t_inf: 293.0 },
                    (_, 0) => LoadKind::Pressure { p: r.f(-1e7, 1e7) },
                    (_, 1) => LoadKind::Traction { fx: r.f(-1e4, 1e4), fy: r.f(-1e4, 1e4), total: true, fz: 0.0 },
                    (_, 3) => LoadKind::Bearing { fx: r.f(-1e4, 1e4), fy: r.f(-1e4, 1e4) },
                    _ => LoadKind::Traction { fx: r.f(-1e5, 1e5), fy: 0.0, total: false, fz: 0.0 },
                };
                let _ = d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at, kind }) });
            }
            if r.below(3) == 0 {
                let _ = d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Point { x: r.f(-w, w) / 2.0, y: r.f(-h, h) / 2.0 }, kind: LoadKind::Force { fx: 1e3, fy: -1e3, fz: 0.0 } }) });
            }
            if analysis != Analysis::Heat && r.below(3) == 0 {
                // Thermal stress: a uniform change, or fixed temperatures solved first.
                let _ = d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Body, kind: LoadKind::Warming { dt: r.f(-100.0, 100.0) } }) });
                if r.below(2) == 0 {
                    let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: s, edge: r.below(edges as usize) as u32 }, kind: SupportKind::Temperature { t: r.f(250.0, 500.0) } }) });
                }
            }
            if analysis == Analysis::Axi && r.below(4) > 0 {
                // Mostly to the right of the axis (sometimes touching it); now and then across it,
                // which must be refused with a reason.
                let x0 = d.m.bounds().unwrap()[0];
                let ids: Vec<u32> = d.m.shapes.iter().map(|s| s.id).collect();
                let _ = d.apply(Op::Move { ids, dx: -x0 + if r.below(2) == 0 { 0.0 } else { w * 0.1 }, dy: 0.0, dz: 0.0 });
            }
            d.m.mesh.size = w.max(h) / r.f(4.0, 30.0);
            d.m.mesh.order = 1 + r.below(2) as u8;
            let Ok(res) = crate::solve(&d.m) else { continue };
            solved += 1;
            let (imb, mesh) = match &res {
                crate::Results::Plane(p) => (p.imbalance, &p.mesh),
                crate::Results::Heat(p) => (p.imbalance, &p.mesh),
                crate::Results::Frame(_) | crate::Results::Space(_) | crate::Results::Solid(_) | crate::Results::SolidHeat(_) => unreachable!(),
            };
            let barely = match &res { crate::Results::Plane(p) => p.warnings.iter().any(|w| w.contains("barely hold")), _ => false };
            if analysis == Analysis::Axi {
                assert!(d.m.bounds().unwrap()[0] >= -1e-9, "seed {seed}: an axisymmetric part across the axis was solved");
            }
            assert!(imb < 1e-6 || barely, "seed {seed}: imbalance {imb:e} without a warning");
            for t in &mesh.tris {
                let p = [mesh.nodes[t[0] as usize], mesh.nodes[t[1] as usize], mesh.nodes[t[2] as usize]];
                let a2 = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
                assert!(a2 > 0.0, "seed {seed}: a folded element");
            }
        }
        assert!(solved >= 15, "only {solved} random parts solved");
    }

    #[test]
    fn speed_gate_on_a_large_part() {
        // About 25 000 six-node triangles (50 000 nodes, 100 000 unknowns): meshed and solved.
        let mut d = Doc::new(Model::new(Analysis::Stress));
        let s = d.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: Geom::rect(0.0, 0.0, 1.0, 1.0), ..Shape::default() }) }).unwrap()[0];
        d.apply(Op::Add { item: Item::Shape(Shape { material: 1, hole: true, geom: Geom::Circle { c: [0.5, 0.5], r: 0.1 }, ..Shape::default() }) }).unwrap();
        d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: s, edge: 3 }, kind: SupportKind::Fixed }) }).unwrap();
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Edge { shape: s, edge: 1 }, kind: LoadKind::Pressure { p: -1e6 } }) }).unwrap();
        d.m.mesh.size = 0.0095;
        let t = std::time::Instant::now();
        let r = crate::plane::solve(&d.m).unwrap();
        assert!(r.mesh.nodes.len() > 40_000, "{}", r.mesh.nodes.len());
        assert!(r.imbalance < 1e-9);
        let limit = if cfg!(debug_assertions) { 120.0 } else { 10.0 };
        assert!(t.elapsed().as_secs_f64() < limit, "took {:?}", t.elapsed());
    }

    #[test]
    fn speed_gate_on_a_large_frame_solve() {
        // A 60 × 60 grid of beams (7 320 members, 11 163 equations), fixed along the bottom.
        let mut d = Doc::new(Model::new(Analysis::Frame));
        let mut ops = vec![];
        for i in 0..=60 {
            for j in 0..=60 {
                let (x, y) = (i as f64, j as f64);
                if i < 60 { ops.push(Op::AddMember { from: [x, y], to: [x + 1.0, y], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }); }
                if j < 60 { ops.push(Op::AddMember { from: [x, y], to: [x, y + 1.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }); }
            }
        }
        d.apply(Op::Batch(ops)).unwrap();
        let bottom: Vec<u32> = d.m.nodes.iter().filter(|n| n.y == 0.0).map(|n| n.id).collect();
        let top = d.m.nodes.iter().find(|n| n.y == 60.0 && n.x == 60.0).unwrap().id;
        let mut ops: Vec<Op> = bottom.iter().map(|id| Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id: *id }, kind: SupportKind::Fixed }) }).collect();
        ops.push(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Node { id: top }, kind: LoadKind::Force { fx: 1e3, fy: 0.0, fz: 0.0 } }) });
        d.apply(Op::Batch(ops)).unwrap();
        let t = std::time::Instant::now();
        let r = crate::frame::solve(&d.m).unwrap();
        assert!(r.imbalance() < 1e-9);
        let limit = if cfg!(debug_assertions) { 30.0 } else { 3.0 };
        assert!(t.elapsed().as_secs_f64() < limit, "solve took {:?}", t.elapsed());
    }

    #[test]
    fn speed_gate_on_a_large_model() {
        // 10 000 members in a grid, saved and opened, then 200 edits with undo.
        let t = std::time::Instant::now();
        let mut d = Doc::new(Model::new(Analysis::Frame));
        let mut ops = vec![];
        for i in 0..70 {
            for j in 0..70 {
                let (x, y) = (i as f64, j as f64);
                ops.push(Op::AddMember { from: [x, y], to: [x + 1.0, y], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] });
                ops.push(Op::AddMember { from: [x, y], to: [x, y + 1.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] });
            }
        }
        // Nodes are found by position, so build in one batch (the slow part is the search).
        d.apply(Op::Batch(ops)).unwrap();
        assert!(d.m.members.len() >= 9800);
        let text = model::to_json(&d.m);
        let (back, _) = model::from_json(&text).unwrap();
        assert_eq!(back.members.len(), d.m.members.len());
        for k in 0..200 {
            let id = d.m.nodes[k].id;
            d.apply(Op::Move { ids: vec![id], dx: 0.0, dy: 0.25, dz: 0.0 }).unwrap();
        }
        for _ in 0..50 {
            d.undo();
        }
        let limit = if cfg!(debug_assertions) { 60.0 } else { 10.0 };
        assert!(t.elapsed().as_secs_f64() < limit, "took {:?}", t.elapsed());
    }

    #[test]
    fn random_shapes_combine_into_valid_parts_with_consistent_areas() {
        // For any two shapes: |A ∪ B| + |A ∩ B| = |A| + |B| and |A − B| = |A| − |A ∩ B|; every
        // result passes the model's checks and meshes.
        use crate::sketch::{combine, make};
        let mut r = Rng(0x5eed_5ce7c4);
        let mut tried = 0;
        for seed in 0..60 {
            let shape = |r: &mut Rng| -> Geom {
                let c = [r.f(-1.0, 1.0), r.f(-1.0, 1.0)];
                match r.below(4) {
                    0 => Geom::Circle { c, r: r.f(0.2, 1.5) },
                    1 => Geom::rect(c[0], c[1], c[0] + r.f(0.3, 2.0), c[1] + r.f(0.3, 2.0)),
                    2 => make(&Make::Slot { a: c, b: [r.f(-1.0, 1.0), r.f(-1.0, 1.0)], w: r.f(0.2, 1.0) }).unwrap(),
                    _ => make(&Make::Rounded { a: c, b: [c[0] + r.f(0.5, 2.0), c[1] + r.f(0.5, 2.0)], r: r.f(0.0, 0.25) }).unwrap(),
                }
            };
            let (a, b) = (shape(&mut r), shape(&mut r));
            let area = |v: &Result<Vec<crate::sketch::Piece>, String>| v.as_ref().map(|p| p.iter().map(|x| if x.inner { -x.geom.area() } else { x.geom.area() }).sum::<f64>()).unwrap_or(0.0);
            let (u, i, d) = (combine(&a, &b, How::Union), combine(&a, &b, How::Intersect), combine(&a, &b, How::Subtract));
            let (aa, ab) = (a.area(), b.area());
            let tol = 1e-6 * (aa + ab);
            assert!((area(&u) + area(&i) - aa - ab).abs() < tol, "seed {seed}: {} + {} vs {aa} + {ab}", area(&u), area(&i));
            if d.is_ok() {
                assert!((area(&d) - (aa - area(&i))).abs() < tol, "seed {seed}: {} vs {aa} − {}", area(&d), area(&i));
            }
            for res in [&u, &i, &d] {
                let Ok(pieces) = res else { continue };
                let mut m = Model::new(Analysis::Stress);
                m.mesh.size = 0.2;
                for (k, p) in pieces.iter().enumerate() {
                    m.shapes.push(Shape { id: 100 + k as u32, hole: p.inner, material: 1, geom: p.geom.clone(), ..Shape::default() });
                }
                m.next = 200;
                m.check().unwrap_or_else(|e| panic!("seed {seed}: {e}"));
                crate::mesh::mesh(&m).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
                tried += 1;
            }
        }
        assert!(tried > 100, "{tried}");
    }

    #[test]
    fn combinations_add_up_their_cases_and_the_envelope_never_panics() {
        // Random frames with two or three load cases: a combination's results equal its cases'
        // results times their factors, added up (the solve is linear), and the envelope covers
        // every combination.
        use crate::cases::{envelope, Which};
        let mut tried = 0;
        for seed in 1..=60u64 {
            let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xCA5E);
            let mut d = Doc::new(Model::new(if r.below(2) == 0 { Analysis::Frame } else { Analysis::Space }));
            let n = 2 + r.below(4);
            let pts: Vec<[f64; 2]> = (0..=n).map(|i| [i as f64 * 2.0, if i % 2 == 0 { 0.0 } else { r.f(0.5, 2.0) }]).collect();
            for w in pts.windows(2) {
                let _ = d.apply(Op::AddMember { from: w[0], to: w[1], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] });
            }
            let ids: Vec<u32> = d.m.nodes.iter().map(|x| x.id).collect();
            for &id in [ids[0], *ids.last().unwrap()].iter() {
                let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id }, kind: SupportKind::Fixed }) });
            }
            let cases: Vec<u32> = (0..2 + r.below(2)).map(|_| d.apply(Op::Add { item: Item::Case(crate::model::Case { id: 0, name: String::new(), ..Default::default() }) }).unwrap()[0]).collect();
            for &c in &cases {
                for _ in 0..1 + r.below(3) {
                    let at = Target::Node { id: ids[r.below(ids.len())] };
                    let _ = d.apply(Op::Add { item: Item::Load(Load { case: c, id: 0, at, kind: LoadKind::Force { fx: r.f(-1e4, 1e4), fy: r.f(-1e4, 1e4), fz: if d.m.analysis == Analysis::Space { r.f(-1e4, 1e4) } else { 0.0 } } }) });
                }
            }
            let factors: Vec<f64> = cases.iter().map(|_| r.f(-1.0, 2.0)).collect();
            let combo = d.apply(Op::Add { item: Item::Combo(crate::model::Combo { id: 0, name: String::new(), parts: cases.iter().zip(&factors).map(|(c, f)| crate::model::Factor { case: *c, f: *f }).collect(), auto: false }) }).unwrap()[0];
            let disp = |w: Which| -> Option<Vec<f64>> {
                match crate::solve_for(&d.m, Some(w)).ok()? {
                    crate::Results::Frame(x) => Some(x.disp.iter().flat_map(|v| v.to_vec()).collect()),
                    crate::Results::Space(x) => Some(x.disp.iter().flat_map(|v| v.to_vec()).collect()),
                    _ => None,
                }
            };
            let Some(all) = disp(Which::Combo { id: combo }) else { continue };
            let mut sum = vec![0.0; all.len()];
            for (c, f) in cases.iter().zip(&factors) {
                let one = disp(Which::Case { id: *c }).unwrap();
                for k in 0..sum.len() {
                    sum[k] += f * one[k];
                }
            }
            let big = all.iter().fold(1e-30f64, |a, v| a.max(v.abs()));
            assert!(all.iter().zip(&sum).all(|(a, b)| (a - b).abs() < 1e-9 * big), "seed {seed}");
            let env = envelope(&d.m).unwrap();
            assert_eq!(env.over.len(), 1);
            tried += 1;
            // Deleting a case takes its loads and leaves the combination without it.
            d.apply(Op::Delete { ids: vec![cases[0]] }).unwrap();
            assert!(d.m.loads.iter().all(|l| d.m.case_of(l) != cases[0]) && d.m.combos[0].parts.iter().all(|p| p.case != cases[0]), "seed {seed}");
        }
        assert!(tried >= 40, "{tried}");
    }

    #[test]
    fn random_solids_conduct_heat_and_vibrate_or_say_why() {
        // Random extruded and revolved parts (0.3.4): heat with fixed temperatures, flux,
        // convection and generation balances or says why; natural frequencies, when found, are
        // positive and rising.
        let (mut heated, mut vibrated) = (0, 0);
        for seed in 1..=40u64 {
            let mut r = Rng(seed.wrapping_mul(0x51_7CC1_B727_220A) ^ 0x4EA7);
            let rev = r.below(3) == 0;
            let (w, h) = (r.f(0.05, 0.5), r.f(0.05, 0.5));
            let x0 = if rev { w / 2.0 + if r.below(2) == 0 { 0.0 } else { r.f(0.0, 0.2) } } else { 0.0 };
            let heat = r.below(2) == 0;
            let mut d = Doc::new(Model::new(if heat { Analysis::SolidHeat } else { Analysis::Solid }));
            let s = d.apply(Op::Add { item: Item::Shape(Shape { material: 1, geom: Geom::rect(x0 - w / 2.0, -h / 2.0, x0 + w / 2.0, h / 2.0), ..Shape::default() }) }).unwrap()[0];
            if r.below(2) == 0 {
                let _ = d.apply(Op::Add { item: Item::Shape(Shape { material: 1, hole: true, geom: Geom::Circle { c: [x0, 0.0], r: w.min(h) / 5.0 }, ..Shape::default() }) });
            }
            d.m.thickness = r.f(0.01, 0.3);
            if rev {
                d.m.revolve = [std::f64::consts::FRAC_PI_2, std::f64::consts::TAU, r.f(0.3, 6.0)][r.below(3)];
                d.m.mesh.layers = 4 + r.below(6) as u32;
            }
            d.m.mesh.size = w.max(h) / r.f(3.0, 5.0);
            d.m.mesh.order = if r.below(4) == 0 { 1 } else { 2 };
            let target = |r: &mut Rng| match r.below(4) {
                0 => Target::End { front: r.below(2) == 0 },
                1 => Target::Line { shape: s, edge: r.below(4) as u32, at: r.f(0.0, 1.0) },
                _ => Target::Edge { shape: s, edge: r.below(4) as u32 },
            };
            if heat {
                for _ in 0..r.below(3) {
                    let at = target(&mut r);
                    let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at, kind: SupportKind::Temperature { t: r.f(250.0, 400.0) } }) });
                }
                for _ in 0..1 + r.below(3) {
                    let at = target(&mut r);
                    let kind = match r.below(3) {
                        0 => LoadKind::Flux { q: r.f(-1e4, 1e4) },
                        1 => LoadKind::Convection { h: r.f(0.0, 100.0), t_inf: 290.0 },
                        _ => LoadKind::Heat { q: r.f(0.0, 1e5) },
                    };
                    let at = if matches!(kind, LoadKind::Heat { .. }) { Target::Body } else { at };
                    let _ = d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at, kind }) });
                }
                let Ok(res) = crate::solid::heat(&d.m) else { continue };
                heated += 1;
                assert!(res.imbalance < 1e-6, "seed {seed}: heat imbalance {:e}", res.imbalance);
                assert!(res.fields.iter().all(|f| f.v.len() == res.surface.nodes.len() && f.v.iter().all(|v| v.is_finite())), "seed {seed}");
            } else {
                // Mostly held by a fixed face, sometimes by whatever else comes.
                if r.below(4) > 0 {
                    let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: s, edge: 3 }, kind: SupportKind::Fixed }) });
                }
                for _ in 0..1 + r.below(2) {
                    let at = target(&mut r);
                    let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at, kind: [SupportKind::Fixed, SupportKind::Symmetry, SupportKind::hold(true, r.below(2) == 0, true)][r.below(3)].clone() }) });
                }
                let Ok(md) = crate::solid::modes(&d.m, 3) else { continue };
                vibrated += 1;
                let f: Vec<f64> = md.modes.iter().map(|x| x.f).collect();
                assert!(f.iter().all(|v| *v > 0.0 && v.is_finite()) && f.windows(2).all(|p| p[1] >= p[0] * (1.0 - 1e-6)), "seed {seed}: {f:?}");
                assert!(md.modes.iter().all(|x| x.disp.len() == md.surface.nodes.len()), "seed {seed}");
            }
        }
        assert!(heated >= 8 && vibrated >= 5, "{heated} heated, {vibrated} vibrated");
    }

    #[test]
    fn damaged_dxf_files_read_or_say_why_never_panic() {
        // The sample drawing and an example's section, cut short, with lines dropped, numbers
        // garbled or swapped: reading never panics, and what it reads is a valid section.
        let texts = [crate::dxf::SAMPLE.to_string(), crate::dxf::write(&crate::examples::get("flange").unwrap())];
        let mut read = 0;
        for seed in 1..=300u64 {
            let mut r = Rng(seed.wrapping_mul(0xD1F_5EED) ^ 0xDF);
            let base = &texts[r.below(2)];
            let mut lines: Vec<String> = base.lines().map(|l| l.to_string()).collect();
            for _ in 0..1 + r.below(6) {
                if lines.is_empty() {
                    break;
                }
                let i = r.below(lines.len());
                match r.below(5) {
                    0 => {
                        lines.remove(i);
                    }
                    1 => lines[i] = format!("{}", r.f(-1e6, 1e6)),
                    2 => lines[i] = "nan".into(),
                    3 => lines.truncate(i),
                    _ => {
                        let j = r.below(lines.len());
                        lines.swap(i, j);
                    }
                }
            }
            let Ok(imp) = crate::dxf::read(&lines.join("\n"), None) else { continue };
            read += 1;
            let mut m = Model::new(Analysis::Stress);
            for (k, (g, hole)) in imp.shapes.into_iter().enumerate() {
                m.shapes.push(Shape { id: 100 + k as u32, material: 1, hole, geom: g, ..Shape::default() });
            }
            m.next = 100 + m.shapes.len() as u32 + 1;
            // Every number read is a number; the section is valid or refused with a reason (a
            // garbled number can make two corners meet).
            assert!(m.shapes.iter().all(|s| s.geom.clone().points_mut().iter().all(|p| p[0].is_finite() && p[1].is_finite())), "seed {seed}");
            let _ = m.check();
        }
        assert!(read > 50, "{read}");
    }

    #[test]
    fn random_plates_solve_or_say_why_and_balance() {
        use crate::model::{Plate, PlaneKind, Shape};
        let mut r = Rng(4242);
        let (mut solved, mut refused) = (0, 0);
        for _ in 0..40 {
            let mut d = Doc::new(Model::new(Analysis::Space));
            d.m.mesh.size = r.f(0.3, 0.8);
            let planes = [PlaneKind::Xy, PlaneKind::Zy, PlaneKind::Xz];
            let mut ids = vec![];
            for _ in 0..1 + r.below(2) {
                let (x0, y0) = (r.f(-2.0, 2.0), r.f(-2.0, 2.0));
                let geom = Geom::rect(x0, y0, x0 + r.f(1.0, 4.0), y0 + r.f(1.0, 4.0));
                let plate = Plate { plane: planes[r.below(3)], depth: r.f(-1.0, 3.0), t: r.f(0.01, 0.3) };
                if let Ok(c) = d.apply(Op::Add { item: Item::Shape(Shape { geom, material: d.m.materials[0].id, plate: Some(plate), ..Shape::default() }) }) {
                    ids.push(c[0]);
                }
            }
            for &id in &ids {
                for e in 0..4 {
                    if r.below(3) == 0 {
                        let kind = if r.below(2) == 0 { SupportKind::Fixed } else { SupportKind::Pinned };
                        let _ = d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Edge { shape: id, edge: e }, kind }) });
                    }
                }
                let _ = d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Plate { shape: id }, kind: LoadKind::Pressure { p: r.f(-1e4, 1e4) } }) });
            }
            if r.below(2) == 0 {
                let _ = d.apply(Op::AddMember { from: [r.f(-2.0, 2.0), 0.0], to: [r.f(-2.0, 2.0), 3.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0, 0.0] });
            }
            d.m.loads.push(Load { case: 0, id: d.m.next, at: Target::Body, kind: LoadKind::Gravity { gx: 0.0, gy: -9.81, gz: 0.0 } });
            d.m.next += 1;
            match crate::space::solve(&d.m) {
                Ok(res) => {
                    assert!(res.imbalance < 1e-6, "imbalance {:e}", res.imbalance);
                    assert!(res.plates.as_ref().is_none_or(|p| p.fields.iter().all(|f| f.v.iter().all(|x| x.is_finite()))));
                    solved += 1;
                }
                Err(e) => {
                    assert!(!e.is_empty());
                    refused += 1;
                }
            }
        }
        assert!(solved > 5, "{solved} solved, {refused} refused");
    }

    #[test]
    fn dynamic_steps_on_every_frame_example_solve_or_say_why() {
        use crate::model::{Step, StepKind};
        let mut r = Rng(99);
        let (mut ok, mut why) = (0, vec![]);
        for ex in examples::list().into_iter().filter(|e| matches!(e.analysis, Analysis::Frame | Analysis::Space) && !e.id.starts_with("blank")) {
            let base = examples::get(ex.id).unwrap();
            for _ in 0..3 {
                let mut m = base.clone();
                m.mesh.size = m.mesh.size.max(0.5);
                let history = r.below(2) == 0;
                let dirs = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
                let st = Step {
                    id: m.next,
                    kind: if history { StepKind::History } else { StepKind::Spectrum },
                    along: dirs[r.below(if m.analysis == Analysis::Space { 3 } else { 2 })],
                    damping: r.f(0.0, 0.2),
                    modes: 1 + r.below(10) as u32,
                    cqc: r.below(2) == 0,
                    ground: r.below(2) == 0,
                    time: vec![[0.0, 0.0], [r.f(0.01, 0.2), r.f(-3.0, 3.0)], [0.5, 0.0]],
                    dt: r.f(0.002, 0.02),
                    duration: r.f(0.05, 0.4),
                    pieces: 1 + r.below(4) as u32,
                    ..Default::default()
                };
                m.next += 1;
                m.steps = vec![st];
                assert!(m.check().is_ok());
                match crate::solve_for(&m, None) {
                    Ok(crate::Results::Frame(x)) => {
                        assert!(x.disp.iter().flatten().all(|v| v.is_finite()), "{}", ex.id);
                        if history {
                            assert!(x.imbalance < 1e-6, "{}: {:e}", ex.id, x.imbalance);
                        }
                    }
                    Ok(crate::Results::Space(x)) => {
                        assert!(x.disp.iter().flatten().all(|v| v.is_finite()), "{}", ex.id);
                        if history {
                            assert!(x.imbalance < 1e-6, "{}: {:e}", ex.id, x.imbalance);
                        }
                    }
                    Ok(_) => panic!("{}: not a frame", ex.id),
                    Err(e) => {
                        assert!(!e.is_empty());
                        why.push(format!("{}: {e}", ex.id));
                        continue;
                    }
                }
                ok += 1;
            }
        }
        assert!(ok >= 12, "{ok} solved; {why:?}");
    }

    #[test]
    fn a_3d_frame_free_to_spin_says_so_when_a_point_load_cuts_its_beam() {
        // Random space frame 84 (0.10.3): the point load cuts a beam in two, and rounding then hid
        // the mechanism from the solver, which answered with movements 1e8 times the model's size.
        let m: Model = serde_json::from_str(r#"{"format":1,"name":"Untitled frame","notes":"","analysis":"space","units":"SI","grid":0.5,"thickness":0.01,"revolve":0.0,"t_ref":293.15,"nodes":[{"id":3,"x":0.0,"y":0.0,"z":2.0},{"id":4,"x":2.0,"y":0.0,"z":2.0},{"id":6,"x":0.0,"y":1.0,"z":1.0},{"id":8,"x":1.0,"y":2.0,"z":0.0},{"id":10,"x":2.0,"y":2.0,"z":1.0},{"id":12,"x":0.0,"y":1.0,"z":2.0},{"id":14,"x":2.0,"y":1.0,"z":2.0},{"id":16,"x":1.0,"y":2.0,"z":2.0}],"members":[{"id":5,"a":3,"b":4,"kind":"beam","section":2,"material":1,"roll":-0.6030660000000001,"hinge":[false,false]},{"id":7,"a":3,"b":6,"kind":"beam","section":2,"material":1,"roll":0.14378400000000013,"hinge":[false,false]},{"id":9,"a":4,"b":8,"kind":"beam","section":2,"material":1,"roll":1.1267579999999997,"hinge":[false,false]},{"id":11,"a":3,"b":10,"kind":"truss","section":2,"material":1,"roll":-0.9882300000000002,"hinge":[true,false]},{"id":13,"a":8,"b":12,"kind":"truss","section":2,"material":1,"roll":0.06904200000000005,"hinge":[false,true]},{"id":15,"a":10,"b":14,"kind":"beam","section":2,"material":1,"roll":1.7808659999999996,"hinge":[false,false]},{"id":17,"a":12,"b":16,"kind":"truss","section":2,"material":1,"roll":-2.818206,"hinge":[false,false]}],"shapes":[],"sections":[{"id":2,"name":"I 300 \u00d7 150","shape":{"kind":"i","h":0.3,"b":0.15,"tw":0.0071,"tf":0.0107,"r":0.0}}],"materials":[{"id":1,"name":"Structural steel S355","e":210000000000.0,"nu":0.3,"rho":7850.0,"fy":355000000.0,"k":50.0,"alpha":1.2e-05,"source":"EN 1993-1-1 \u00a73.2 (E, \u03bd, \u03b1, density); EN 10025-2 (yield)"}],"supports":[{"id":18,"at":{"on":"node","id":3},"kind":{"kind":"fixed"}},{"id":19,"at":{"on":"node","id":10},"kind":{"kind":"spring","kx":1000000.0,"ky":1000000.0,"kr":100000.0,"kz":1000000.0,"krx":100000.0,"kry":100000.0}},{"id":20,"at":{"on":"node","id":16},"kind":{"kind":"fixed"}}],"loads":[{"id":21,"at":{"on":"node","id":16},"kind":{"kind":"force","fx":724.704,"fy":805.0999999999999,"fz":846.5820000000001},"case":0},{"id":22,"at":{"on":"member","id":15},"kind":{"kind":"dist","w1":-749.02,"w2":-871.108,"dir":"y"},"case":0},{"id":23,"at":{"on":"member","id":15},"kind":{"kind":"concentrated","f":730.576,"dir":"z","at":0.533836},"case":0},{"id":24,"at":{"on":"body"},"kind":{"kind":"gravity","gx":0.0,"gy":-9.81,"gz":1.83292},"case":0}],"mesh":{"size":0.0,"order":2,"min_angle":25.0,"refine":[],"layers":0},"cases":[],"combos":[],"steps":[],"contacts":[],"next":25}"#).unwrap();
        let Err(e) = crate::space::solve(&m) else { panic!("a mechanism") };
        assert!(e.contains("can move without resistance"), "{e}");
    }

    /// 0.11.1: sets, reference points and springs. Random edits on a meshed solid (good and bad
    /// values, missing ids) never panic, a refused edit changes nothing, every model stays valid
    /// and round-trips through its file; deleting a point takes its springs, supports and loads.
    #[test]
    fn random_setup_edits_keep_the_model_valid() {
        use crate::model::{Coupling, NamedSet, RefPoint, Spring};
        let mut r = Rng(0x5e7_0b0b_cafe);
        let mut d = Doc::new(Model::new(Analysis::Solid));
        let mut ms = crate::solids::tet::grid([3, 2, 2], 1, |q| [q[0], 0.5 * q[1], 0.5 * q[2]]).unwrap();
        for (i, f) in ms.faces.iter_mut().enumerate() {
            f.name = format!("Body1/F2:f{i}");
        }
        d.m.volume = Some(Box::new(ms));
        let nf = d.m.volume.as_ref().unwrap().faces.len();
        for _ in 0..400 {
            let refs: Vec<u32> = d.m.refs.iter().map(|x| x.id).collect();
            let sets: Vec<u32> = d.m.sets.iter().map(|x| x.id).collect();
            let pick = |r: &mut Rng, v: &[u32]| if v.is_empty() || r.below(6) == 0 { r.below(500) as u32 } else { v[r.below(v.len())] };
            let face = |r: &mut Rng| Target::Face { face: r.below(nf + 1) as u32 };
            let op = match r.below(9) {
                0 => Op::Add { item: Item::Set(NamedSet { name: ["", "A", "B", "a"][r.below(4)].into(), faces: (0..r.below(3)).map(|k| if r.below(5) == 0 { String::new() } else { format!("Body1/F2:f{}", (k + r.below(nf)) % nf) }).collect(), ..Default::default() }) },
                1 => { let on = if r.below(2) == 0 { face(&mut r) } else { Target::Set { id: pick(&mut r, &sets) } }; Op::Add { item: Item::Ref(RefPoint { id: 0, name: String::new(), at: [r.f(-1.0, 2.0), if r.below(20) == 0 { f64::NAN } else { 0.2 }, 0.1], on, coupling: if r.below(2) == 0 { Coupling::Rigid } else { Coupling::Distributing } }) } }
                2 => { let (a, b) = (pick(&mut r, &refs), if r.below(2) == 0 { 0 } else { pick(&mut r, &refs) }); Op::Add { item: Item::Spring(Spring { id: 0, name: String::new(), a, b, k: [r.f(-10.0, 1e6), r.f(0.0, 1e3), 0.0, 0.0, 0.0, r.f(0.0, 10.0)], c: [r.f(0.0, 5.0), 0.0, 0.0, 0.0, 0.0, 0.0] }) } }
                3 => Op::Add { item: Item::Support(Support { id: 0, at: Target::Ref { id: pick(&mut r, &refs) }, kind: [SupportKind::Fixed, SupportKind::Pinned, SupportKind::Roller, SupportKind::Hold { x: false, y: false, z: false, rx: r.below(2) == 0, ry: false, rz: true }][r.below(4)].clone() }) },
                4 => Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Ref { id: pick(&mut r, &refs) }, kind: [LoadKind::Force { fx: 1.0, fy: 2.0, fz: 3.0 }, LoadKind::Moment { m: 1.0, mx: 0.0, my: 0.0 }, LoadKind::Mass { m: r.f(-1.0, 5.0), inertia: [r.f(-0.1, 1.0), 0.0, 0.0], offset: [0.1, 0.0, 0.0] }, LoadKind::Pressure { p: 1.0 }][r.below(4)].clone() }) },
                5 => Op::Add { item: Item::Load(Load { case: 0, id: 0, at: Target::Set { id: pick(&mut r, &sets) }, kind: [LoadKind::Pressure { p: 1e3 }, LoadKind::Traction { fx: 0.0, fy: -1.0, fz: 0.0, total: true }, LoadKind::Force { fx: 1.0, fy: 0.0, fz: 0.0 }][r.below(3)].clone() }) },
                6 => Op::Add { item: Item::Support(Support { id: 0, at: Target::Set { id: pick(&mut r, &sets) }, kind: SupportKind::Fixed }) },
                7 => match d.m.refs.first().cloned() {
                    Some(mut x) => {
                        x.at[0] = if r.below(4) == 0 { f64::INFINITY } else { r.f(-1.0, 1.0) };
                        Op::Set { item: Item::Ref(x) }
                    }
                    None => Op::Delete { ids: vec![pick(&mut r, &sets)] },
                },
                _ => Op::Delete { ids: vec![pick(&mut r, &refs), pick(&mut r, &sets)] },
            };
            let before = d.m.clone();
            match d.apply(op) {
                Ok(_) => d.m.check().expect("valid after an edit"),
                Err(e) => {
                    assert!(!e.is_empty());
                    assert_eq!(d.m, before, "a refused edit changed nothing");
                }
            }
            let (back, warn) = model::from_json(&model::to_json(&d.m)).unwrap();
            assert_eq!(back, d.m, "round-trips: {warn:?}");
            assert!(d.m.springs.iter().all(|s| d.m.refs.iter().any(|x| x.id == s.a)), "springs go with their points");
            let gone = |t: &Target| matches!(t, Target::Ref { id } if !d.m.refs.iter().any(|x| x.id == *id));
            assert!(!d.m.loads.iter().any(|l| gone(&l.at)) && !d.m.supports.iter().any(|s| gone(&s.at)), "what was on a deleted point goes with it");
        }
        assert!(!d.m.refs.is_empty() || !d.m.sets.is_empty(), "some edits were taken");
    }
}
