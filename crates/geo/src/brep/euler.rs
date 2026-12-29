//! The Euler operators on the half-edge structure, after M. Mäntylä, *An Introduction to Solid
//! Modeling* (1988), ch. 9 (the operators and the Euler–Poincaré formula) and ch. 11 (their
//! low-level forms on half-edges). Each changes the counts of V − E + F − R = 2(S − H) so that
//! the formula still holds:
//!
//! | operator | does | V | E | F | R | S | H |
//! |---|---|---|---|---|---|---|---|
//! | `mvfs` | a new solid of one vertex, one face | +1 | | +1 | | +1 | |
//! | `mev` | splits a vertex with a new edge (a new vertex) | +1 | +1 | | | | |
//! | `mef` | joins two vertices of a loop by a new edge, splitting the face | | +1 | +1 | | | |
//! | `kemr` | removes an edge whose two sides are in one loop, leaving a ring | | −1 | | +1 | | |
//! | `kfmrh` | puts a face's loop into another face as a ring (a through hole) | | | −1 | +1 | | +1 |
//!
//! and their inverses `kvfs`, `kev`, `kef`, `mekr`, `mfkrh`. Geometry is not touched here:
//! a new vertex gets its point, new edges and faces get no curve or surface until the caller
//! gives them one.

use super::{Edge, EId, FId, Face, HId, HalfEdge, LId, Loop, Name, Solid, VId, Vertex};
use crate::basics::Point3;

fn push<T>(v: &mut Vec<Option<T>>, x: T) -> usize {
    v.push(Some(x));
    v.len() - 1
}

impl Solid {
    fn new_edge(&mut self) -> EId {
        push(&mut self.edges, Edge { he: [0, 0], curve: None, name: Name::default() })
    }
    fn new_face(&mut self) -> FId {
        push(&mut self.faces, Face { loops: vec![], surface: None, sense: true, name: Name::default() })
    }
    /// A half-edge of edge `e` starting at `v`, put just before `at` in its loop; or `at` itself
    /// when it is the lone half-edge of a one-vertex loop (Mäntylä's `addhe`).
    fn add_he(&mut self, e: EId, v: VId, at: HId) -> HId {
        if self.h(at).edge.is_none() {
            let h = self.hm(at);
            h.edge = Some(e);
            h.origin = v;
            return at;
        }
        let (prev, lp) = (self.h(at).prev, self.h(at).lp);
        let n = push(&mut self.hes, HalfEdge { origin: v, edge: Some(e), next: at, prev, lp });
        self.hm(prev).next = n;
        self.hm(at).prev = n;
        n
    }
    /// Takes h out of its loop (`delhe`): a loop left empty keeps h as its lone half-edge, with no
    /// edge. Returns a half-edge still in the loop.
    fn del_he(&mut self, h: HId) -> HId {
        let (p, n) = (self.h(h).prev, self.h(h).next);
        if n == h {
            self.hm(h).edge = None;
            return h;
        }
        self.hm(p).next = n;
        self.hm(n).prev = p;
        let lp = self.h(h).lp;
        self.hes[h] = None;
        if self.l(lp).he == h {
            self.loops[lp].as_mut().unwrap().he = p;
        }
        p
    }
    /// Gives every half-edge of the ring through `start` the loop `l`, and `l` that half-edge.
    fn claim(&mut self, start: HId, l: LId) {
        let mut h = start;
        for _ in 0..=self.hes.len() {
            self.hm(h).lp = l;
            h = self.h(h).next;
            if h == start {
                break;
            }
        }
        self.loops[l].as_mut().unwrap().he = start;
    }
    fn check_live(&self, hs: &[HId]) -> Result<(), String> {
        for &h in hs {
            if self.hes.get(h).and_then(|x| x.as_ref()).is_none() {
                return Err(format!("half-edge {h} does not exist"));
            }
        }
        Ok(())
    }

    /// mvfs: a new shell of one vertex at p and one face whose loop is that vertex alone.
    /// Returns (the vertex, the face, its lone half-edge).
    pub fn mvfs(&mut self, p: Point3) -> (VId, FId, HId) {
        let v = push(&mut self.verts, Vertex { p });
        let f = self.new_face();
        let h = self.hes.len();
        let l = push(&mut self.loops, Loop { he: h, face: f });
        push(&mut self.hes, HalfEdge { origin: v, edge: None, next: h, prev: h, lp: l });
        self.fm(f).loops.push(l);
        (v, f, h)
    }

    /// kvfs: removes a shell that is one vertex and one face.
    pub fn kvfs(&mut self, f: FId) -> Result<(), String> {
        let fc = self.faces.get(f).and_then(|x| x.clone()).ok_or("no such face")?;
        let [l] = fc.loops[..] else { return Err("kvfs needs a face of one loop".into()) };
        let h = self.l(l).he;
        if self.h(h).edge.is_some() || self.h(h).next != h {
            return Err("kvfs needs a face that is one vertex".into());
        }
        if self.he_ids().any(|x| x != h && self.h(x).origin == self.h(h).origin) {
            return Err("the vertex is used elsewhere".into());
        }
        let o = self.h(h).origin;
        self.verts[o] = None;
        self.hes[h] = None;
        self.loops[l] = None;
        self.faces[f] = None;
        Ok(())
    }

