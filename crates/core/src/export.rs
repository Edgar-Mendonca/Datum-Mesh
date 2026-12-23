//! Results written out (0.10.21): every node's values as CSV, for a spreadsheet or Datum Plot, and
//! the mesh with its values as a VTU file (the open VTK XML unstructured grid, ASCII), which free
//! open viewers read. Frames give one row per station along each member. Values are in SI base
//! units (m, N, Pa, K, W), as the engine keeps them; the first line of a CSV says so.

use crate::model::Model;
use crate::Results;
use std::fmt::Write;

/// The two kinds of file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Csv,
    Vtu,
}

/// Nodes, their values and the cells joining them, whatever the analysis.
struct Grid {
    points: Vec<[f64; 3]>,
    /// Point data: a name and one value per point.
    data: Vec<(String, Vec<f64>)>,
    /// Displacements, when the results move.
    disp: Option<Vec<[f64; 3]>>,
    /// Cells: VTK type and node indices.
    cells: Vec<(u8, Vec<u32>)>,
    /// Cell data: a name and one value per cell.
    cell_data: Vec<(String, Vec<f64>)>,
}

/// A shortest exact decimal for a value (Rust's `{}` round-trips an f64).
fn num(v: f64) -> String {
    if v.is_finite() {
        format!("{v}")
    } else {
        "nan".into()
    }
}

fn grid(m: &Model, r: &Results) -> Grid {
    match r {
        Results::Plane(p) => {
            let points = p.mesh.nodes.iter().map(|q| [q[0], q[1], 0.0]).collect();
            let disp = Some(p.disp.iter().map(|d| [d[0], d[1], 0.0]).collect());
            let cells = p.mesh.tris.iter().map(|t| (if t.len() == 6 { 22 } else { 5 }, t.clone())).collect();
            let data = p.fields.iter().filter(|f| !f.key.starts_with('u')).map(|f| (f.key.to_string(), f.v.clone())).collect();
            let cell_data = p.elem.iter().map(|f| (format!("{}_element", f.key), f.v.clone())).collect();
            Grid { points, data, disp, cells, cell_data }
        }
        Results::Heat(h) => {
            let points = h.mesh.nodes.iter().map(|q| [q[0], q[1], 0.0]).collect();
            let cells = h.mesh.tris.iter().map(|t| (if t.len() == 6 { 22 } else { 5 }, t.clone())).collect();
            let data = h.fields.iter().map(|f| (f.key.to_string(), f.v.clone())).collect();
            let cell_data = h.elem.iter().map(|f| (format!("{}_element", f.key), f.v.clone())).collect();
            Grid { points, data, disp: None, cells, cell_data }
        }
        Results::Solid(s) => {
            let v = &s.volume;
            if v.nodes.is_empty() {
                // No volume kept: the surface, as drawn.
                let data = s.fields.iter().filter(|f| !f.key.starts_with('u')).map(|f| (f.key.to_string(), f.v.clone())).collect();
                Grid { points: s.surface.nodes.clone(), data, disp: Some(s.disp.clone()), cells: s.surface.tris.iter().map(|t| (5, t.to_vec())).collect(), cell_data: vec![] }
            } else {
                let data = s.fields.iter().zip(&v.v).filter(|(f, _)| !f.key.starts_with('u')).map(|(f, x)| (f.key.to_string(), x.clone())).collect();
                Grid { points: v.nodes.clone(), data, disp: Some(v.disp.clone()), cells: v.tets.iter().map(|t| (10, t.to_vec())).collect(), cell_data: vec![] }
            }
        }
        Results::SolidHeat(s) => {
            let v = &s.volume;
            if v.nodes.is_empty() {
                let data = s.fields.iter().map(|f| (f.key.to_string(), f.v.clone())).collect();
                Grid { points: s.surface.nodes.clone(), data, disp: None, cells: s.surface.tris.iter().map(|t| (5, t.to_vec())).collect(), cell_data: vec![] }
            } else {
                let data = s.fields.iter().zip(&v.v).map(|(f, x)| (f.key.to_string(), x.clone())).collect();
                Grid { points: v.nodes.clone(), data, disp: None, cells: v.tets.iter().map(|t| (10, t.to_vec())).collect(), cell_data: vec![] }
            }
        }
        Results::Frame(_) | Results::Space(_) => members_grid(m, r),
    }
}

