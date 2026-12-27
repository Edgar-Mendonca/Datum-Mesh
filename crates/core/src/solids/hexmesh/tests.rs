use super::corpus::{self, circle, extrude, poly};
use super::*;

fn square() -> Topo {
    extrude("Cube", &[poly(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])], 1.0)
}

#[test]
fn a_unit_cube_of_2_by_3_by_4_intervals_is_24_bricks_of_a_24th() {
    // Edges 0–3 go round the bottom (x, y, x, y), 8–11 up.
    let t = square();
    let ask = Ask { size: 0.5, order: 1, seeds: vec![(0, Seed::Count(2)), (1, Seed::Count(3)), (8, Seed::Count(4))] };
    let m = mesh(&t, &ask).unwrap();
    assert_eq!((m.mesh.tets.len(), m.mesh.nodes.len()), (24, 60), "{}", m.method);
    for el in &m.mesh.tets {
        let xyz: Vec<P> = el.iter().map(|&n| m.mesh.nodes[n as usize]).collect();
        assert!((crate::solids::hex::volume(&xyz) - 1.0 / 24.0).abs() < 1e-14);
    }
    assert!(m.method.contains("mapped as a block"), "{}", m.method);
    // Opposite edges took the counts: 2 along x, 3 along y, 4 up, everywhere.
    assert_eq!(m.counts, vec![2, 3, 2, 3, 2, 3, 2, 3, 4, 4, 4, 4]);
    // Six named faces, each all of one side of the cube.
    assert_eq!(m.mesh.faces.len(), 6);
    let r = crate::solids::quality::report(&m.mesh);
    assert_eq!((r.open_edges, r.nonmanifold, r.duplicate, r.unused, r.inverted), (0, 0, 0, 0, 0));
    assert!((r.volume_error.unwrap()).abs() < 1e-14);
}

#[test]
fn locked_counts_of_3_and_4_on_opposite_edges_are_refused_naming_both() {
    let t = square();
    let ask = Ask { size: 0.5, order: 1, seeds: vec![(0, Seed::Count(3)), (2, Seed::Count(4))] };
    let e = mesh(&t, &ask).unwrap_err();
    assert!(e.contains("Cube/e0 at 3") && e.contains("Cube/e2 at 4"), "{e}");
}

#[test]
fn twenty_node_bricks_put_their_mid_side_nodes_on_the_true_circle() {
    // A cylinder of radius 10 mm: every surface node of its round side on the circle.
    let t = extrude("Cyl", &[circle([0.0, 0.0], 0.01)], 0.03);
    let m = mesh(&t, &Ask { size: 0.004, order: 2, seeds: vec![] }).unwrap();
    assert!(m.mesh.hex && m.mesh.order == 2);
    let side = m.mesh.faces.iter().position(|f| f.name == "Cyl/side0").unwrap();
    let mut n = 0;
    for &(e, k) in &m.mesh.faces[side].facets {
        for i in m.mesh.facet(e as usize, k as usize) {
            let p = m.mesh.nodes[i as usize];
            assert!(((p[0] * p[0] + p[1] * p[1]).sqrt() - 0.01).abs() < 1e-12);
            n += 1;
        }
    }
    assert!(n > 0);
    let r = crate::solids::quality::report(&m.mesh);
    // The volume of the true cylinder, within the error of curved 20-node sides.
    assert!(r.volume_error.unwrap().abs() < 1e-4, "{:?}", r.volume_error);
}

#[test]
fn every_solid_of_the_corpus_meshes_or_is_refused_as_it_should_and_twice_the_same() {
    for c in corpus::corpus() {
        for order in [1u8, 2] {
            let ask = Ask { size: c.size, order, seeds: vec![] };
            let r = mesh(&c.solid, &ask);
            match (&r, c.meshes) {
                (Ok(m), true) => {
                    let q = crate::solids::quality::report(&m.mesh);
                    assert_eq!((q.inverted, q.duplicate, q.nonmanifold, q.unused, q.open_edges), (0, 0, 0, 0, 0), "{}", c.id);
                    assert!(q.metrics[0].min > 0.3, "{} order {order}: scaled Jacobian {}", c.id, q.metrics[0].min);
                    let tol = if order == 2 { 1e-4 } else { 0.02 };
                    assert!(q.volume_error.unwrap().abs() < tol, "{} order {order}: volume off by {:?} ({})", c.id, q.volume_error, m.method);
                    // Every face of the solid is a face of the mesh.
                    assert_eq!(m.mesh.faces.len(), c.solid.faces.len(), "{}: {:?}", c.id, m.mesh.faces.iter().map(|f| &f.name).collect::<Vec<_>>());
                    eprintln!("{} order {order}: {} elements, {} nodes, SJ min {:.4}, volume error {:.2e}: {}", c.id, m.mesh.tets.len(), m.mesh.nodes.len(), q.metrics[0].min, q.volume_error.unwrap(), m.method);
                    let again = mesh(&c.solid, &ask).unwrap();
                    assert!(again.mesh.nodes == m.mesh.nodes && again.mesh.tets == m.mesh.tets, "{}: not the same twice", c.id);
                }
                (Err(e), false) => { eprintln!("{}: {e}", c.id); assert!(e.contains("tetrahedra"), "{}: {e}", c.id) }
                (Ok(m), false) => panic!("{} should be refused, but was meshed: {}", c.id, m.method),
                (Err(e), true) => panic!("{} order {order} should mesh: {e}", c.id),
            }
        }
    }
}
