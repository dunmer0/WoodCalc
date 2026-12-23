//! Verificarea unei îmbinări cu tije: un grup de `rows × per_row` tije, centrat pe piesa 1,
//! încărcat cu N (în lungul fibrelor piesei 1), V (perpendicular, în plan), M (în plan, în
//! centrul grupului) și o forță axială în tije.
//!
//! Convenții:
//! - piesa 1 = piesa ale cărei fibre dau axa x a grupului (de regulă bara care se prinde);
//! - piesa 2 are fibrele la unghiul `angle_deg` față de piesa 1 (lemn-lemn); la oțel-lemn nu există;
//! - tijele sunt pe `rows` rânduri paralele cu fibrele piesei 1, la distanța a2, câte `per_row` pe
//!   rând la distanța a1; grupul e centrat pe înălțimea piesei 1 (a4 rezultă);
//! - `both_faces`: îmbinarea se repetă simetric pe cealaltă față (eclise / plăci pe ambele fețe,
//!   cuie bătute din ambele părți); numărul de tije se dublează.

use serde::{Deserialize, Serialize};
use wc_common::{v, CheckResult, LoadDuration, ServiceClass, Value};
use wc_materials::coefficients::{k_mod, GAMMA_M_CONNECTIONS};
use wc_materials::StrengthClass;

use crate::axial::{axial_capacity, AxialCapacity};
use crate::capacity::{f_h_k, johansen, Mode, ShearCapacity, ShearConfig};
use crate::fastener::{Fastener, FastenerKind};
use crate::slip::k_ser;
use crate::spacing::{k_ef, min_spacing, opposite_faces, MinSpacing};

/// NP 005-2022 4.5.1: factorul de suprarezistență și factorul de degradare.
pub const GAMMA_RD: f64 = 1.2;
pub const BETA_SD: f64 = 0.8;

/// Alcătuirea îmbinării.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JointType {
    /// Lemn-lemn, o tăietură: piesa 1 sub cap, piesa 2 în vârf
    TimberSingle,
    /// Lemn-lemn, două tăieri: piesa 1 = cele două piese laterale (fiecare de grosime t),
    /// piesa 2 = piesa centrală
    TimberDouble,
    /// Oțel-lemn, o tăietură: placă de oțel pe o față a piesei 1 (și piesa de beton a unei ancore)
    SteelSingle { plate_t: f64 },
    /// Oțel-lemn, două plăci exterioare, piesa 1 la mijloc (buloane / dorni)
    SteelOuter { plate_t: f64 },
    /// Oțel-lemn, placă în fanta piesei 1 (t = lățimea totală a piesei 1)
    SteelCenter { plate_t: f64 },
}

impl JointType {
    pub fn is_steel(&self) -> bool {
        !matches!(self, JointType::TimberSingle | JointType::TimberDouble)
    }
    pub fn shear_planes(&self) -> usize {
        match self {
            JointType::TimberSingle | JointType::SteelSingle { .. } => 1,
            _ => 2,
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            JointType::TimberSingle => "lemn-lemn, o tăietură",
            JointType::TimberDouble => "lemn-lemn, două tăieri",
            JointType::SteelSingle { .. } => "oțel-lemn, o tăietură",
            JointType::SteelOuter { .. } => "oțel-lemn, plăci exterioare",
            JointType::SteelCenter { .. } => "oțel-lemn, placă în fantă",
        }
    }
}

/// O piesă de lemn din îmbinare. Dimensiuni în mm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct JointMember {
    pub material: StrengthClass,
    /// Grosimea străpunsă de tije [mm]
    pub t: f64,
    /// Înălțimea piesei, perpendicular pe fibre, în planul îmbinării [mm]
    pub h: f64,
}

/// Datele îmbinării.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointSpec {
    pub joint: JointType,
    pub fastener: Fastener,
    pub member1: JointMember,
    /// Piesa 2 (doar lemn-lemn)
    #[serde(default)]
    pub member2: Option<JointMember>,
    /// Unghiul dintre fibrele piesei 2 și ale piesei 1 [°]
    #[serde(default)]
    pub angle_deg: f64,
    #[serde(default)]
    pub both_faces: bool,
    pub rows: usize,
    pub per_row: usize,
    /// a1 (în lungul fibrelor), a2 (între rânduri), a3 (până la capătul piesei 1) [mm]
    pub a1: f64,
    pub a2: f64,
    pub a3: f64,
    pub service_class: ServiceClass,
    /// Verificările NP 005 pentru îmbinări disipative (DCM / DCH)
    #[serde(default)]
    pub seismic: bool,
    /// Îmbinarea e la capătul piesei 2 (forța ⊥ fibre merge pe o singură parte, EC5 8.1.4(2))
    #[serde(default)]
    pub member2_end: bool,
    /// Distanțele dintre găuri sunt date de piesa metalică (agrementul producătorului, ETA):
    /// nu se mai compară cu minimele EC5
    #[serde(default)]
    pub skip_spacing: bool,
    /// Banda metalică (ancoră de căprior, platbandă): se verifică la întindere pe secțiunea netă
    #[serde(default)]
    pub strap: Option<Strap>,
}