/// Frames: each member a polyline through its stations, with the forces there.
fn members_grid(m: &Model, r: &Results) -> Grid {
    let at = |id: u32| m.nodes.iter().find(|n| n.id == id).map(|n| [n.x, n.y, n.z]).unwrap_or_default();
    let mut g = Grid { points: vec![], data: vec![], disp: Some(vec![]), cells: vec![], cell_data: vec![] };
    let names: &[&str] = match r {
        Results::Frame(_) => &["n", "v", "m"],
        _ => &["n", "vy", "vz", "t", "my", "mz"],
    };
    g.data = names.iter().map(|k| (k.to_string(), vec![])).collect();
    let add = |id: u32, x: &[f64], d: Vec<[f64; 3]>, vals: Vec<&Vec<f64>>, g: &mut Grid| {
        let Some(mb) = m.members.iter().find(|x| x.id == id) else { return };
        let (a, b) = (at(mb.a), at(mb.b));
        let len = x.last().copied().unwrap_or(1.0).max(1e-300);
        let first = g.points.len() as u32;
        for (i, &s) in x.iter().enumerate() {
            let t = s / len;
            g.points.push([0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t));
            if let Some(dd) = g.disp.as_mut() {
                dd.push(d.get(i).copied().unwrap_or_default());
            }
            for (k, v) in vals.iter().enumerate() {
                g.data[k].1.push(v.get(i).copied().unwrap_or(f64::NAN));
            }
        }
        for i in 1..x.len() as u32 {
            g.cells.push((3, vec![first + i - 1, first + i]));
        }
    };
    match r {
        Results::Frame(f) => {
            for mr in &f.members {
                add(mr.id, &mr.x, mr.d.iter().map(|p| [p[0], p[1], 0.0]).collect(), vec![&mr.n, &mr.v, &mr.m], &mut g);
            }
        }
        Results::Space(s) => {
            for mr in &s.members {
                add(mr.id, &mr.x, mr.d.clone(), vec![&mr.n, &mr.vy, &mr.vz, &mr.t, &mr.my, &mr.mz], &mut g);
            }
        }
        _ => {}
    }
    g
}

/// Every node with its place, its movement and each value; frames, every station of every member.
pub fn csv(m: &Model, r: &Results) -> String {
    let mut s = String::from("# Datum Mesh results, SI units (m, N, Pa, K, W)\n");
    if let Results::Frame(f) = r {
        s += "member,x,n,v,m,dx,dy\n";
        for mr in &f.members {
            for i in 0..mr.x.len() {
                let d = mr.d.get(i).copied().unwrap_or_default();
                let _ = writeln!(s, "{},{},{},{},{},{},{}", mr.id, num(mr.x[i]), num(mr.n[i]), num(mr.v[i]), num(mr.m[i]), num(d[0]), num(d[1]));
            }
        }
        return s;
    }
    if let Results::Space(f) = r {
        s += "member,x,n,vy,vz,t,my,mz,dx,dy,dz\n";
        for mr in &f.members {
            for i in 0..mr.x.len() {
                let d = mr.d.get(i).copied().unwrap_or_default();
                let v = [&mr.n, &mr.vy, &mr.vz, &mr.t, &mr.my, &mr.mz].map(|c| num(c.get(i).copied().unwrap_or(f64::NAN)));
                let _ = writeln!(s, "{},{},{},{},{},{}", mr.id, num(mr.x[i]), v.join(","), num(d[0]), num(d[1]), num(d[2]));
            }
        }
        return s;
    }
    let g = grid(m, r);
    s += "node,x,y,z";
    if g.disp.is_some() {
        s += ",ux,uy,uz";
    }
    for (k, _) in &g.data {
        s += ",";
        s += k;
    }
    s += "\n";
    for (i, p) in g.points.iter().enumerate() {
        let _ = write!(s, "{},{},{},{}", i + 1, num(p[0]), num(p[1]), num(p[2]));
        if let Some(d) = &g.disp {
            let _ = write!(s, ",{},{},{}", num(d[i][0]), num(d[i][1]), num(d[i][2]));
        }
        for (_, v) in &g.data {
            let _ = write!(s, ",{}", num(v[i]));
        }
        s += "\n";
    }
    s
}

