//! Îmbinările din nodurile fermelor: dimensionarea grupului de tije pe eforturile din bare.

use serde::{Deserialize, Serialize};
use wc_common::units::in_mm;
use wc_connections::joint::{required_per_row, JointCaseResult};
use wc_connections::punched::{anchorage, effective_area, plate_capacity, PunchedPlate};
use wc_connections::spacing::min_spacing;
use wc_connections::{
    check_joint, Fastener, FastenerKind, JointCase, JointMember, JointReport, JointSpec, JointType,
};
use wc_ec5::MemberDesign;

/// Alcătuirea nodurilor de fermă.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrussNodeKind {
    /// Plăci de oțel pe ambele fețe, prinse cu cuie / șuruburi (o tăietură pe fiecare față)
    NailedPlates { plate_t: f64 },
    /// Plăci de oțel pe ambele fețe, buloane / dorni prin bară (două tăieri)
    BoltedPlates { plate_t: f64 },
    /// Plăci metalice perforate (multi-cui) presate pe ambele fețe (EC5 8.8)
    PunchedPlates {
        plate: PunchedPlate,
        /// Lungimea cea mai mare a plăcii pe o bară [mm]
        #[serde(default = "default_max_length")]
        max_length: f64,
    },
}

fn default_max_length() -> f64 {
    600.0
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
    /// Alcătuirea grupului de tije (pentru schiță); `None` la plăcile multi-cui
    pub spec: Option<JointSpec>,
    /// Placa multi-cui de pe bară
    #[serde(default)]
    pub plate: Option<PunchedGroup>,
    pub report: JointReport,
}

/// Partea de placă multi-cui de pe o bară, la un nod.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PunchedGroup {
    /// Lungimea acoperită pe bară, de la capăt (sau în lungul tălpii continue) [mm]
    pub length: f64,
    /// Lățimea acoperită = înălțimea barei [mm]
    pub width: f64,
    /// Aria efectivă pe o față [mm²]
    pub a_ef: f64,
    /// Unghiul dintre bară și direcția principală a plăcii [°]
    pub theta: f64,
}

fn ceil5(x: f64) -> f64 {
    (x / 5.0 - 1e-9).ceil() * 5.0
}