/// Bandă metalică perforată. Dimensiuni în mm, fu în N/mm².
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Strap {
    pub width: f64,
    pub t: f64,
    pub hole_d: f64,
    /// Găuri pe o secțiune transversală
    pub holes_across: usize,
    pub f_u: f64,
}

impl Strap {
    /// Ruperea pe secțiunea netă: 0,9·fu·Anet / γM2 (SR EN 1993-1-1 6.2.3) [N]
    pub fn n_rd(&self) -> f64 {
        let a = (self.width - self.holes_across as f64 * self.hole_d).max(0.0) * self.t;
        0.9 * self.f_u * a / crate::axial::GAMMA_M2
    }
}

/// O ipoteză de calcul pentru îmbinare (valori de calcul). Forțe în kN, moment în kNm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointCase {
    pub name: String,
    pub duration: LoadDuration,
    /// În lungul fibrelor piesei 1
    #[serde(default)]
    pub n: f64,
    /// Perpendicular pe fibrele piesei 1, în planul îmbinării
    #[serde(default)]
    pub v: f64,
    /// Momentul în centrul grupului
    #[serde(default)]
    pub m: f64,
    /// Forța axială totală în tije (întindere ≥ 0)
    #[serde(default)]
    pub f_ax: f64,
    /// Ipoteza vine din gruparea seismică (la îmbinările disipative se aplică βsd)
    #[serde(default)]
    pub seismic: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointCaseResult {
    pub name: String,
    pub duration: LoadDuration,
    /// Forța laterală pe tija cea mai solicitată [kN] și unghiurile ei față de fibre [°]
    pub f_max: f64,
    pub alpha1: f64,
    pub alpha2: f64,
    pub checks: Vec<CheckResult>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointReport {
    pub title: String,
    /// Numărul total de tije și planurile de forfecare pe tijă
    pub fasteners: usize,
    pub shear_planes: usize,
    /// Distanța la margine rezultată (grup centrat) [mm]
    pub a4: f64,
    /// Mărimi pentru raport: d, My,Rk, fh, Fax,Rk, Kser …
    pub values: Vec<Value>,
    /// Modurile de cedare la unghiul din ipoteza determinantă (pe un plan, kN)
    pub modes: Vec<Mode>,
    /// Fv,Rk pe tijă (toate planurile) la unghiul determinant [kN]
    pub f_v_rk: f64,
    /// Kser pe tijă și plan [N/mm] și rigiditatea întregii îmbinări [kN/mm]
    pub k_ser: f64,
    pub k_ser_joint: f64,
    /// Verificări care nu depind de ipoteză (grosimi, pătrunderi, NP 005)
    pub geometry: Vec<CheckResult>,
    pub cases: Vec<JointCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
}

/// Grosimile efective (t1, t2) pentru formulele Johansen și pătrunderea în piesa din vârf.
struct Thick {
    cfg_t1: f64,
    cfg_t2: f64,
    t_pen: f64,
    t_head: f64,
}

fn thicknesses(s: &JointSpec) -> Thick {
    let f = &s.fastener;
    let long = matches!(f.kind, FastenerKind::Bolt | FastenerKind::Dowel) || f.length <= 0.0;
    let m1 = s.member1.t;
    let m2 = s.member2.map(|m| m.t).unwrap_or(0.0);
    match s.joint {
        JointType::TimberSingle => {
            let t2 = if long {
                m2
            } else {
                (f.length - m1).clamp(0.0, m2)
            };
            Thick {
                cfg_t1: m1,
                cfg_t2: t2,
                t_pen: t2,
                t_head: m1,
            }
        }
        JointType::TimberDouble => {
            let t1 = if long {
                m1
            } else {
                (f.length - m1 - m2).clamp(0.0, m1)
            };
            Thick {
                cfg_t1: t1,
                cfg_t2: m2,
                t_pen: t1,
                t_head: m1,
            }
        }
        JointType::SteelSingle { plate_t } => {
            let t1 = if long {
                m1
            } else {
                (f.length - plate_t).clamp(0.0, m1)
            };
            Thick {
                cfg_t1: t1,
                cfg_t2: 0.0,
                t_pen: t1,
                t_head: 0.0,
            }
        }
        JointType::SteelOuter { .. } => Thick {
            cfg_t1: 0.0,
            cfg_t2: m1,
            t_pen: m1,
            t_head: 0.0,
        },
        JointType::SteelCenter { plate_t } => {
            let t1 = ((m1 - plate_t) / 2.0).max(0.0);
            Thick {
                cfg_t1: t1,
                cfg_t2: 0.0,
                t_pen: t1,
                t_head: t1,
            }
        }
    }
}

struct Ctx<'a> {
    s: &'a JointSpec,
    th: Thick,
    rho1: f64,
    rho2: f64,
    axial: AxialCapacity,
}

