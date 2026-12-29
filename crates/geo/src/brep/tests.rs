use super::build::*;
use crate::basics::Frame;

#[test]
fn every_row_of_the_report_passes() {
    let rows = super::verify::brep_verification();
    let mut bad = vec![];
    for r in &rows {
        eprintln!("{:<60} | {:<70} | {:>14.6e} {:>14.6e} err {:.1e} tol {:.0e} {}", r.name, r.quantity, r.expected, r.got, r.error(), r.tolerance, if r.pass() { "" } else { "FAIL" });
        if !r.pass() {
            bad.push(format!("{}: {} gave {} against {}", r.name, r.quantity, r.got, r.expected));
        }
    }
    eprintln!("{} rows", rows.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn primitives_are_valid_and_refuse_bad_sizes() {
    let f = Frame::WORLD;
    for s in [cuboid(&f, 1.0, 2.0, 3.0, "b"), cylinder(&f, 1.0, 2.0, "c"), cone(&f, 1.0, 0.0, 2.0, "c"), cone(&f, 1.0, 0.5, 2.0, "c"), sphere(&f, 1.0, "s"), torus(&f, 2.0, 0.5, "t")] {
        let s = s.unwrap();
        assert!(s.check().is_empty(), "{:?}", s.check());
    }
    assert!(cuboid(&f, 0.0, 1.0, 1.0, "b").is_err());
    assert!(torus(&f, 0.5, 1.0, "t").is_err());
    assert!(sphere(&f, -1.0, "s").is_err());
}

fn ellipse_region(c: (f64, f64), a: f64, b: f64) -> crate::sketch::Region {
    let mut sk = crate::sketch::Sketch::new();
    sk.ellipse(crate::basics::v2(c.0, c.1), crate::basics::v2(c.0 + a, c.1), b);
    crate::sketch::regions(&sk).into_iter().find(|r| r.material).unwrap()
}

#[test]
fn nurbs_faces_prism_and_revolve() {
    use std::f64::consts::PI;
    let (a, b, h) = (0.05, 0.03, 0.02);
    let s = extrude_region(&Frame::WORLD, &ellipse_region((0.0, 0.0), a, b), h, "e").unwrap();
    assert!(s.check().is_empty(), "{:?}", s.check());
    let m = s.mass().unwrap();
    eprintln!("ellipse prism: vol err {:.2e}", (m.volume - PI * a * b * h).abs() / (PI * a * b * h));
    assert!((m.volume - PI * a * b * h).abs() <= 1e-9 * PI * a * b * h);
    let r = revolve_region(&Frame::WORLD, &ellipse_region((0.1, 0.0), a, b), crate::basics::v2(0.0, 0.0), crate::basics::v2(0.0, 1.0), "r").unwrap();
    assert!(r.check().is_empty(), "{:?}", r.check());
    let v = 2.0 * PI * 0.1 * PI * a * b;
    let m = r.mass().unwrap();
    eprintln!("revolved ellipse: vol err {:.2e}, counts {:?}", (m.volume - v).abs() / v, r.counts());
    assert!((m.volume - v).abs() <= 1e-9 * v);
    for s in [&s, &r] {
        let back = &super::step::read_solids(&super::step::to_step(s, "n")).unwrap()[0];
        assert_eq!(back.counts(), s.counts());
        assert!((back.mass().unwrap().volume - s.mass().unwrap().volume).abs() <= 1e-12 * s.mass().unwrap().volume);
        let mesh = s.mesh(5e-4, 0.5).unwrap();
        assert!(mesh.watertight());
        eprintln!("mesh {} tris, vol err {:.2e}", mesh.tris.len(), (mesh.volume() - s.mass().unwrap().volume).abs() / s.mass().unwrap().volume);
    }
}

#[test]
fn profiles_that_cannot_be_built_are_refused() {
    let f = Frame::WORLD;
    let y = crate::basics::v2(0.0, 1.0);
    // A rectangle across the axis.
    let mut sk = crate::sketch::Sketch::new();
    let p = [(-0.01, 0.0), (0.02, 0.0), (0.02, 0.01), (-0.01, 0.01)].map(|(x, z)| crate::basics::v2(x, z));
    for i in 0..4 {
        sk.line(p[i], p[(i + 1) % 4]);
    }
    let reg = crate::sketch::regions(&sk).into_iter().find(|r| r.material).unwrap();
    assert!(revolve_region(&f, &reg, crate::basics::v2(0.0, 0.0), y, "r").unwrap_err().contains("crosses"));
    assert!(extrude_region(&f, &reg, -1.0, "e").is_err());
    // An open profile.
    let open = Profile::polygon(&f, &[crate::basics::v2(0.0, 0.0), crate::basics::v2(1.0, 0.0), crate::basics::v2(1.0, 1.0)], &["a", "b", "c"]);
    let mut broken = open.clone();
    broken.loops[0].pop();
    assert!(prism(&broken, 1.0, "p", "s", "e").is_err());
}

#[test]
fn part21_text_is_read_as_the_standard_writes_it() {
    let src = "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n/* a comment */ #1 = CARTESIAN_POINT ( 'it''s', ( 1., -2.5E-3, 3 ) ) ;\n#2=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));\n#3=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-09),#2,'a','b');\nENDSEC;\nEND-ISO-10303-21;\n";
    let m = super::step::parse(src).unwrap();
    let p = m[&1].part("CARTESIAN_POINT").unwrap();
    assert_eq!(p[0].text(), Some("it's"));
    let c = p[1].list().unwrap();
    assert_eq!((c[0].num(), c[1].num(), c[2].num()), (Some(1.0), Some(-2.5e-3), Some(3.0)));
    assert_eq!(m[&2].parts.len(), 3);
    assert_eq!(m[&2].part("SI_UNIT").unwrap()[1], super::step::Param::Enum("METRE".into()));
    assert_eq!(m[&3].part("UNCERTAINTY_MEASURE_WITH_UNIT").unwrap()[0].num(), Some(1e-9));
}


#[test]
fn step_files_in_millimetres_or_metres_read_back_in_metres() {
    let s = cylinder(&Frame::WORLD, 0.01, 0.02, "c").unwrap();
    let v = s.mass().unwrap().volume;
    for mm in [true, false] {
        let text = super::step::to_step_in(&s, "c", mm);
        assert_eq!(text.contains(".MILLI.,.METRE."), mm);
        let b = &super::step::read_solids(&text).unwrap()[0];
        assert!(b.check().is_empty());
        assert!((b.mass().unwrap().volume - v).abs() <= 1e-12 * v);
    }
    // A curve given with its parameter-space curves is read by its curve in space.
    let plain = super::step::to_step(&s, "c");
    let k = plain.find("=LINE(").unwrap();
    let id = &plain[plain[..k].rfind('#').unwrap()..k];
    let text = plain.replacen(&format!("{id}=LINE("), &format!("{id}=SURFACE_CURVE('',#9999,(),.CURVE_3D.);\n#9999=LINE("), 1);
    assert!(text.contains("SURFACE_CURVE"));
    let b = &super::step::read_solids(&text).unwrap()[0];
    assert!((b.mass().unwrap().volume - v).abs() <= 1e-12 * v);
}