    /// mev: h1 and h2 start at the same vertex v. A new vertex at p and a new edge from v to it;
    /// the half-edges from h1 round v up to (not including) h2 move to the new vertex (h1 = h2:
    /// none move, and the edge is a strut into h1's face). Returns (the edge, the new vertex);
    /// the edge's `he[0]` runs from v to the new vertex.
    pub fn mev(&mut self, h1: HId, h2: HId, p: Point3) -> Result<(EId, VId), String> {
        self.check_live(&[h1, h2])?;
        let v = self.h(h1).origin;
        if self.h(h2).origin != v {
            return Err("mev: the two half-edges do not start at one vertex".into());
        }
        let nv = push(&mut self.verts, Vertex { p });
        let ne = self.new_edge();
        let mut h = h1;
        let mut n = 0;
        while h != h2 {
            self.hm(h).origin = nv;
            h = self.h(self.mate(h)).next;
            n += 1;
            if n > self.hes.len() {
                return Err("mev: h2 is not round the vertex of h1".into());
            }
        }
        let a = self.add_he(ne, v, h1);
        let b = self.add_he(ne, nv, h2);
        self.em(ne).he = [a, b];
        Ok((ne, nv))
    }

    /// kev: removes edge e and its vertex `kill` (the other end stays): the inverse of mev.
    pub fn kev(&mut self, e: EId, kill: VId) -> Result<(), String> {
        let [a, b] = self.edges.get(e).and_then(|x| x.as_ref()).ok_or("no such edge")?.he;
        let (h1, h2) = if self.h(a).origin == kill { (a, b) } else { (b, a) };
        if self.h(h1).origin != kill || self.h(h2).origin == kill {
            return Err("kev: the vertex is not one end of the edge, or the edge is closed".into());
        }
        let keep = self.h(h2).origin;
        // Round the killed vertex, from the half-edge after h2 back to h1.
        let mut h = self.h(h2).next;
        let mut n = 0;
        while h != h1 {
            self.hm(h).origin = keep;
            h = self.h(self.mate(h)).next;
            n += 1;
            if n > self.hes.len() {
                return Err("kev: the vertex is not manifold".into());
            }
        }
        self.del_he(h1);
        self.del_he(h2);
        self.edges[e] = None;
        self.verts[kill] = None;
        Ok(())
    }

    /// mef: h1 and h2 are in one loop. A new edge from h1's vertex to h2's splits the loop and
    /// its face: the half-edges from h1 up to (not including) h2 go to a new face. (h1 = h2 makes
    /// a closed edge at that vertex, and the new face is bounded by it alone.) Returns (the edge,
    /// the new face); `he[0]` runs from h1's vertex to h2's and stays in the old face.
    pub fn mef(&mut self, h1: HId, h2: HId) -> Result<(EId, FId), String> {
        self.check_live(&[h1, h2])?;
        let ol = self.h(h1).lp;
        if self.h(h2).lp != ol {
            return Err("mef: the two half-edges are not in one loop".into());
        }
        let nf = self.new_face();
        let nl = push(&mut self.loops, Loop { he: h1, face: nf });
        self.fm(nf).loops.push(nl);
        let ne = self.new_edge();
        let (v1, v2) = (self.h(h1).origin, self.h(h2).origin);
        let n1 = self.add_he(ne, v2, h1);
        let n2 = self.add_he(ne, v1, h2);
        let (p1, p2) = (self.h(n1).prev, self.h(n2).prev);
        self.hm(p1).next = n2;
        self.hm(p2).next = n1;
        self.hm(n1).prev = p2;
        self.hm(n2).prev = p1;
        self.claim(n1, nl);
        self.claim(n2, ol);
        self.em(ne).he = [n2, n1];
        Ok((ne, nf))
    }

    /// kef: removes an edge between two faces, joining them: the face other than `keep` goes and
    /// its loops move to `keep`. The inverse of mef.
    pub fn kef(&mut self, e: EId, keep: FId) -> Result<(), String> {
        let [a, b] = self.edges.get(e).and_then(|x| x.as_ref()).ok_or("no such edge")?.he;
        let (h1, h2) = if self.face_of(a) == keep { (a, b) } else { (b, a) };
        let (l1, l2) = (self.h(h1).lp, self.h(h2).lp);
        let (f1, f2) = (self.l(l1).face, self.l(l2).face);
        if f1 != keep || f1 == f2 {
            return Err("kef: the edge does not lie between this face and another".into());
        }
        let others: Vec<LId> = self.f(f2).loops.iter().copied().filter(|&l| l != l2).collect();
        for l in others {
            self.loops[l].as_mut().unwrap().face = f1;
            self.fm(f1).loops.push(l);
        }
        let (pa, pb) = (self.h(h1).prev, self.h(h2).prev);
        self.hm(pa).next = h2;
        self.hm(pb).next = h1;
        self.hm(h1).prev = pb;
        self.hm(h2).prev = pa;
        self.claim(h1, l1);
        self.del_he(h1);
        let head = self.del_he(h2);
        self.loops[l1].as_mut().unwrap().he = head;
        self.loops[l2] = None;
        self.faces[f2] = None;
        self.edges[e] = None;
        Ok(())
    }