impl Ctx<'_> {
    fn shear(&self, a1: f64, a2: f64) -> (ShearCapacity, f64, f64) {
        let f = &self.s.fastener;
        let fh1 = f_h_k(f, self.rho1, a1);
        let fh2 = f_h_k(f, self.rho2, a2);
        let (t1, t2) = (self.th.cfg_t1, self.th.cfg_t2);
        let cfg = match self.s.joint {
            JointType::TimberSingle => ShearConfig::TimberSingle { t1, t2, fh1, fh2 },
            JointType::TimberDouble => ShearConfig::TimberDouble { t1, t2, fh1, fh2 },
            JointType::SteelSingle { plate_t } => ShearConfig::SteelSingle {
                t_steel: plate_t,
                t1,
                fh: fh1,
            },
            JointType::SteelOuter { plate_t } => ShearConfig::SteelOuter {
                t_steel: plate_t,
                t2,
                fh: fh1,
            },
            JointType::SteelCenter { .. } => ShearConfig::SteelCenter { t1, fh: fh1 },
        };
        (johansen(f, cfg, self.axial.f_ax_rk), fh1, fh2)
    }
}

/// Capacitatea unei tije la unghiurile date față de fibre, pentru alcătuirea din `s` (folosită
/// și de nodurile cu mai multe piese, unde fiecare tijă are unghiul ei).
#[derive(Debug, Clone, PartialEq)]
pub struct FastenerShear {
    /// Modurile Johansen pe un plan de forfecare [N]
    pub cap: ShearCapacity,
    pub fh1: f64,
    pub fh2: f64,
    /// Fax,Rk pentru efectul de frânghie [N]
    pub f_ax_rk: f64,
    pub planes: usize,
    /// Grosimile folosite în formulele Johansen [mm]
    pub t1: f64,
    pub t2: f64,
}

/// Capacitatea Johansen a unei tije din îmbinarea `s`, la unghiurile α1 (piesa 1) și α2 (piesa 2).
pub fn fastener_shear(s: &JointSpec, alpha1: f64, alpha2: f64) -> FastenerShear {
    let f = &s.fastener;
    let p1 = s.member1.material.props();
    let rho1 = wc_common::units::in_kg_m3(p1.rho_k);
    let steel = s.joint.is_steel();
    let rho2 = if steel { None } else { s.member2 }
        .map(|m| wc_common::units::in_kg_m3(m.material.props().rho_k))
        .unwrap_or(rho1);
    let th = thicknesses(s);
    let (rho_point, rho_head) = match s.joint {
        JointType::TimberSingle => (rho2, rho1),
        JointType::TimberDouble => (rho1, rho1),
        _ => (rho1, 1e6),
    };
    let fc90 = wc_common::units::in_n_mm2(p1.f_c90_k);
    let axial = axial_capacity(f, rho_point, rho_head, th.t_pen, th.t_head, 90.0, fc90);
    let (t1, t2) = (th.cfg_t1, th.cfg_t2);
    let ctx = Ctx {
        s,
        th,
        rho1,
        rho2,
        axial,
    };
    let (cap, fh1, fh2) = ctx.shear(alpha1, alpha2);
    FastenerShear {
        cap,
        fh1,
        fh2,
        f_ax_rk: ctx.axial.f_ax_rk,
        planes: s.joint.shear_planes(),
        t1,
        t2,
    }
}

/// Unghiul (0…90°) dintre o direcție și fibrele unei piese.
fn grain_angle(dir_rad: f64, grain_rad: f64) -> f64 {
    wc_common::geom::fold_to_grain((dir_rad - grain_rad).to_degrees())
}

/// Pozițiile tijelor dintr-o față, față de centrul grupului [mm].
pub fn positions(rows: usize, per_row: usize, a1: f64, a2: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(rows * per_row);
    for j in 0..rows {
        for i in 0..per_row {
            out.push((
                (i as f64 - (per_row as f64 - 1.0) / 2.0) * a1,
                (j as f64 - (rows as f64 - 1.0) / 2.0) * a2,
            ));
        }
    }
    out
}