/// Dimensionează grupul de tije al unei bare la un nod: rânduri cât încap pe înălțime, la
/// distanțele minime, și cel mai mic număr de tije pe rând care trece. `ends` = bara se termină
/// în nod (la întindere se verifică și ruperea în bloc a capătului, Anexa A).
pub fn size_truss_group(
    tj: &TrussJoints,
    design: &MemberDesign,
    cases: &[JointCase],
    angle: f64,
    ends: bool,
) -> (JointSpec, JointReport, bool) {
    let f = tj.fastener;
    let (joint, both) = match tj.node {
        TrussNodeKind::NailedPlates { plate_t } => (JointType::SteelSingle { plate_t }, true),
        TrussNodeKind::BoltedPlates { plate_t } => (JointType::SteelOuter { plate_t }, false),
        // plăcile multi-cui se dimensionează cu `size_punched_group`
        TrussNodeKind::PunchedPlates { ref plate, .. } => {
            (JointType::SteelOuter { plate_t: plate.t }, false)
        }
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
        end_tearing: ends,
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

/// Verificările unei plăci multi-cui de lungime `length` pe bară, pentru o ipoteză.
/// Unghiul de la care capătul barei se consideră tăiat în lungul piesei continue [°]
const OBLIQUE_END: f64 = 15.0;

/// Placa pe linia pe care se termină bara. O bară în prelungirea plăcii (înnădire) e tăiată de-a
/// curmezișul; una care vine înclinat pe piesa continuă e tăiată în lungul acesteia, deci linia
/// e paralelă cu direcția x a plăcii și are lungimea h / sin θ (cel mult cât placa cea mai lungă).
fn end_line(
    p: &PunchedPlate,
    per_plate: f64,
    h: f64,
    theta: f64,
    max_length: f64,
) -> wc_common::CheckResult {
    let t = theta.abs().min(180.0 - theta.abs());
    if t < OBLIQUE_END {
        return plate_capacity(
            p,
            per_plate,
            theta,
            h,
            90.0 - theta,
            "Placa pe secțiunea de la capătul barei",
        );
    }
    plate_capacity(
        p,
        per_plate,
        theta,
        (h / t.to_radians().sin()).min(max_length),
        0.0,
        "Placa pe linia de contact cu piesa continuă",
    )
}

fn punched_checks(
    p: &PunchedPlate,
    design: &MemberDesign,
    c: &JointCase,
    length: f64,
    theta: f64,
    ends: bool,
    max_length: f64,
) -> Vec<wc_common::CheckResult> {
    let h = in_mm(design.section.h);
    let kmod =
        wc_materials::coefficients::k_mod(design.material.kind(), design.service_class, c.duration);
    let (a_ef, h_ef) = effective_area(length, h, p.t, ends);
    let r = c.n.hypot(c.v) * 1000.0;
    if ends {
        // forța în lungul fibrelor; la compresiune, contactul dintre piese duce jumătate (8.8.5.1(3))
        let per_plate = if c.n >= 0.0 { r / 2.0 } else { r / 4.0 };
        let sign = if c.n >= 0.0 { 1.0 } else { -1.0 };
        vec![
            anchorage(
                p,
                per_plate,
                0.0,
                a_ef,
                h_ef,
                theta,
                0.0,
                kmod,
                if c.n >= 0.0 {
                    "Ancorarea plăcii pe bară"
                } else {
                    "Ancorarea plăcii pe bară (compresiune, jumătate prin contact)"
                },
            ),
            end_line(p, sign * per_plate, h, theta, max_length),
        ]
    } else {
        // talpa continuă: rezultanta zăbrelelor, înclinată față de fibre; placa e în lungul tălpii
        let beta = c.v.abs().atan2(c.n.abs()).to_degrees();
        let line = [1.0, -1.0].map(|s| {
            plate_capacity(
                p,
                r / 2.0,
                s * c.v.abs().atan2(c.n).to_degrees(),
                length,
                0.0,
                "Placa pe linia dintre talpă și zăbrele",
            )
        });
        let [a, b] = line;
        vec![
            anchorage(
                p,
                r / 2.0,
                0.0,
                a_ef,
                h_ef,
                beta,
                beta,
                kmod,
                "Ancorarea plăcii pe talpă",
            ),
            // sensul forței ⟂ talpă nu se știe aici: se ia cel mai defavorabil
            if a.utilization >= b.utilization { a } else { b },
        ]
    }
}

/// Dimensionează placa multi-cui a unei bare la un nod: cea mai mică lungime (din 10 în 10 mm)
/// la care trec ancorarea și placa. `theta` = unghiul dintre bară și direcția principală a plăcii.
pub fn size_punched_group(
    p: &PunchedPlate,
    max_length: f64,
    design: &MemberDesign,
    cases: &[JointCase],
    theta: f64,
    ends: bool,
) -> (PunchedGroup, JointReport, bool) {
    let h = in_mm(design.section.h);
    let max = max_length.max(40.0);
    let run = |length: f64| -> Vec<JointCaseResult> {
        cases
            .iter()
            .map(|c| {
                let checks = punched_checks(p, design, c, length, theta, ends, max_length);
                JointCaseResult {
                    name: c.name.clone(),
                    duration: c.duration,
                    f_max: c.n.hypot(c.v),
                    alpha1: theta,
                    alpha2: 0.0,
                    utilization: checks.iter().map(|k| k.utilization).fold(0.0, f64::max),
                    checks,
                }
            })
            .collect()
    };
    let worst = |r: &[JointCaseResult]| r.iter().map(|c| c.utilization).fold(0.0, f64::max);
    let mut length = 40.0;
    let mut out = run(length);
    while worst(&out) > 1.0 + 1e-9 && length < max - 1e-9 {
        length = (length + 10.0).min(max);
        out = run(length);
    }
    let u = worst(&out);
    let governing = wc_common::math::argmax_by(&out, |c| wc_common::math::rank_key(c.utilization));
    let (a_ef, _) = effective_area(length, h, p.t, ends);
    let k = p.k_ser * a_ef * 2.0 / 1000.0;
    let mut notes = vec![format!(
        "Placă multi-cui {} (t = {} mm) pe ambele fețe; proprietățile sunt cele introduse, din declarația producătorului (EN 14545). Aria efectivă: fără 5 mm de la margini{}.",
        p.name,
        p.t,
        if ends { " și fără 6·t de la capăt" } else { "" }
    )];
    if ends {
        notes.push("S-a presupus că placa acoperă toată înălțimea barei pe lungimea dată; poziția reală a plăcii în nod se verifică la desenul de execuție.".into());
    }
    let report = JointReport {
        title: format!(
            "Placă multi-cui {} · {:.0} × {:.0} mm pe bară",
            p.name, length, h
        ),
        fasteners: 0,
        shear_planes: 0,
        a4: 0.0,
        values: vec![
            wc_common::v("A_ef", a_ef, "mm²"),
            wc_common::v("f_a,0,0,k", p.f_a00, "N/mm²"),
            wc_common::v("f_a,90,90,k", p.f_a9090, "N/mm²"),
        ],
        modes: vec![],
        f_v_rk: 0.0,
        k_ser: 0.0,
        k_ser_joint: k,
        geometry: vec![],
        cases: out,
        governing,
        max_utilization: u,
        notes,
    };
    (
        PunchedGroup {
            length,
            width: h,
            a_ef,
            theta,
        },
        report,
        u <= 1.0 + 1e-9,
    )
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