/// The mesh and its values as a VTU file (VTK XML unstructured grid, ASCII).
pub fn vtu(m: &Model, r: &Results) -> String {
    let g = grid(m, r);
    let mut s = String::new();
    let _ = writeln!(s, "<?xml version=\"1.0\"?>\n<!-- Datum Mesh results, SI units (m, N, Pa, K, W) -->\n<VTKFile type=\"UnstructuredGrid\" version=\"1.0\" byte_order=\"LittleEndian\">\n<UnstructuredGrid>\n<Piece NumberOfPoints=\"{}\" NumberOfCells=\"{}\">", g.points.len(), g.cells.len());
    let row = |s: &mut String, v: &mut dyn Iterator<Item = f64>| {
        for (i, x) in v.enumerate() {
            s.push_str(if i % 12 == 0 { "\n" } else { " " });
            s.push_str(&num(x));
        }
        s.push('\n');
    };
    s += "<PointData>";
    if let Some(d) = &g.disp {
        s += "\n<DataArray type=\"Float64\" Name=\"displacement\" NumberOfComponents=\"3\" format=\"ascii\">";
        row(&mut s, &mut d.iter().flatten().copied());
        s += "</DataArray>";
    }
    for (k, v) in &g.data {
        let _ = write!(s, "\n<DataArray type=\"Float64\" Name=\"{k}\" format=\"ascii\">");
        row(&mut s, &mut v.iter().copied());
        s += "</DataArray>";
    }
    s += "\n</PointData>\n<CellData>";
    for (k, v) in &g.cell_data {
        let _ = write!(s, "\n<DataArray type=\"Float64\" Name=\"{k}\" format=\"ascii\">");
        row(&mut s, &mut v.iter().copied());
        s += "</DataArray>";
    }
    s += "\n</CellData>\n<Points>\n<DataArray type=\"Float64\" NumberOfComponents=\"3\" format=\"ascii\">";
    row(&mut s, &mut g.points.iter().flatten().copied());
    s += "</DataArray>\n</Points>\n<Cells>\n<DataArray type=\"Int64\" Name=\"connectivity\" format=\"ascii\">";
    row(&mut s, &mut g.cells.iter().flat_map(|c| c.1.iter().map(|&n| n as f64)));
    s += "</DataArray>\n<DataArray type=\"Int64\" Name=\"offsets\" format=\"ascii\">";
    let mut off = 0usize;
    row(&mut s, &mut g.cells.iter().map(|c| {
        off += c.1.len();
        off as f64
    }));
    s += "</DataArray>\n<DataArray type=\"UInt8\" Name=\"types\" format=\"ascii\">";
    row(&mut s, &mut g.cells.iter().map(|c| c.0 as f64));
    s += "</DataArray>\n</Cells>\n</Piece>\n</UnstructuredGrid>\n</VTKFile>\n";
    s
}