/// Verifică îmbinarea pentru ipotezele date.
pub fn check_joint(s: &JointSpec, cases: &[JointCase]) -> JointReport {
    let f = &s.fastener;
    let p1 = s.member1.material.props();
    let rho1 = wc_common::units::in_kg_m3(p1.rho_k);
    let steel = s.joint.is_steel();
    let m2 = if steel { None } else { s.member2 };
    let p2 = m2.map(|m| m.material.props());
    let rho2 = p2
        .map(|p| wc_common::units::in_kg_m3(p.rho_k))
        .unwrap_or(rho1);
    let th = thicknesses(s);
    let (rho_point, rho_head) = match s.joint {
        JointType::TimberSingle => (rho2, rho1),
        JointType::TimberDouble => (rho1, rho1),
        _ => (rho1, 1e6),
    };
    let fc90 = wc_common::units::in_n_mm2(p1.f_c90_k);
    let axial = axial_capacity(f, rho_point, rho_head, th.t_pen, th.t_head, 90.0, fc90);
    let ctx = Ctx {
        s,
        th,
        rho1,
        rho2,
        axial,
    };
    let planes = s.joint.shear_planes();
    let faces = if s.both_faces { 2 } else { 1 };
    let rows = s.rows.max(1);
    let per_row = s.per_row.max(1);
    let per_face = rows * per_row;
    let nt = per_face * faces;
    let a4 = (s.member1.h - (rows as f64 - 1.0) * s.a2) / 2.0;
    let pos = positions(rows, per_row, s.a1, s.a2);
    let ip: f64 = pos.iter().map(|(x, y)| x * x + y * y).sum();
    let theta = s.angle_deg.to_radians();
    let gm = GAMMA_M_CONNECTIONS;
    let mut notes = Vec::new();

    // ---------------- verificări geometrice ----------------
    let mut geometry = Vec::new();
    let d = f.d;
    if f.kind.is_nail() {
        if !f.predrilled {
            for (name, m) in
                std::iter::once(("piesa 1", s.member1)).chain(m2.map(|m| ("piesa 2", m)))
            {
                let rho = wc_common::units::in_kg_m3(m.material.props().rho_k);
                let t_min = (7.0 * d).max((13.0 * d - 30.0) * rho / 400.0);
                geometry.push(CheckResult::new(
                    "EC5 8.3.1.2(6) (8.18)",
                    format!("Grosimea minimă fără găuri pregătite ({name})"),
                    t_min / m.t.max(1e-9),
                    vec![v("t", m.t, "mm"), v("t_min", t_min, "mm")],
                ));
            }
            if d > 6.0 || rho1.max(rho2) > 500.0 {
                notes.push(
                    "EC5 8.3.1.2(2): cuiele cu d > 6 mm sau în lemn cu ρk > 500 kg/m³ se bat în găuri pregătite"
                        .into(),
                );
            }
        }
        let need = if f.kind == FastenerKind::NailSmooth {
            8.0
        } else {
            6.0
        };
        geometry.push(CheckResult::new(
            "EC5 8.3.1.2 / 8.3.2(7)",
            "Pătrunderea în piesa din vârf",
            need * d / ctx.th.t_pen.max(1e-9),
            vec![
                v("t_pen", ctx.th.t_pen, "mm"),
                v("t_pen,min", need * d, "mm"),
            ],
        ));
    }
    if s.both_faces
        && matches!(s.joint, JointType::SteelSingle { .. })
        && !matches!(f.kind, FastenerKind::Bolt | FastenerKind::Dowel)
    {
        let (u, reference) = opposite_faces(f, s.member1.t, ctx.th.t_pen);
        geometry.push(CheckResult::new(
            reference,
            "Tijele din cele două fețe nu se lovesc",
            u,
            vec![
                v("b", s.member1.t, "mm"),
                v("t_pen", ctx.th.t_pen, "mm"),
                v("d", d, "mm"),
            ],
        ));
    }
    if a4 <= 0.0 {
        geometry.push(CheckResult::new(
            "EC5 8.5.1",
            "Rândurile încap pe înălțimea piesei 1",
            f64::INFINITY,
            vec![
                v("h", s.member1.h, "mm"),
                v("(m−1)·a2", (rows as f64 - 1.0) * s.a2, "mm"),
            ],
        ));
    }

    // NP 005 (4.4): ierarhizarea în îmbinare la α = 0
    let (cap0, _, _) = ctx.shear(0.0, s.angle_deg);
    if s.seismic {
        let u = GAMMA_RD * cap0.ductile / cap0.brittle;
        geometry.push(CheckResult::new(
            "NP 005-2022 4.5.1 (4.4)",
            "Ierarhizare: cedarea ductilă (tija) înaintea celei fragile (lemnul)",
            if u.is_finite() { u } else { 0.0 },
            vec![
                v("γRd", GAMMA_RD, ""),
                v("F'v,Rk(d)", cap0.ductile / 1000.0, "kN"),
                v("F'v,Rk(nd)", cap0.brittle / 1000.0, "kN"),
            ],
        ));
        notes.push(
            "NP 005 4.5.1: în gruparea seismică Fv,Rd(d) = βsd·kmod·Fv,Rk·nf·nt/γM, βsd = 0,8, kmod pentru acțiuni instantanee; tijele din oțel ductil (Anexa E)."
                .into(),
        );
    }

    // ---------------- pe ipoteze ----------------
    let mut out_cases = Vec::with_capacity(cases.len());
    let mut gov: Option<(usize, f64)> = None;
    let mut gov_angles = (0.0, s.angle_deg);
    let mut case_max = 0.0f64;
    for (ci, c) in cases.iter().enumerate() {
        let kmod = k_mod(s.member1.material.kind(), s.service_class, c.duration);
        let (n, vv, mm) = (
            c.n * 1000.0 / faces as f64,
            c.v * 1000.0 / faces as f64,
            c.m * 1e6 / faces as f64,
        );
        let mut checks = Vec::new();
        if mm.abs() > 0.0 && ip <= 0.0 {
            checks.push(CheckResult::new(
                "EC5 8.1",
                "Momentul cere cel puțin două tije",
                f64::INFINITY,
                vec![v("M", c.m, "kNm")],
            ));
        }
        // tija cea mai solicitată (raportat la capacitatea ei, care depinde de unghi)
        // (utilizare, forță, α1, α2, fh1, fh2, nef/n, Fv,Rd)
        type Worst = (f64, f64, f64, f64, f64, f64, f64, f64);
        let mut worst: Option<Worst> = None;
        for &(x, y) in &pos {
            let (fx, fy) = if ip > 0.0 {
                (
                    n / per_face as f64 - mm * y / ip,
                    vv / per_face as f64 + mm * x / ip,
                )
            } else {
                (n / per_face as f64, vv / per_face as f64)
            };
            let fr = fx.hypot(fy);
            let dir = fy.atan2(fx);
            let a1 = grain_angle(dir, 0.0);
            let a2 = grain_angle(dir, theta);
            let (cap, fh1, fh2) = ctx.shear(a1, a2);
            let kef = k_ef(f, per_row, s.a1, a1);
            // NP 005 (4.2): în gruparea seismică, zonele disipative cu βsd
            let beta = if s.seismic && c.seismic { BETA_SD } else { 1.0 };
            let rd = beta * kmod * planes as f64 * cap.f_v_rk * kef / gm;
            let u = if rd > 0.0 {
                fr / rd
            } else if fr > 0.0 {
                f64::INFINITY
            } else {
                0.0
            };
            if worst.is_none_or(|w| u > w.0) {
                worst = Some((u, fr, a1, a2, fh1, fh2, kef, rd));
            }
        }
        let (u_lat, fr, a1, a2, fh1, fh2, kef, rd) = worst.unwrap_or_default();
        let (cap, _, _) = ctx.shear(a1, a2);
        let mut vals = vec![v("F_v,Ed", fr / 1000.0, "kN"), v("α1", a1, "°")];
        if !steel {
            vals.push(v("α2", a2, "°"));
        }
        vals.extend([v("fh,1,k", fh1, "N/mm²")]);
        if !steel {
            vals.push(v("fh,2,k", fh2, "N/mm²"));
        }
        vals.extend([
            v("My,Rk", f.m_y_rk() / 1000.0, "Nm"),
            v("Fv,Rk", cap.f_v_rk / 1000.0, "kN/plan"),
            v("planuri", planes as f64, ""),
            v("nef/n", kef, ""),
            v("kmod", kmod, ""),
            v("γM", gm, ""),
        ]);
        if s.seismic && c.seismic {
            vals.push(v("βsd", BETA_SD, ""));
        }
        vals.push(v("Fv,Rd", rd / 1000.0, "kN"));
        checks.push(CheckResult::new(
            format!(
                "EC5 8.2 ({})",
                cap.modes
                    .iter()
                    .min_by(|a, b| a.value.total_cmp(&b.value))
                    .map(|m| m.name.as_str())
                    .unwrap_or("")
            ),
            "Capacitatea laterală a tijei celei mai solicitate",
            u_lat,
            vals,
        ));

        // forța axială
        if c.f_ax > 0.0 {
            let fe = c.f_ax * 1000.0 / nt as f64;
            let n_axial = if f.kind == FastenerKind::Screw {
                (nt as f64).powf(0.9) / nt as f64
            } else {
                1.0
            };
            let r_timber = kmod * ctx.axial.f_ax_rk * n_axial / gm;
            let u_ax = if r_timber > 0.0 {
                fe / r_timber
            } else {
                f64::INFINITY
            };
            let mut vals = vec![
                v("F_ax,Ed", fe / 1000.0, "kN"),
                v("Fax,Rk", ctx.axial.f_ax_rk / 1000.0, "kN"),
                v("Fax,Rd", r_timber / 1000.0, "kN"),
            ];
            if n_axial < 1.0 {
                vals.push(v("nef/n", n_axial, ""));
            }
            checks.push(CheckResult::new(
                &ctx.axial.reference,
                if f.kind == FastenerKind::Bolt {
                    "Strivirea lemnului sub șaibă"
                } else {
                    "Smulgerea tijei"
                },
                u_ax,
                vals,
            ));
            if ctx.axial.steel_rd > 0.0 {
                checks.push(CheckResult::new(
                    "SR EN 1993-1-8 Tabel 3.4",
                    "Ruperea tijei la întindere",
                    fe / ctx.axial.steel_rd,
                    vec![
                        v("F_t,Ed", fe / 1000.0, "kN"),
                        v("F_t,Rd", ctx.axial.steel_rd / 1000.0, "kN"),
                    ],
                ));
            }
            // interacțiunea (cuie, șuruburi); la buloane EC5 nu dă o relație de interacțiune
            if f.kind != FastenerKind::Bolt && f.kind != FastenerKind::Dowel {
                let (u, r) = if f.kind == FastenerKind::NailSmooth {
                    (u_ax + u_lat, "EC5 8.3.3 (8.28)")
                } else {
                    (u_ax * u_ax + u_lat * u_lat, "EC5 8.3.3 (8.29) / 8.7.3")
                };
                checks.push(CheckResult::new(
                    r,
                    "Interacțiune axial + lateral",
                    u,
                    vec![],
                ));
            }
        }

        // despicarea la forțe înclinate față de fibre (8.1.4)
        let split = |b: f64, h: f64, he: f64, f90: f64, name: &str| -> Option<CheckResult> {
            if f90 <= 1e-9 || h <= 0.0 {
                return None;
            }
            let he = he.min(h * 0.999);
            let rk = 14.0 * b * (he / (1.0 - he / h)).sqrt();
            let rdv = kmod * rk / gm;
            Some(CheckResult::new(
                "EC5 8.1.4 (8.4)",
                format!("Despicarea {name} (forță ⊥ fibre)"),
                f90 / rdv,
                vec![
                    v("F_v,Ed", f90 / 1000.0, "kN"),
                    v("he", he, "mm"),
                    v("h", h, "mm"),
                    v("F90,Rd", rdv / 1000.0, "kN"),
                ],
            ))
        };
        let he1 = s.member1.h / 2.0 + (rows as f64 - 1.0) * s.a2 / 2.0;
        // piesa 1: forța ⊥ fibre merge pe o singură parte (piesa se termină în îmbinare)
        if let Some(r) = split(
            s.member1.t,
            s.member1.h,
            he1,
            c.v.abs() * 1000.0,
            "piesei 1",
        ) {
            checks.push(r);
        }
        if let Some(m) = m2 {
            let perp = (-c.n * theta.sin() + c.v * theta.cos()).abs() * 1000.0;
            let ext = (per_row as f64 - 1.0) * s.a1 * theta.sin().abs()
                + (rows as f64 - 1.0) * s.a2 * theta.cos().abs();
            let he2 = m.h / 2.0 + ext / 2.0;
            let share = if s.member2_end { 1.0 } else { 0.5 };
            // la două tăieri piesa centrală preia toată forța; la o tăietură, piesa 2 la fel
            if let Some(r) = split(m.t, m.h, he2, perp * share, "piesei 2") {
                checks.push(r);
            }
        }

        // distanțele minime în piesa 1, la unghiul forței pe tija cea mai solicitată
        let ms: MinSpacing = min_spacing(f, rho1, a1, steel);
        let req = [
            ("a1", s.a1, ms.a1, per_row > 1),
            ("a2", s.a2, ms.a2, rows > 1),
            ("a3,t", s.a3, ms.a3_t, true),
            ("a4,t", a4, ms.a4_t, true),
        ];
        let mut u_sp = 0.0f64;
        let mut vals = Vec::new();
        for (name, have, need, used) in req {
            if !used {
                continue;
            }
            u_sp = u_sp.max(need / have.max(1e-9));
            vals.push(v(name, have, "mm"));
            vals.push(v(&format!("{name},min"), need, "mm"));
        }
        if s.skip_spacing {
            checks.push(CheckResult::new(
                "agrement producător (ETA)",
                "Distanțe între găuri date de piesa metalică",
                0.0,
                vec![],
            ));
        } else {
            checks.push(CheckResult::new(
                ms.table,
                "Distanțe minime (piesa 1)",
                u_sp,
                vals,
            ));
        }
        if let Some(st) = &s.strap {
            let f = c.n.hypot(c.v) * 1000.0;
            let rd = st.n_rd();
            checks.push(CheckResult::new(
                "SR EN 1993-1-1 6.2.3",
                "Întinderea benzii metalice (secțiunea netă)",
                if rd > 0.0 { f / rd } else { f64::INFINITY },
                vec![
                    v("F_Ed", f / 1000.0, "kN"),
                    v(
                        "A_net",
                        (st.width - st.holes_across as f64 * st.hole_d) * st.t,
                        "mm²",
                    ),
                    v("N_u,Rd", rd / 1000.0, "kN"),
                ],
            ));
        }

        let utilization = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
        // ipoteza determinantă după capacitate (distanțele minime sunt aceleași în toate)
        let cap_u = checks
            .iter()
            .filter(|c| !c.title.starts_with("Distanțe"))
            .map(|c| c.utilization)
            .fold(0.0, f64::max);
        if gov.is_none_or(|(_, u)| cap_u > u) {
            gov = Some((ci, cap_u));
            gov_angles = (a1, a2);
        }
        case_max = case_max.max(utilization);
        out_cases.push(JointCaseResult {
            name: c.name.clone(),
            duration: c.duration,
            f_max: fr / 1000.0,
            alpha1: a1,
            alpha2: a2,
            checks,
            utilization,
        });
    }

    let (cap, fh1, fh2) = ctx.shear(gov_angles.0, gov_angles.1);
    let rho_m1 = wc_common::units::in_kg_m3(p1.rho_mean);
    let ks = k_ser(
        f,
        rho_m1,
        p2.map(|p| wc_common::units::in_kg_m3(p.rho_mean)),
    );
    let mut values = vec![v("d", f.d, "mm")];
    if f.kind == FastenerKind::Screw {
        values.push(v("d_ef", f.d_ef(), "mm"));
    }
    values.extend([
        v("t1", ctx.th.cfg_t1, "mm"),
        v("t2", ctx.th.cfg_t2, "mm"),
        v("My,Rk", f.m_y_rk() / 1000.0, "Nm"),
        v("fh,1,k", fh1, "N/mm²"),
    ]);
    if !steel {
        values.push(v("fh,2,k", fh2, "N/mm²"));
    }
    values.extend([
        v("Fax,Rk", ctx.axial.f_ax_rk / 1000.0, "kN"),
        v("Kser", ks, "N/mm"),
        v("a4", a4, "mm"),
    ]);
    if !ctx.axial.note.is_empty() {
        notes.push(ctx.axial.note.clone());
    }
    let geo_max = geometry.iter().map(|c| c.utilization).fold(0.0, f64::max);
    JointReport {
        title: format!(
            "{} Ø{} · {} · {} × {}{}",
            f.kind.label(),
            f.d,
            s.joint.label(),
            rows,
            per_row,
            if faces == 2 { " pe fiecare față" } else { "" }
        ),
        fasteners: nt,
        shear_planes: planes,
        a4,
        values,
        modes: cap
            .modes
            .iter()
            .map(|m| Mode {
                name: m.name.clone(),
                value: m.value / 1000.0,
                ductile: m.ductile,
            })
            .collect(),
        f_v_rk: cap.f_v_rk * planes as f64 / 1000.0,
        k_ser: ks,
        k_ser_joint: ks * planes as f64 * nt as f64 / 1000.0,
        geometry,
        cases: out_cases,
        governing: gov.map(|g| g.0),
        max_utilization: geo_max.max(case_max),
        notes,
    }
}

