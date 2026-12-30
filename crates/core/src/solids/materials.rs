//! The materials library (Home › Materials › Library): metals and common polymers copied from
//! Datum Atlas with their sources (`data/materials.json`, built by `tools/materials.py`).
//! Atlas has no Poisson's ratio; ours are typical values for each family.

use crate::model::Material;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibMaterial {
    pub id: String,
    pub name: String,
    pub family: String,
    pub e: f64,
    pub nu: f64,
    pub rho: f64,
    pub fy: f64,
    pub k: f64,
    pub alpha: f64,
    /// Specific heat (J/kg·K, 0.11.10, from Atlas).
    #[serde(default)]
    pub cp: f64,
    /// 0.11.13: electrical conductivity (S/m) and relative permittivity, where a source gives them
    /// (`ELECTRIC`); 0 = not known.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sigma: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub eps_r: f64,
    pub source: String,
    /// 0.11.7: Johnson–Cook constants (and back stresses) where a published source gives them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metal: Option<crate::solids::j2::Metal>,
}

impl LibMaterial {
    /// The library entry as a model material with the given id.
    pub fn to_material(&self, id: u32) -> Material {
        Material { id, name: self.name.clone(), e: self.e, nu: self.nu, rho: self.rho, fy: self.fy, k: self.k, alpha: self.alpha, cp: self.cp, sigma: self.sigma, eps_r: self.eps_r, source: self.source.clone(), hardening: 0.0, metal: self.metal.clone(), elastic: None }
    }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// 0.11.13: electrical values at 20 °C, by library id: (id, conductivity S/m, relative
/// permittivity, source). Conductivity from %IACS is that share of 58.0 MS/m, the annealed copper
/// standard; from a resistivity ρ it is 1/ρ.
const IACS: f64 = 58.0e6;
const ELECTRIC: [(&str, f64, f64, &str); 12] = [
    ("cu-c11000", IACS, 0.0, "electrical conductivity 100 % IACS (IEC 60028, the International Annealed Copper Standard: 58.0 MS/m at 20 °C)"),
    ("cu-c26000", 0.28 * IACS, 0.0, "electrical conductivity 28 % IACS at 20 °C (ASM Handbook, Vol. 2, Properties of Wrought Copper and Copper Alloys)"),
    ("al-1100", 0.59 * IACS, 0.0, "electrical conductivity 59 % IACS at 20 °C, O temper (ASM Handbook, Vol. 2, Properties of Wrought Aluminum and Aluminum Alloys)"),
    ("al-2024-t3", 0.30 * IACS, 0.0, "electrical conductivity 30 % IACS at 20 °C (ASM Handbook, Vol. 2, Properties of Wrought Aluminum and Aluminum Alloys)"),
    ("al-6061-t6", 0.43 * IACS, 0.0, "electrical conductivity 43 % IACS at 20 °C (ASM Handbook, Vol. 2, Properties of Wrought Aluminum and Aluminum Alloys)"),
    ("al-7075-t6", 0.33 * IACS, 0.0, "electrical conductivity 33 % IACS at 20 °C (ASM Handbook, Vol. 2, Properties of Wrought Aluminum and Aluminum Alloys)"),
    ("ss-304", 1.0 / 0.72e-6, 0.0, "electrical resistivity 0.72 µΩ·m at 20 °C (ASM Handbook, Vol. 1, Wrought Stainless Steels)"),
    ("ss-316", 1.0 / 0.74e-6, 0.0, "electrical resistivity 0.74 µΩ·m at 20 °C (ASM Handbook, Vol. 1, Wrought Stainless Steels)"),
    ("ss-430", 1.0 / 0.60e-6, 0.0, "electrical resistivity 0.60 µΩ·m at 20 °C (ASM Handbook, Vol. 1, Wrought Stainless Steels)"),
    ("ptfe", 0.0, 2.1, "relative permittivity 2.1 at 1 MHz (von Hippel, Dielectric Materials and Applications, 1954)"),
    ("pe-ld", 0.0, 2.26, "relative permittivity 2.26 at 1 MHz (von Hippel, Dielectric Materials and Applications, 1954)"),
    ("ps", 0.0, 2.55, "relative permittivity 2.55 at 1 MHz (von Hippel, Dielectric Materials and Applications, 1954)"),
];

pub fn library() -> Vec<LibMaterial> {
    let mut lib: Vec<LibMaterial> = serde_json::from_str(include_str!("../../data/materials.json")).expect("the materials library is valid JSON");
    for (id, sigma, eps_r, src) in ELECTRIC {
        if let Some(l) = lib.iter_mut().find(|l| l.id == id) {
            (l.sigma, l.eps_r) = (sigma, eps_r);
            l.source = format!("{}; {src}", l.source);
        }
    }
    lib.extend(johnson_cook(&lib));
    lib
}

/// 0.11.7: the metals of Johnson and Cook's 1983 table that the library has a near grade of, as
/// their own entries: the flow-stress constants (A, B, n, C, m), the melting temperature and the
/// density from Table 1 (checked against the scanned paper, 0.11.7); the elastic and thermal
/// values from the library's entry of the grade named (A as the yield strength); the reference
/// rate 1.0/s as the paper gives it. The paper gives no room temperature: 294 K is our choice.
fn johnson_cook(lib: &[LibMaterial]) -> Vec<LibMaterial> {
    use crate::solids::j2::{JohnsonCook, Metal};
    const TABLE: &str = "Johnson and Cook 1983, Table 1 (A, B, n, C, m, melting temperature, density), reference rate 1.0/s; room temperature 294 K is Datum Mesh's choice (the paper gives none)";
    // (id, name, the library grade its other values come from, A, B, n, C, m, T_melt, density, note)
    let rows: [(&str, &str, &str, f64, f64, f64, f64, f64, f64, f64, &str); 4] = [
        ("steel-4340-jc", "Low alloy steel, AISI 4340, Rockwell C-30 (Johnson–Cook)", "steel-4340", 792e6, 510e6, 0.26, 0.014, 1.03, 1793.0, 7830.0, ""),
        ("cu-ofhc-jc", "OFHC copper, Rockwell F-30 (Johnson–Cook)", "cu-c11000", 90e6, 292e6, 0.31, 0.025, 1.09, 1356.0, 8960.0, ""),
        ("cu-c26000-jc", "Cartridge brass, Rockwell F-67 (Johnson–Cook)", "cu-c26000", 112e6, 505e6, 0.42, 0.009, 1.68, 1189.0, 8520.0, ""),
        ("al-2024-t351-jc", "Aluminium 2024-T351, Rockwell B-75 (Johnson–Cook)", "al-2024-t3", 265e6, 426e6, 0.34, 0.015, 1.0, 775.0, 2770.0, "; from torsion tests only, m = 1.00 a linear softening the authors assumed (p. 546)"),
    ];
    rows.iter()
        .filter_map(|&(id, name, base, a, b, n, c, m, t_melt, rho, note)| {
            let g = lib.iter().find(|x| x.id == base)?;
            Some(LibMaterial {
                id: id.into(),
                name: name.into(),
                fy: a,
                rho,
                source: format!("{} (E, ν, conductivity, expansion; of {}); {TABLE}{note}", g.source, g.name),
                metal: Some(Metal { johnson_cook: Some(JohnsonCook { a, b, n, c, rate0: 1.0, m, t_room: 294.0, t_melt }), back: vec![] }),
                ..g.clone()
            })
        })
        .collect()
}

pub fn get(id: &str) -> Option<LibMaterial> {
    library().into_iter().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use crate::model::{Analysis, Model};

    #[test]
    fn every_library_material_is_valid_and_has_a_source() {
        let lib = super::library();
        assert!(lib.len() >= 50);
        for (i, l) in lib.iter().enumerate() {
            let mut m = Model::new(Analysis::Stress);
            m.materials = vec![l.to_material(1)];
            m.check().unwrap_or_else(|e| panic!("{}: {e}", l.name));
            assert!(l.e > 1e8 && l.k > 0.0 && l.rho > 100.0 && l.cp > 100.0 && l.cp < 2500.0 && l.source.starts_with("Datum Atlas"), "{}", l.name);
            assert!(lib[i + 1..].iter().all(|x| x.id != l.id), "{} twice", l.id);
        }
        // Spot values against Atlas: 6061-T6 E 69 GPa, ν 0.33, yield 240 MPa (low end).
        let al = super::get("al-6061-t6").unwrap();
        assert_eq!((al.e, al.nu, al.fy), (69e9, 0.33, 240e6));
        // 0.11.10: specific heat, the middle of Atlas's range (6061-T6 890–900, copper 380–390 J/kg·K).
        assert_eq!((al.cp, super::get("cu-c11000").unwrap().cp), (895.0, 385.0));
        // 0.11.7: the Johnson–Cook entries, each with its table named, carried into the model.
        let jc: Vec<_> = lib.iter().filter(|l| l.metal.is_some()).collect();
        assert_eq!(jc.len(), 4);
        assert!(jc.iter().all(|l| l.source.contains("Johnson and Cook 1983")));
        let cu = super::get("cu-ofhc-jc").unwrap().to_material(3);
        let j = cu.metal.as_ref().and_then(|m| m.johnson_cook).unwrap();
        assert_eq!((j.a, j.b, j.n, j.c, j.m, j.t_melt, cu.fy, cu.rho), (90e6, 292e6, 0.31, 0.025, 1.09, 1356.0, 90e6, 8960.0));
        // Table 1 as printed (checked against the scanned paper, 0.11.7): A, B in MPa, n, C, m, T_melt (K), density.
        for (id, row) in [("steel-4340-jc", [792.0, 510.0, 0.26, 0.014, 1.03, 1793.0, 7830.0]), ("cu-c26000-jc", [112.0, 505.0, 0.42, 0.009, 1.68, 1189.0, 8520.0]), ("al-2024-t351-jc", [265.0, 426.0, 0.34, 0.015, 1.00, 775.0, 2770.0])] {
            let l = super::get(id).unwrap();
            let j = l.metal.as_ref().and_then(|m| m.johnson_cook).unwrap();
            assert_eq!([j.a / 1e6, j.b / 1e6, j.n, j.c, j.m, j.t_melt, l.rho], row, "{id}");
            assert!(l.source.contains("294 K is Datum Mesh's choice"), "{id}");
        }
        // 0.11.13: the electrical values, each with its source, carried into the model.
        assert_eq!(super::ELECTRIC.iter().filter(|e| lib.iter().any(|l| l.id == e.0)).count(), super::ELECTRIC.len());
        let cu = super::get("cu-c11000").unwrap().to_material(1);
        assert!(cu.sigma == 58e6 && cu.source.contains("IEC 60028"), "{}", cu.source);
        assert!(super::get("ptfe").unwrap().to_material(1).eps_r == 2.1);
        assert!(lib.iter().filter(|l| l.sigma > 0.0 || l.eps_r > 0.0).all(|l| l.source.contains("20 °C") || l.source.contains("1 MHz")));
    }
}