/// The file's text in the format asked for.
pub fn write(m: &Model, r: &Results, f: Format) -> String {
    match f {
        Format::Csv => csv(m, r),
        Format::Vtu => vtu(m, r),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers of a CSV line after the first `skip` columns.
    fn cols(line: &str) -> Vec<f64> {
        line.split(',').map(|x| x.parse::<f64>().unwrap_or(f64::NAN)).collect()
    }

    #[test]
    fn a_parts_results_read_back_exactly_from_the_csv() {
        // Written and read back: one row per node, its place and every value as the engine has it.
        let m = crate::examples::get("bracket").unwrap();
        let Results::Plane(p) = crate::solve(&m).unwrap() else { panic!("a plane result") };
        let r = Results::Plane(p.clone());
        let text = csv(&m, &r);
        let mut lines = text.lines();
        assert!(lines.next().unwrap().contains("SI units"));
        let head: Vec<&str> = lines.next().unwrap().split(',').collect();
        assert_eq!(&head[..7], ["node", "x", "y", "z", "ux", "uy", "uz"]);
        let rows: Vec<Vec<f64>> = lines.map(cols).collect();
        assert_eq!(rows.len(), p.mesh.nodes.len());
        let vm = head.iter().position(|h| *h == "vm").unwrap();
        let f = p.fields.iter().find(|f| f.key == "vm").unwrap();
        for (i, row) in rows.iter().enumerate() {
            assert_eq!([row[1], row[2], row[4], row[5]], [p.mesh.nodes[i][0], p.mesh.nodes[i][1], p.disp[i][0], p.disp[i][1]]);
            assert_eq!(row[vm], f.v[i], "node {}", i + 1);
        }
    }

    #[test]
    fn the_vtu_file_holds_the_mesh_and_its_values() {
        // The counts in the file agree with the mesh; offsets end at the connectivity's length;
        // 6-node triangles are VTK's quadratic triangles (22), corners first, as VTK orders them.
        let m = crate::examples::get("bracket").unwrap();
        let r = crate::solve(&m).unwrap();
        let Results::Plane(p) = &r else { panic!() };
        let x = vtu(&m, &r);
        assert!(x.contains(&format!("NumberOfPoints=\"{}\" NumberOfCells=\"{}\"", p.mesh.nodes.len(), p.mesh.tris.len())));
        let array = |name: &str| -> Vec<f64> {
            let i = x.find(&format!("Name=\"{name}\"")).unwrap();
            let body = &x[x[i..].find('>').unwrap() + i + 1..];
            body[..body.find("</DataArray>").unwrap()].split_whitespace().map(|v| v.parse().unwrap()).collect()
        };
        let conn = array("connectivity");
        let offs = array("offsets");
        assert_eq!(*offs.last().unwrap() as usize, conn.len());
        assert_eq!(conn.len(), p.mesh.tris.iter().map(|t| t.len()).sum::<usize>());
        assert!(array("types").iter().all(|&t| t == if p.mesh.order == 2 { 22.0 } else { 5.0 }));
        let vm = array("vm");
        assert_eq!(vm, p.fields.iter().find(|f| f.key == "vm").unwrap().v);
        assert_eq!(array("displacement").len(), 3 * p.mesh.nodes.len());
    }

    #[test]
    fn a_frame_writes_a_row_per_station() {
        // The portal frame: every station of every member, its forces as solved.
        let m = crate::examples::get("portal").unwrap();
        let r = crate::solve(&m).unwrap();
        let Results::Frame(f) = &r else { panic!() };
        let text = csv(&m, &r);
        let rows: Vec<Vec<f64>> = text.lines().skip(2).map(cols).collect();
        assert_eq!(rows.len(), f.members.iter().map(|x| x.x.len()).sum::<usize>());
        let mr = &f.members[0];
        assert_eq!(rows[mr.x.len() - 1][4], *mr.m.last().unwrap());
        let x = vtu(&m, &r);
        assert!(x.contains(&format!("NumberOfCells=\"{}\"", f.members.iter().map(|x| x.x.len() - 1).sum::<usize>())));
    }
}