/// Cel mai mic număr de tije pe rând (≤ `max`) pentru care îmbinarea trece; `None` dacă nu se poate.
pub fn required_per_row(
    s: &JointSpec,
    cases: &[JointCase],
    max: usize,
) -> Option<(usize, JointReport)> {
    let mut spec = s.clone();
    for n in 1..=max {
        spec.per_row = n;
        let r = check_joint(&spec, cases);
        if r.max_utilization <= 1.0 + 1e-9 {
            return Some((n, r));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c24(t: f64, h: f64) -> JointMember {
        JointMember {
            material: StrengthClass::C24,
            t,
            h,
        }
    }

    fn spec() -> JointSpec {
        JointSpec {
            joint: JointType::TimberDouble,
            fastener: Fastener::bolt(12.0, 400.0),
            member1: c24(40.0, 160.0),
            member2: Some(c24(100.0, 180.0)),
            angle_deg: 0.0,
            both_faces: false,
            rows: 1,
            per_row: 2,
            a1: 84.0,
            a2: 48.0,
            a3: 100.0,
            service_class: ServiceClass::SC2,
            seismic: false,
            member2_end: false,
            skip_spacing: false,
            strap: None,
        }
    }

    fn case(n: f64) -> JointCase {
        JointCase {
            name: "test".into(),
            duration: LoadDuration::ShortTerm,
            n,
            v: 0.0,
            m: 0.0,
            f_ax: 0.0,
            seismic: false,
        }
    }

    #[test]
    fn double_shear_bolts_capacity() {
        let s = spec();
        let r = check_joint(&s, &[case(10.0)]);
        // capacitatea de calcul pe îmbinare = kmod·2·Fv,Rk·nef/γM
        let f = &s.fastener;
        let fh = f_h_k(f, 350.0, 0.0);
        let cap = johansen(
            f,
            ShearConfig::TimberDouble {
                t1: 40.0,
                t2: 100.0,
                fh1: fh,
                fh2: fh,
            },
            r.values
                .iter()
                .find(|x| x.symbol == "Fax,Rk")
                .unwrap()
                .value
                * 1000.0,
        );
        let nef = k_ef(f, 2, 84.0, 0.0);
        let rd = 0.9 * 2.0 * cap.f_v_rk * nef / 1.3;
        let lat = &r.cases[0].checks[0];
        assert!(
            (lat.utilization - 5000.0 / rd).abs() < 1e-9,
            "{} vs {}",
            lat.utilization,
            5000.0 / rd
        );
        assert_eq!(r.fasteners, 2);
        assert_eq!(r.shear_planes, 2);
        assert!((r.a4 - 80.0).abs() < 1e-9);
    }

    #[test]
    fn perpendicular_force_uses_k90_and_splitting() {
        let mut s = spec();
        s.angle_deg = 90.0;
        let r = check_joint(&s, &[case(8.0)]);
        let c = &r.cases[0];
        assert!((c.alpha1 - 0.0).abs() < 1e-9);
        assert!((c.alpha2 - 90.0).abs() < 1e-9);
        assert!(c
            .checks
            .iter()
            .any(|k| k.reference.starts_with("EC5 8.1.4")));
    }

    #[test]
    fn moment_group() {
        // 2 × 2 buloane, M = 1 kNm: forța pe tijă = M·r/Σr²
        let mut s = spec();
        s.joint = JointType::TimberSingle;
        s.member1 = c24(100.0, 200.0);
        s.rows = 2;
        s.per_row = 2;
        s.a1 = 200.0;
        s.a2 = 100.0;
        let mut c = case(0.0);
        c.m = 1.0;
        let r = check_joint(&s, &[c]);
        let rr = (100.0f64 * 100.0 + 50.0 * 50.0).sqrt();
        let exp = 1e6 * rr / (4.0 * rr * rr) / 1000.0;
        assert!(
            (r.cases[0].f_max - exp).abs() < 1e-9,
            "{} vs {exp}",
            r.cases[0].f_max
        );
    }

    #[test]
    fn required_count_grows_with_force() {
        let s = spec();
        let (n1, _) = required_per_row(&s, &[case(5.0)], 20).unwrap();
        let (n2, _) = required_per_row(&s, &[case(20.0)], 20).unwrap();
        assert!(n2 > n1, "{n1} {n2}");
    }

    #[test]
    fn spacing_violation_detected() {
        let mut s = spec();
        s.a1 = 30.0;
        let r = check_joint(&s, &[case(1.0)]);
        let sp = r.cases[0]
            .checks
            .iter()
            .find(|c| c.title.starts_with("Distanțe"))
            .unwrap();
        assert!(sp.utilization > 1.0);
    }

    #[test]
    fn seismic_hierarchy() {
        let mut s = spec();
        s.seismic = true;
        let r = check_joint(&s, &[case(1.0)]);
        assert!(r.geometry.iter().any(|c| c.reference.starts_with("NP 005")));
        // în gruparea seismică capacitatea zonei disipative scade cu βsd
        let mut c = case(1.0);
        c.duration = LoadDuration::Instantaneous;
        let lateral = |r: &JointReport| {
            r.cases[0]
                .checks
                .iter()
                .find(|k| k.title.starts_with("Capacitatea laterală"))
                .expect("verificarea tijei")
                .utilization
        };
        let base = lateral(&check_joint(&s, std::slice::from_ref(&c)));
        c.seismic = true;
        let seis = lateral(&check_joint(&s, &[c]));
        assert!((seis * BETA_SD - base).abs() < 1e-9, "{base} {seis}");
    }

    #[test]
    fn nailed_steel_plate_both_faces() {
        let mut f = Fastener::new(FastenerKind::NailRing, 4.0, 50.0, 600.0);
        f.predrilled = false;
        let s = JointSpec {
            joint: JointType::SteelSingle { plate_t: 2.0 },
            fastener: f,
            member1: c24(80.0, 120.0),
            member2: None,
            angle_deg: 0.0,
            both_faces: true,
            rows: 3,
            per_row: 4,
            a1: 40.0,
            a2: 28.0,
            a3: 60.0,
            service_class: ServiceClass::SC2,
            seismic: false,
            member2_end: false,
            skip_spacing: false,
            strap: None,
        };
        let r = check_joint(&s, &[case(20.0)]);
        assert_eq!(r.fasteners, 24);
        assert!(
            r.cases[0].f_max > 0.8 && r.cases[0].f_max < 0.85,
            "{}",
            r.cases[0].f_max
        );
        assert!(r.k_ser_joint > 0.0);
    }

    #[test]
    fn bolt_uplift() {
        let s = JointSpec {
            joint: JointType::SteelSingle { plate_t: 12.0 },
            fastener: Fastener::bolt(12.0, 400.0),
            member1: c24(150.0, 150.0),
            member2: None,
            angle_deg: 0.0,
            both_faces: false,
            rows: 1,
            per_row: 1,
            a1: 0.0,
            a2: 0.0,
            a3: 500.0,
            service_class: ServiceClass::SC2,
            seismic: false,
            member2_end: false,
            skip_spacing: false,
            strap: None,
        };
        let mut c = case(0.0);
        c.v = 3.0;
        c.f_ax = 4.0;
        let r = check_joint(&s, &[c]);
        let checks = &r.cases[0].checks;
        assert!(checks.iter().any(|c| c.title.contains("șaibă")));
        assert!(checks.iter().any(|c| c.title.contains("Ruperea tijei")));
    }
}