    /// kemr: removes an edge whose two half-edges are in one loop; the loop splits in two and
    /// the part on the side of `ring_side` becomes a new ring of the same face. Returns that loop.
    pub fn kemr(&mut self, e: EId, ring_side: HId) -> Result<LId, String> {
        let [a, b] = self.edges.get(e).and_then(|x| x.as_ref()).ok_or("no such edge")?.he;
        let (h1, h2) = if ring_side == b { (a, b) } else if ring_side == a { (b, a) } else { return Err("kemr: the half-edge is not of this edge".into()) };
        let ol = self.h(h1).lp;
        if self.h(h2).lp != ol {
            return Err("kemr: the edge's two sides are not in one loop".into());
        }
        let face = self.l(ol).face;
        let nl = push(&mut self.loops, Loop { he: h2, face });
        let h3 = self.h(h1).next;
        let h2n = self.h(h2).next;
        self.hm(h1).next = h2n;
        self.hm(h2n).prev = h1;
        self.hm(h2).next = h3;
        self.hm(h3).prev = h2;
        self.claim(h2, nl);
        self.claim(h1, ol);
        let r1 = self.del_he(h1);
        let r2 = self.del_he(h2);
        self.loops[ol].as_mut().unwrap().he = r1;
        self.loops[nl].as_mut().unwrap().he = r2;
        self.edges[e] = None;
        self.fm(face).loops.push(nl);
        Ok(nl)
    }

    /// mekr: h1 and h2 are in two loops of one face; a new edge from h1's vertex to h2's joins
    /// them into one (h1's): the inverse of kemr. Returns the edge (`he[0]` from h1's vertex).
    pub fn mekr(&mut self, h1: HId, h2: HId) -> Result<EId, String> {
        self.check_live(&[h1, h2])?;
        let (l1, l2) = (self.h(h1).lp, self.h(h2).lp);
        let f = self.l(l1).face;
        if l1 == l2 || self.l(l2).face != f {
            return Err("mekr: the half-edges are not in two loops of one face".into());
        }
        let ne = self.new_edge();
        let (v1, v2) = (self.h(h1).origin, self.h(h2).origin);
        // … → n1 → h2 → … → n2 → h1 → …; a lone vertex half-edge is used as n1 or n2 itself.
        let n1 = self.add_he(ne, v1, h1);
        let n2 = self.add_he(ne, v2, h2);
        self.hm(n1).next = h2;
        self.hm(h2).prev = n1;
        self.hm(n2).next = h1;
        self.hm(h1).prev = n2;
        self.claim(h1, l1);
        self.loops[l2] = None;
        let fc = self.fm(f);
        fc.loops.retain(|&l| l != l2);
        if fc.loops.first() != Some(&l1) {
            fc.loops.retain(|&l| l != l1);
            fc.loops.insert(0, l1);
        }
        self.em(ne).he = [n1, n2];
        Ok(ne)
    }

    /// kfmrh: the face `kill` (of one loop) goes, its loop becoming a ring of `keep`: two shells'
    /// faces made one with a hole through, or a hole made through a shell.
    pub fn kfmrh(&mut self, keep: FId, kill: FId) -> Result<(), String> {
        if keep == kill || self.faces.get(kill).and_then(|x| x.as_ref()).is_none() || self.faces.get(keep).and_then(|x| x.as_ref()).is_none() {
            return Err("kfmrh needs two faces".into());
        }
        let ls = self.f(kill).loops.clone();
        let [l] = ls[..] else { return Err("kfmrh: the face to go has more than one loop".into()) };
        self.loops[l].as_mut().unwrap().face = keep;
        self.fm(keep).loops.push(l);
        self.faces[kill] = None;
        Ok(())
    }

    /// mfkrh: a ring of face f becomes a face of its own: the inverse of kfmrh.
    pub fn mfkrh(&mut self, f: FId, ring: LId) -> Result<FId, String> {
        let fc = self.faces.get(f).and_then(|x| x.as_ref()).ok_or("no such face")?;
        if fc.loops.first() == Some(&ring) || !fc.loops.contains(&ring) {
            return Err("mfkrh: the loop is not a ring of the face".into());
        }
        let nf = self.new_face();
        self.fm(f).loops.retain(|&l| l != ring);
        self.fm(nf).loops.push(ring);
        self.loops[ring].as_mut().unwrap().face = nf;
        Ok(nf)
    }
}
