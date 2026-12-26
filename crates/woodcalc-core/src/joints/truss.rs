//! Îmbinările din nodurile fermelor: dimensionarea grupului de tije pe eforturile din bare.

use serde::{Deserialize, Serialize};
use wc_common::units::in_mm;
use wc_connections::joint::required_per_row;
use wc_connections::spacing::min_spacing;
use wc_connections::{
    check_joint, Fastener, FastenerKind, JointCase, JointMember, JointReport, JointSpec, JointType,
};
use wc_ec5::MemberDesign;

/// Alcătuirea nodurilor de fermă.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrussNodeKind {
    /// Plăci de oțel pe ambele fețe, prinse cu cuie / șuruburi (o tăietură pe fiecare față)
    NailedPlates { plate_t: f64 },
    /// Plăci de oțel pe ambele fețe, buloane / dorni prin bară (două tăieri)
    BoltedPlates { plate_t: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussJoints {
    #[serde(default = "wc_common::defaults::yes")]
    pub enabled: bool,
    pub node: TrussNodeKind,
    pub fastener: Fastener,
    /// Lunecarea în îmbinări (Kser) inclusă în săgeată
    #[serde(default = "wc_common::defaults::yes")]
    pub slip: bool,
    /// Cel mult atâtea tije pe un rând
    #[serde(default = "default_max_row")]
    pub max_per_row: usize,
    #[serde(default)]
    pub seismic: bool,
}

fn default_max_row() -> usize {
    15
}

impl Default for TrussJoints {
    fn default() -> Self {
        Self {
            enabled: true,
            node: TrussNodeKind::NailedPlates { plate_t: 2.0 },
            fastener: Fastener::new(FastenerKind::NailRing, 4.0, 50.0, 600.0),
            slip: true,
            max_per_row: default_max_row(),
            seismic: false,
        }
    }
}

/// Grupul de tije dintr-o bară, la un nod.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussNodeGroup {
    pub node: usize,
    /// Bara (`None` = talpa continuă prin nod, care preia rezultanta zăbrelelor)
    pub bar: Option<usize>,
    pub label: String,
    /// Forța de calcul maximă pe grup [kN] și unghiul ei față de fibre [°]
    pub force: f64,
    pub angle: f64,
    pub rows: usize,
    /// Tije pe rând necesare (sau maximul permis, dacă nu ajung)
    pub per_row: usize,
    pub fasteners: usize,
    pub a1: f64,
    pub a2: f64,
    pub a3: f64,
    /// Rigiditatea grupului [kN/mm]
    pub k_ser: f64,
    pub utilization: f64,
    pub ok: bool,
    /// Alcătuirea grupului (pentru schiță)
    pub spec: JointSpec,
    pub report: JointReport,
}

fn ceil5(x: f64) -> f64 {
    (x / 5.0 - 1e-9).ceil() * 5.0
}

/// Dimensionează grupul de tije al unei bare la un nod: rânduri cât încap pe înălțime, la
/// distanțele minime, și cel mai mic număr de tije pe rând care trece.
pub fn size_truss_group(
    tj: &TrussJoints,
    design: &MemberDesign,
    cases: &[JointCase],
    angle: f64,
) -> (JointSpec, JointReport, bool) {
    let f = tj.fastener;
    let (joint, both) = match tj.node {
        TrussNodeKind::NailedPlates { plate_t } => (JointType::SteelSingle { plate_t }, true),
        TrussNodeKind::BoltedPlates { plate_t } => (JointType::SteelOuter { plate_t }, false),
    };
    let rho = wc_common::units::in_kg_m3(design.material.props().rho_k);
    let ms = min_spacing(&f, rho, angle, true);
    let h = in_mm(design.section.h);
    let (a1, a2, a3) = (ceil5(ms.a1 + 0.5), ceil5(ms.a2 + 0.5), ceil5(ms.a3_t + 0.5));
    // marjă de 1 mm, ca grupul centrat să nu cadă exact pe minim
    let a4 = ms.a4_t + 1.0;
    let rows = (((h - 2.0 * a4) / a2).floor() as i64 + 1).clamp(1, 12) as usize;
    let spec = JointSpec {
        joint,
        fastener: f,
        member1: JointMember {
            material: design.material,
            t: in_mm(design.section.b),
            h,
        },
        member2: None,
        angle_deg: 0.0,
        both_faces: both,
        rows,
        per_row: 1,
        a1,
        a2,
        a3,
        service_class: design.service_class,
        seismic: tj.seismic,
        member2_end: false,
        skip_spacing: false,
        strap: None,
    };
    match required_per_row(&spec, cases, tj.max_per_row.max(1)) {
        Some((n, r)) => {
            let mut s = spec;
            s.per_row = n;
            (s, r, true)
        }
        None => {
            let mut s = spec;
            s.per_row = tj.max_per_row.max(1);
            let r = check_joint(&s, cases);
            (s, r, false)
        }
    }
}

/// Utilizarea fără verificarea distanțelor (alese automat la minim): ce rămâne e capacitatea.
pub fn capacity_utilization(r: &JointReport) -> f64 {
    let geo = r.geometry.iter().map(|c| c.utilization);
    let cases = r
        .cases
        .iter()
        .flat_map(|c| c.checks.iter())
        .filter(|c| !c.title.starts_with("Distanțe"))
        .map(|c| c.utilization);
    geo.chain(cases).fold(0.0, f64::max)
}

/// Păstrează, pentru fiecare clasă de durată, cele mai defavorabile ipoteze (după mărimea
/// forței), ca dimensionarea să fie rapidă; unghiul forței se păstrează din ipotezele alese.
pub fn envelope_cases(cases: Vec<JointCase>, keep: usize) -> Vec<JointCase> {
    let mut by: std::collections::BTreeMap<wc_common::LoadDuration, Vec<JointCase>> =
        Default::default();
    for c in cases {
        by.entry(c.duration).or_default().push(c);
    }
    let mut out = Vec::new();
    for (_, mut v) in by {
        v.sort_by(|a, b| b.n.hypot(b.v).total_cmp(&a.n.hypot(a.v)));
        out.extend(v.into_iter().take(keep));
    }
    out
}
