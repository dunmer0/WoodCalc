//! Căpriorul așezat pe pană (cosoroabă, pană intermediară, pană de coamă): crestătură orizontală
//! în căprior și șuruburi bătute de sus, prin căprior, în pană.
//!
//! Geometria, în planul vertical al căpriorului: originea în axa penei, la fața ei de sus; u
//! orizontal spre streașină (în josul pantei), z în sus. Crestătura e un triunghi cu latura
//! orizontală s = t/sin α pe pană, terminată la muchia penei dinspre streașină (u = b_p/2).
//!
//! Forțele căpriorului pe pană: F_v (apasă, +), F_h (spre streașină, +), F_l (în lungul penei).
//! Echilibrul se scrie fără frecare: contactul duce doar forța verticală de apăsare, șuruburile
//! duc împingerea și ridicarea. La un șurub înclinat cu β față de verticală (capul spre streașină):
//! - apăsare (F_v ≥ F_h·tan β): lateral F_h/cos β, contact F_v − F_h·tan β;
//! - ridicare: lateral F_h·cos β + F_v·sin β, axial F_h·sin β − F_v·cos β, contact 0.
//!
//! La coamă, doi căpriori față în față se sprijină unul în altul (tăieturi verticale): partea comună
//! a împingerilor spre interior trece prin contactul lor, nu prin șuruburi.
//!
//! Unități: mm, N/mm²; forțele la intrare în kN, momentele în kNm.

use serde::{Deserialize, Serialize};
use wc_common::units::{in_kg_m3, in_n_mm2};
use wc_common::{v, CheckResult, LoadDuration, ServiceClass};
use wc_ec5::uls::{notch_k_v, Notch};
use wc_materials::coefficients::{gamma_m, k_cr, k_mod, GAMMA_M_CONNECTIONS};
use wc_materials::StrengthClass;

use crate::fastener::{Fastener, FastenerKind};
use crate::joint::{fastener_shear, JointMember, JointSpec, JointType};
use crate::slip::k_ser;
use crate::spacing::{k_ef, screw_spacing};
use crate::step_joint::f_c_alpha;

const SPACING: &str = "Distanțe minime la șuruburi";

/// Unde stă căpriorul pe pană.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatPosition {
    /// Capătul de jos: căpriorul urcă de la pană
    Eave,
    /// Căpriorul trece peste pană
    Over,
    /// Capătul de sus, singur pe toată lățimea penei
    Top,
    /// Capătul de sus la coamă, cu perechea lui: fiecare pe jumătate din pană
    Ridge,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SeatMember {
    pub material: StrengthClass,
    /// Lățimea și înălțimea [mm]
    pub b: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatSpec {
    pub position: SeatPosition,
    pub rafter: SeatMember,
    pub purlin: SeatMember,
    /// Panta căpriorului [°]
    pub slope_deg: f64,
    /// Adâncimea crestăturii, perpendicular pe căprior [mm]
    pub depth: f64,
    pub fastener: Fastener,
    /// Șuruburi pe un căprior, unul lângă altul pe lățimea lui, la distanța a2 [mm]
    pub count: usize,
    pub a2: f64,
    /// Înclinarea șurubului față de verticală [°]: 0 = vertical, panta = perpendicular pe căprior
    pub tilt_deg: f64,
    /// Unde intră șurubul în pană, față de axa ei, spre streașină [mm]
    pub screw_u: f64,
    /// Cât trece căpriorul de axa penei, pe orizontală, la capătul de jos sau de sus [mm]
    pub tail: f64,
    /// kc,90 al penei (EC5 6.1.5)
    #[serde(default = "wc_common::defaults::one")]
    pub k_c90: f64,
    pub service_class: ServiceClass,
    /// Plăcuțe-ancoră pană-căprior, una pe fiecare față a căpriorului: duc ridicarea din vânt
    #[serde(default)]
    pub anchor: Option<SeatAnchor>,
}

/// Două plăcuțe-ancoră identice, cu valorile din agrementul lor pentru direcția F1 (în lungul lor).
/// Agrementul nu dă capacitate pe orizontală, deci împingerea rămâne în șuruburi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatAnchor {
    pub model: String,
    /// Lungimea unei plăcuțe [mm]
    pub length: f64,
    /// Cuiele unei plăcuțe, pe ambele piese
    pub nails: usize,
    /// Capacitatea caracteristică a cuielor și a tablei, pentru amândouă plăcuțele, la ρk 350 [kN]
    pub f_nail_k: f64,
    pub f_steel_k: f64,
    #[serde(default)]
    pub eta: String,
}

/// γ_M al tablei plăcuței-ancoră (SR EN 1993-1-1/NA, γ_M2: ruperea în secțiunea cu găuri)
use wc_materials::steel::GAMMA_M2 as GAMMA_M_ANCHOR;
/// Ultimul cui e la atât de capătul plăcuței [mm] (ETA-08/0186, anexa A)
const ANCHOR_END: f64 = 20.0;

/// Forțele căpriorului pe pană și eforturile lui lângă reazem, la o ipoteză (sau pe o acțiune).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SeatForces {
    /// Apasă pe pană (+) [kN]
    #[serde(default)]
    pub fv: f64,
    /// Orizontal, spre streașină (+) [kN]
    #[serde(default)]
    pub fh: f64,
    /// În lungul penei [kN]
    #[serde(default)]
    pub fl: f64,
    /// F_h al căpriorului pereche de la coamă (+ spre streașina lui) [kN]
    #[serde(default)]
    pub fh_mate: f64,
    /// Căpriorul care trece peste pană: N (+ întindere), V de o parte și de alta, M pe reazem
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub v1: f64,
    #[serde(default)]
    pub v2: f64,
    #[serde(default)]
    pub m: f64,
}

impl SeatForces {
    /// Toate forțele, la rând
    pub fn row(&self) -> [f64; 8] {
        [
            self.fv,
            self.fh,
            self.fl,
            self.fh_mate,
            self.n,
            self.v1,
            self.v2,
            self.m,
        ]
    }
    /// self + k·o
    pub fn plus(&self, o: &Self, k: f64) -> Self {
        Self {
            fv: self.fv + k * o.fv,
            fh: self.fh + k * o.fh,
            fl: self.fl + k * o.fl,
            fh_mate: self.fh_mate + k * o.fh_mate,
            n: self.n + k * o.n,
            v1: self.v1 + k * o.v1,
            v2: self.v2 + k * o.v2,
            m: self.m + k * o.m,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatCase {
    pub name: String,
    pub duration: LoadDuration,
    #[serde(flatten)]
    pub forces: SeatForces,
}

/// Geometria rezultată [mm].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SeatGeometry {
    /// Lungimea de rezemare s, pe orizontală, și adâncimea crestăturii folosită
    pub seat: f64,
    pub depth: f64,
    /// Înălțimea rămasă a căpriorului în dreptul crestăturii
    pub h_ef: f64,
    /// Lungimea șurubului în căprior și în pană
    pub l_rafter: f64,
    pub l_purlin: f64,
    /// De la șurub (la mijlocul căpriorului) la capătul căpriorului, în lungul fibrelor
    pub a3: f64,
    /// De la mijlocul șurubului din pană la muchia ei dinspre streașină și la cea opusă
    pub edge_out: f64,
    pub edge_in: f64,
    /// Vârful șurubului: poziția față de axa penei și adâncimea sub fața ei de sus
    pub tip_u: f64,
    pub tip_z: f64,
    /// Cât stă axa căpriorului peste axa penei, perpendicular pe căprior
    pub rise: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatCaseResult {
    pub name: String,
    #[serde(flatten)]
    pub forces: SeatForces,
    /// Contactul pe pană, forța laterală și cea axială pe un șurub [kN]
    pub contact: f64,
    pub lateral: f64,
    pub axial: f64,
    pub checks: Vec<CheckResult>,
    /// Fără distanțele minime ale șuruburilor, aceleași în toate ipotezele
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatReport {
    pub geometry: SeatGeometry,
    pub layout: Vec<CheckResult>,
    pub cases: Vec<SeatCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    /// Rigiditatea la lunecare a tuturor șuruburilor, Kser (EC5 7.1) [kN/mm]
    pub k_ser: f64,
    pub notes: Vec<String>,
}

/// Crestătura cu adâncimea cerută, limitată la lățimea disponibilă a penei: (s, t).
fn seat_of(s: &SeatSpec) -> (f64, f64) {
    let max = if s.position == SeatPosition::Ridge {
        s.purlin.b / 2.0
    } else {
        s.purlin.b
    };
    let sin = s.slope_deg.to_radians().sin();
    if sin * max <= s.depth.max(0.0) {
        (max, max * sin)
    } else {
        (s.depth.max(0.0) / sin, s.depth.max(0.0))
    }
}

pub fn seat_geometry(s: &SeatSpec) -> SeatGeometry {
    let a = s.slope_deg.to_radians();
    let b = s.tilt_deg.to_radians();
    let half = s.purlin.b / 2.0;
    let (seat, depth) = seat_of(s);
    // adâncimea crestăturii în dreptul șurubului
    let at = ((s.screw_u - (half - seat)).max(0.0) * a.sin()).min(depth);
    let l_rafter = (s.rafter.h - at) / (a - b).cos();
    let l_purlin = (s.fastener.length - l_rafter).max(0.0);
    let mid_u = s.screw_u + l_rafter / 2.0 * b.sin();
    let a3 = match s.position {
        SeatPosition::Eave => (s.tail - mid_u) / a.cos(),
        SeatPosition::Top | SeatPosition::Ridge => (s.tail + mid_u) / a.cos(),
        SeatPosition::Over => f64::INFINITY,
    };
    SeatGeometry {
        seat,
        depth,
        h_ef: s.rafter.h - depth,
        l_rafter,
        l_purlin,
        a3: a3.min(1e4),
        edge_out: half - s.screw_u + l_purlin / 2.0 * b.sin(),
        edge_in: half + s.screw_u - l_purlin / 2.0 * b.sin(),
        tip_u: s.screw_u - l_purlin * b.sin(),
        tip_z: l_purlin * b.cos(),
        rise: s.purlin.h / 2.0 * a.cos() + (half - seat) * a.sin() + s.rafter.h / 2.0,
    }
}

/// Plăcuțele-ancoră la ridicarea `up` [kN]: cuiele, tabla și despicarea celor două piese
/// (ETA-08/0186, 2.2 și anexa B, relația B.1).
fn anchor_checks(s: &SeatSpec, a: &SeatAnchor, up: f64, k_conn: f64) -> Vec<CheckResult> {
    let rho = in_kg_m3(
        s.rafter
            .material
            .props()
            .rho_k
            .min(s.purlin.material.props().rho_k),
    );
    let dens = (rho / 350.0).min(1.0).sqrt();
    let nail = k_conn * dens * a.f_nail_k;
    let steel = a.f_steel_k / GAMMA_M_ANCHOR;
    let mut out = vec![CheckResult::new_or_zero(
        a.eta.as_str(),
        "Plăcuțele-ancoră la ridicarea din vânt",
        up / nail.min(steel),
        vec![
            v("F1,Ed", up, "kN"),
            v("FRk,H", a.f_nail_k, "kN"),
            v("FRk,S", a.f_steel_k, "kN"),
            v("k_dens", dens, ""),
            v("F1,Rd", nail.min(steel), "kN"),
        ],
    )];
    let ca = s.slope_deg.to_radians().cos();
    for (name, m, f) in [
        ("penei", &s.purlin, up),
        ("căpriorului", &s.rafter, up * ca),
    ] {
        let he = (a.length / 2.0 - ANCHOR_END).clamp(1.0, m.h * 0.999);
        let rd = k_conn * 14.0 * m.b * (he / (1.0 - he / m.h)).sqrt() / 1000.0;
        out.push(CheckResult::new_or_zero(
            "EC5 8.1.4 (8.4)",
            format!("Despicarea {name} la plăcuțele-ancoră"),
            f / rd,
            vec![
                v("F90,Ed", f, "kN"),
                v("he", he, "mm"),
                v("h", m.h, "mm"),
                v("b", m.b, "mm"),
                v("F90,Rd", rd, "kN"),
            ],
        ));
    }
    out
}

pub fn check_seat(s: &SeatSpec, cases: &[SeatCase]) -> SeatReport {
    let g = seat_geometry(s);
    let (sa, ca) = s.slope_deg.to_radians().sin_cos();
    let (sb, cb) = s.tilt_deg.to_radians().sin_cos();
    let half = s.purlin.b / 2.0;
    let f = &s.fastener;
    let n = s.count.max(1) as f64;
    let (pr, pp) = (s.rafter.material.props(), s.purlin.material.props());
    let (rho_r, rho_p) = (in_kg_m3(pr.rho_k), in_kg_m3(pp.rho_k));
    let (kind_r, kind_p) = (s.rafter.material.kind(), s.purlin.material.kind());

    // ---------------- alcătuirea ----------------
    let mut layout = vec![CheckResult::new(
        "regulă constructivă",
        "Adâncimea crestăturii, cel mult o treime din căprior",
        g.depth / (s.rafter.h / 3.0),
        vec![
            v("t", g.depth, "mm"),
            v("h/3", s.rafter.h / 3.0, "mm"),
            v("s", g.seat, "mm"),
        ],
    )];
    let pen_min = 6.0 * f.d;
    layout.push(CheckResult::new(
        "EC5 8.7.2(3)",
        "Filetul în pană, cel puțin 6·d",
        pen_min / g.l_purlin.min(f.thread_length()).max(1e-9),
        vec![
            v("l_pană", g.l_purlin, "mm"),
            v("l_filet", f.thread_length(), "mm"),
            v("6·d", pen_min, "mm"),
        ],
    ));
    let cover = s.purlin.h - g.tip_z;
    layout.push(CheckResult::new(
        "regulă constructivă",
        "Vârful șurubului rămâne în pană",
        if cover > 0.0 {
            10.0 / cover
        } else {
            f64::INFINITY
        },
        vec![
            v("sub vârf", cover, "mm"),
            v("minim", 10.0, "mm"),
            v("h_pană", s.purlin.h, "mm"),
        ],
    ));

    // ---------------- capacitatea unui șurub ----------------
    let js = JointSpec {
        joint: JointType::TimberSingle,
        fastener: *f,
        member1: JointMember {
            material: s.rafter.material,
            t: g.l_rafter,
            h: s.rafter.b,
        },
        member2: Some(JointMember {
            material: s.purlin.material,
            t: g.l_purlin.max(1e-6),
            h: s.purlin.b,
        }),
        angle_deg: 90.0,
        both_faces: false,
        rows: s.count.max(1),
        per_row: 1,
        a1: 0.0,
        a2: s.a2,
        a3: g.a3,
        service_class: s.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: true,
        strap: None,
    };
    // axa șurubului e perpendiculară pe fibrele penei, oricât ar fi de înclinat
    let axial = crate::axial::axial_capacity(
        f,
        rho_p,
        rho_r,
        g.l_purlin,
        g.l_rafter,
        90.0,
        in_n_mm2(pr.f_c90_k),
    );
    // doi căpriori la coamă: șuruburile lor se încrucișează în pană, deci se decalează pe lățime
    let shift = if s.position == SeatPosition::Ridge && g.tip_u < f.d {
        1.5 * f.d
    } else {
        0.0
    };
    let a4 = (s.rafter.b - (n - 1.0) * s.a2) / 2.0 - shift;

    let results: Vec<SeatCaseResult> = cases
        .iter()
        .map(|c| {
            let q = &c.forces;
            let kr = k_mod(kind_r, s.service_class, c.duration);
            let kp = k_mod(kind_p, s.service_class, c.duration);
            let k_conn = kr.min(kp) / GAMMA_M_CONNECTIONS;
            let mut checks = Vec::new();

            // la coamă căpriorii se împing unul în altul
            let butt = if s.position == SeatPosition::Ridge {
                (-q.fh).min(-q.fh_mate).max(0.0)
            } else {
                0.0
            };
            let fh = q.fh + butt;
            let press = q.fv - fh * sb / cb;
            let (contact, lat, ax) = if press >= 0.0 {
                (press, fh / cb, 0.0)
            } else if s.anchor.is_some() {
                // plăcuțele duc ridicarea; șurubul rămâne cu împingerea
                (0.0, fh * cb, (fh * sb).max(0.0))
            } else {
                (0.0, fh * cb + q.fv * sb, fh * sb - q.fv * cb)
            };
            if let Some(a) = s.anchor.as_ref().filter(|_| q.fv < -1e-9) {
                checks.extend(anchor_checks(s, a, -q.fv, k_conn));
            }

            // compresiunea pe suprafața crestăturii
            let sigma_n = contact * 1000.0;
            let ext = s.rafter.b.min(30.0);
            let a_ef = (s.rafter.b + 2.0 * ext) * g.seat;
            let fc90 = kp * in_n_mm2(pp.f_c90_k) / gamma_m(kind_p);
            let sp = sigma_n / a_ef;
            checks.push(CheckResult::new_or_zero(
                "EC5 6.1.5 (6.3)",
                "Compresiunea penei sub căprior, ⊥ fibre",
                sp / (s.k_c90 * fc90),
                vec![
                    v("Fc", contact, "kN"),
                    v("A_ef", a_ef, "mm²"),
                    v("σc,90,d", sp, "N/mm²"),
                    v("kc,90", s.k_c90, ""),
                    v("fc,90,d", fc90, "N/mm²"),
                ],
            ));
            let ang = 90.0 - s.slope_deg;
            let fca = kr * f_c_alpha(s.rafter.material, ang) / gamma_m(kind_r);
            let sr = sigma_n / (s.rafter.b * g.seat);
            checks.push(CheckResult::new_or_zero(
                "EC5 6.2.2 (6.16)",
                "Compresiunea căpriorului pe crestătură, oblic",
                sr / fca,
                vec![
                    v("s", g.seat, "mm"),
                    v("σc,α,d", sr, "N/mm²"),
                    v("fc,α,d", fca, "N/mm²"),
                    v("α", ang, "°"),
                ],
            ));
            if butt > 0.0 {
                let fcb = kr * f_c_alpha(s.rafter.material, s.slope_deg) / gamma_m(kind_r);
                let sb = butt * 1000.0 / (s.rafter.b * g.h_ef / ca);
                checks.push(CheckResult::new_or_zero(
                    "EC5 6.2.2 (6.16)",
                    "Contactul dintre căpriori la coamă",
                    sb / fcb,
                    vec![
                        v("H", butt, "kN"),
                        v("σc,α,d", sb, "N/mm²"),
                        v("fc,α,d", fcb, "N/mm²"),
                    ],
                ));
            }

            // șuruburile: lateral
            let fx = lat.abs() * 1000.0 / n;
            let fy = q.fl.abs() * 1000.0 / n;
            let fr = fx.hypot(fy);
            let a1 = fy.atan2(fx).to_degrees();
            let a2 = 90.0 - a1;
            let sh = fastener_shear(&js, a1, a2);
            let kef = k_ef(f, s.count.max(1), s.a2, a2);
            let f_v_rd = k_conn * sh.cap.f_v_rk * kef;
            let u_lat = if fr <= 1e-9 { 0.0 } else { fr / f_v_rd };
            checks.push(CheckResult::new_or_zero(
                "EC5 8.2 (8.6)",
                "Șurubul la forfecare (împingerea căpriorului)",
                u_lat,
                vec![
                    v("F_v,Ed", fr / 1000.0, "kN"),
                    v("α1", a1, "°"),
                    v("α2", a2, "°"),
                    v("t1", g.l_rafter, "mm"),
                    v("t2", g.l_purlin, "mm"),
                    v("Fv,Rk", sh.cap.f_v_rk / 1000.0, "kN"),
                    v("nef/n", kef, ""),
                    v("Fv,Rd", f_v_rd / 1000.0, "kN"),
                ],
            ));
            // axial
            let fa = ax * 1000.0 / n;
            let u_ax = if fa > 1e-9 {
                let rd = k_conn * axial.f_ax_rk * n.powf(-0.1);
                checks.push(CheckResult::new_or_zero(
                    axial.reference.as_str(),
                    "Smulgerea șurubului (ridicarea din vânt)",
                    fa / rd,
                    vec![
                        v("F_ax,Ed", fa / 1000.0, "kN"),
                        v("Fax,Rk", axial.f_ax_rk / 1000.0, "kN"),
                        v("nef/n", n.powf(-0.1), ""),
                        v("Fax,Rd", rd / 1000.0, "kN"),
                    ],
                ));
                checks.push(CheckResult::new_or_zero(
                    "SR EN 1993-1-8 Tabel 3.4",
                    "Ruperea șurubului la întindere",
                    fa / axial.steel_rd,
                    vec![
                        v("F_t,Ed", fa / 1000.0, "kN"),
                        v("F_t,Rd", axial.steel_rd / 1000.0, "kN"),
                    ],
                ));
                fa / rd
            } else {
                0.0
            };
            if u_ax > 0.0 && u_lat > 0.0 {
                checks.push(CheckResult::new(
                    "EC5 8.3.3 (8.29) / 8.7.3",
                    "Interacțiune axial + lateral",
                    u_ax * u_ax + u_lat * u_lat,
                    vec![],
                ));
            }

            // despicarea penei la împingerea laterală
            if lat.abs() > 1e-9 {
                let edge = if fh >= 0.0 {
                    half - s.screw_u
                } else {
                    half + s.screw_u
                };
                let he = edge.clamp(1.0, s.purlin.b * 0.999);
                let b_ef = g.tip_z.min(s.purlin.h);
                let rd = k_conn * 14.0 * b_ef * (he / (1.0 - he / s.purlin.b)).sqrt() / 1000.0;
                let ed = (lat * cb).abs() / 2.0;
                checks.push(CheckResult::new_or_zero(
                    "EC5 8.1.4 (8.4)",
                    "Despicarea penei (forță ⊥ fibre)",
                    ed / rd,
                    vec![
                        v("F_v,Ed", ed, "kN"),
                        v("he", he, "mm"),
                        v("h", s.purlin.b, "mm"),
                        v("b", b_ef, "mm"),
                        v("F90,Rd", rd, "kN"),
                    ],
                ));
            }

            // distanțele șurubului: minimele nesolicitate sunt obligatorii; spre un capăt sau o
            // margine solicitată mai apropiate decât minimul lor, capacitatea scade proporțional
            let mr = screw_spacing(f, rho_r, a1);
            let mp = screw_spacing(f, rho_p, a2);
            let mut need = vec![
                ("a4,căprior", a4, mr.a4_c),
                ("a4,pană ext.", g.edge_out, mp.a4_c),
                ("a4,pană int.", g.edge_in, mp.a4_c),
            ];
            if s.position != SeatPosition::Over {
                need.push(("a3,căprior", g.a3, mr.a3_c));
            }
            if s.count > 1 {
                need.push(("a2", s.a2, mr.a2.max(mp.a1)));
            }
            let ratio = |have: f64, min: f64| {
                if have > 0.0 {
                    min / have
                } else {
                    f64::INFINITY
                }
            };
            checks.push(CheckResult::new(
                mr.table,
                SPACING,
                need.iter().map(|x| ratio(x.1, x.2)).fold(0.0, f64::max),
                need.iter()
                    .flat_map(|&(name, have, min)| {
                        [v(name, have, "mm"), v(&format!("{name},min"), min, "mm")]
                    })
                    .collect(),
            ));
            if u_lat > 0.0 {
                let mut near = Vec::new();
                if fy > 1e-9 {
                    near.push(("a4,căprior", a4, mr.a4_t, fy));
                }
                if fx > 1e-9 {
                    let edge = if fh > 0.0 { g.edge_out } else { g.edge_in };
                    near.push(("a4,pană", edge, mp.a4_t, fx));
                    // capătul de jos e solicitat când căpriorul e tras spre coamă, cel de sus
                    // când e tras spre streașină
                    let end = match s.position {
                        SeatPosition::Eave => fh < 0.0,
                        SeatPosition::Top | SeatPosition::Ridge => fh > 0.0,
                        SeatPosition::Over => false,
                    };
                    if end {
                        near.push(("a3,căprior", g.a3, mr.a3_t, fx));
                    }
                }
                let worst = near
                    .iter()
                    .map(|&(name, have, min, force)| {
                        let k = (1.0 / ratio(have, min)).min(1.0);
                        (name, have, min, k, force / (k * f_v_rd))
                    })
                    .max_by(|x, y| x.4.total_cmp(&y.4));
                if let Some((name, have, min, k, u)) = worst {
                    if k < 1.0 {
                        checks.push(CheckResult::new(
                            "EC5 Tabel 8.2, redus proporțional",
                            "Șurubul spre un capăt sau o margine solicitată",
                            u,
                            vec![
                                v(name, have, "mm"),
                                v(&format!("{name},t,min"), min, "mm"),
                                v("k", k, ""),
                                v("k·Fv,Rd", k * f_v_rd / 1000.0, "kN"),
                            ],
                        ));
                    }
                }
            }

            // căpriorul slăbit de crestătură
            let fvd = kr * in_n_mm2(pr.f_v_k) / gamma_m(kind_r);
            let (shear, kv, reference) = if s.position == SeatPosition::Over {
                // crestătura e jos, în zona comprimată de momentul de pe reazem: fără k_v
                (q.v1.abs().max(q.v2.abs()), 1.0, "EC5 6.1.7 (6.13)")
            } else {
                let (x, i) = if s.position == SeatPosition::Eave {
                    (0.0, if sa > 1e-6 { ca / sa } else { 0.0 })
                } else {
                    (g.seat / 2.0 / ca, sa / ca)
                };
                let nk = Notch {
                    h_ef: g.h_ef,
                    x,
                    i,
                    opposite: false,
                };
                (
                    (contact * ca).max(0.0),
                    notch_k_v(&nk, s.rafter.h, kind_r),
                    "EC5 6.5.2 (6.60)",
                )
            };
            let b_ef = k_cr(kind_r) * s.rafter.b;
            let tau = 1.5 * shear * 1000.0 / (b_ef * g.h_ef);
            checks.push(CheckResult::new_or_zero(
                reference,
                "Forfecarea căpriorului în dreptul crestăturii",
                tau / (kv * fvd),
                vec![
                    v("V", shear, "kN"),
                    v("h_ef", g.h_ef, "mm"),
                    v("b_ef", b_ef, "mm"),
                    v("τd", tau, "N/mm²"),
                    v("kv", kv, ""),
                    v("fv,d", fvd, "N/mm²"),
                ],
            ));
            if s.position == SeatPosition::Over && (q.m.abs() > 1e-9 || q.n.abs() > 1e-9) {
                let k = kr / gamma_m(kind_r);
                let sm = q.m.abs() * 1e6 / (s.rafter.b * g.h_ef * g.h_ef / 6.0);
                let sn = q.n.abs() * 1000.0 / (s.rafter.b * g.h_ef);
                let fm = k * in_n_mm2(pr.f_m_k);
                let (fnd, r, un) = if q.n >= 0.0 {
                    let x = k * in_n_mm2(pr.f_t0_k);
                    (x, "EC5 6.2.3 (6.17)", sn / x)
                } else {
                    let x = k * in_n_mm2(pr.f_c0_k);
                    (x, "EC5 6.2.4 (6.19)", (sn / x).powi(2))
                };
                checks.push(CheckResult::new_or_zero(
                    r,
                    "Căpriorul slăbit de crestătură, M + N pe reazem",
                    un + sm / fm,
                    vec![
                        v("M", q.m, "kNm"),
                        v("N", q.n, "kN"),
                        v("h_ef", g.h_ef, "mm"),
                        v("σm,d", sm, "N/mm²"),
                        v("fm,d", fm, "N/mm²"),
                        v("σN,d", sn, "N/mm²"),
                        v("fN,d", fnd, "N/mm²"),
                    ],
                ));
            }
            // distanțele minime nu depind de forțe: intră în total, nu în utilizarea ipotezei
            let max = checks
                .iter()
                .filter(|x| x.title != SPACING)
                .map(|x| x.utilization)
                .fold(0.0, f64::max);
            SeatCaseResult {
                name: c.name.clone(),
                forces: *q,
                contact,
                lateral: fr / 1000.0,
                axial: ax / n,
                checks,
                max_utilization: max,
            }
        })
        .collect();

    let governing = (0..results.len()).max_by(|&i, &j| {
        results[i]
            .max_utilization
            .total_cmp(&results[j].max_utilization)
    });
    let max_utilization = layout
        .iter()
        .map(|x| x.utilization)
        .chain(
            results
                .iter()
                .flat_map(|c| c.checks.iter().map(|x| x.utilization)),
        )
        .fold(0.0, f64::max);
    let mut notes = vec![
        "Frecarea dintre căprior și pană nu se ia în calcul: împingerea merge toată în șuruburi."
            .to_string(),
        "Dacă șurubul e mai aproape de un capăt sau de o margine solicitată decât cere Tabelul 8.2, capacitatea lui la forfecare se reduce în raportul distanțelor (ca factorul de geometrie din NDS); EC5 nu dă o regulă pentru forțe mici."
            .to_string(),
    ];
    if s.position == SeatPosition::Eave {
        notes.push(format!(
            "Capătul de jos al căpriorului trebuie să treacă cu {:.0} mm de axa penei (streașina).",
            s.tail
        ));
    }
    if shift > 0.0 {
        notes.push(format!("La coamă șuruburile celor doi căpriori se încrucișează în pană: se bat decalat, la {shift:.0} mm de mijlocul căpriorului, unul într-o parte și unul în cealaltă."));
    }
    if f.kind == FastenerKind::Screw && !axial.note.is_empty() {
        notes.push(axial.note);
    }
    SeatReport {
        geometry: g,
        layout,
        cases: results,
        governing,
        max_utilization,
        k_ser: s.count as f64 * k_ser(f, in_kg_m3(pr.rho_mean), Some(in_kg_m3(pp.rho_mean)))
            / 1000.0,
        notes,
    }
}

/// Alege șurubul: prima tijă din listă (de la cea mai mică) cu care trec toate ipotezele, cu
/// adâncimea crestăturii, înclinarea și poziția potrivite; dacă niciuna nu trece, cea mai apropiată.
pub fn design_seat(base: &SeatSpec, cases: &[SeatCase], fasteners: &[Fastener]) -> SeatSpec {
    let half = base.purlin.b / 2.0;
    let mut best: Option<(f64, SeatSpec)> = None;
    for f in fasteners {
        for count in [1usize, 2] {
            let mut here: Option<(f64, SeatSpec)> = None;
            for depth in [
                base.rafter.h / 6.0,
                base.rafter.h / 5.0,
                base.rafter.h / 4.0,
                base.rafter.h / 3.0,
            ] {
                let mut s = SeatSpec {
                    fastener: *f,
                    count,
                    depth: depth.floor(),
                    ..base.clone()
                };
                let seat = seat_of(&s).0;
                let rho = in_kg_m3(s.rafter.material.props().rho_k);
                let m = screw_spacing(f, rho, 0.0);
                // pe lățimea căpriorului = ⊥ fibrele lui, dar în lungul fibrelor penei
                s.a2 = m.a2.max(m.a1).ceil();
                // la coamă șurubul ⟂ pe căprior intră mai departe de capăt; în rest cel vertical
                let tilts = match s.position {
                    SeatPosition::Ridge | SeatPosition::Top => [1.0, 0.5, 0.0],
                    // înclinat iese prin capătul căpriorului dacă streașina e scurtă
                    _ if base.slope_deg <= 40.0 => [0.0; 3],
                    _ => [0.0, 0.5, 1.0],
                };
                for k in tilts {
                    // în axa penei, cât mai departe de o margine sau de cealaltă (spre care împinge
                    // căpriorul contează mai mult), la mijlocul rezemării, la mijlocul jumătății
                    let far = (half - m.a4_c.ceil()).max(0.0);
                    for u in [0.0, -far, far, half - seat / 2.0, half / 2.0] {
                        let good = here.as_ref().is_some_and(|h: &(f64, SeatSpec)| h.0 <= 1.0);
                        if good || u < half - seat - 1e-9 {
                            continue;
                        }
                        s.tilt_deg = k * base.slope_deg;
                        s.screw_u = u;
                        // alcătuirea singură nu trece: nu are rost calculul pe ipoteze
                        let mut r = check_seat(&s, &[]).max_utilization;
                        if r <= 1.0 {
                            r = r.max(check_seat(&s, cases).max_utilization);
                        } else {
                            r += 10.0;
                        }
                        if here.as_ref().is_none_or(|h| r < h.0 - 1e-9) {
                            here = Some((r, s.clone()));
                        }
                    }
                }
            }
            let Some(h) = here else { continue };
            let ok = h.0 <= 1.0;
            if best.as_ref().is_none_or(|b| h.0 < b.0) {
                best = Some(h);
            }
            if ok {
                return best.unwrap().1;
            }
        }
    }
    best.map_or_else(|| base.clone(), |b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screw(l: f64) -> Fastener {
        let mut f = Fastener::new(FastenerKind::Screw, 8.0, l, 1000.0);
        f.d_core = Some(5.4);
        f.thread_length = Some(100.0);
        f.head_d = Some(14.5);
        f.f_ax_k = Some(11.7);
        f.f_head_k = Some(10.5);
        f.rho_a = Some(350.0);
        f.m_y_k_nm = Some(20.1);
        f.f_tens_k_kn = Some(20.1);
        f.predrilled = true;
        f
    }
    fn spec(position: SeatPosition) -> SeatSpec {
        let m = |b, h| SeatMember {
            material: StrengthClass::C24,
            b,
            h,
        };
        SeatSpec {
            position,
            rafter: m(80.0, 160.0),
            purlin: m(120.0, 200.0),
            slope_deg: 30.0,
            depth: 30.0,
            fastener: screw(280.0),
            count: 1,
            a2: 0.0,
            tilt_deg: 0.0,
            screw_u: 30.0,
            tail: 200.0,
            k_c90: 1.0,
            service_class: ServiceClass::SC2,
            anchor: None,
        }
    }
    fn case(fv: f64, fh: f64) -> SeatCase {
        SeatCase {
            name: "x".into(),
            duration: LoadDuration::ShortTerm,
            forces: SeatForces {
                fv,
                fh,
                ..Default::default()
            },
        }
    }
    fn find<'a>(r: &'a SeatCaseResult, t: &str) -> &'a CheckResult {
        r.checks.iter().find(|c| c.title.starts_with(t)).unwrap()
    }

    #[test]
    fn geometry_and_bearing_by_hand() {
        // t = 30, α = 30°: s = 30/sin 30° = 60 mm; rămân 130 mm
        let s = spec(SeatPosition::Eave);
        let g = seat_geometry(&s);
        assert!((g.seat - 60.0).abs() < 1e-9 && (g.h_ef - 130.0).abs() < 1e-9);
        // la u = 30 crestătura are 15 mm: (160 − 15)/cos 30° = 167,4 mm în căprior
        assert!((g.l_rafter - 145.0 / 30f64.to_radians().cos()).abs() < 1e-9);
        // Fv = 6 kN: pană 6000/((80 + 60)·60) = 0,714 N/mm²; fc,90,d = 0,9·2,5/1,3 = 1,731
        let r = check_seat(&s, &[case(6.0, 0.0)]);
        let c = find(&r.cases[0], "Compresiunea penei");
        assert!((c.utilization - (6000.0 / 8400.0) / (0.9 * 2.5 / 1.3)).abs() < 1e-9);
        // căprior: 6000/(80·60) = 1,25; fc,60,k = 21/(8,4·0,75 + 0,25) = 3,206
        let c = find(&r.cases[0], "Compresiunea căpriorului");
        assert!((c.utilization - 1.25 / (0.9 * 21.0 / (8.4 * 0.75 + 0.25) / 1.3)).abs() < 1e-9);
        assert_eq!(r.cases[0].lateral, 0.0);
    }

    #[test]
    fn forces_balance_for_any_screw_tilt() {
        for (fv, fh) in [
            (5.0, 2.0),
            (-3.0, 1.0),
            (-2.0, -1.5),
            (1.0, 4.0),
            (4.0, -2.0),
        ] {
            for tilt in [0.0, 15.0, 30.0] {
                let mut s = spec(SeatPosition::Eave);
                s.tilt_deg = tilt;
                let r = &check_seat(&s, &[case(fv, fh)]).cases[0];
                let (sb, cb) = f64::to_radians(tilt).sin_cos();
                assert!(r.contact >= 0.0 && r.axial >= -1e-12);
                // semnul forței laterale: spre streașină și în jos
                let ok = [1.0, -1.0].iter().any(|k| {
                    let l = k * r.lateral;
                    (l * cb + r.axial * sb - fh).abs() < 1e-9
                        && (r.contact + l * sb - r.axial * cb - fv).abs() < 1e-9
                });
                assert!(ok, "{fv} {fh} {tilt}: {r:?}");
            }
        }
    }

    #[test]
    fn uplift_by_hand() {
        // ridicare 2 kN, șurub vertical: fax = 11,7·8·100 = 9360 N în pană, capul 10,5·14,5² = 2208 N
        let r = check_seat(&spec(SeatPosition::Eave), &[case(-2.0, 0.0)]);
        let c = find(&r.cases[0], "Smulgerea");
        let rd = 0.9 / 1.3 * 10.5 * 14.5 * 14.5;
        assert!((c.utilization - 2000.0 / rd).abs() < 1e-9, "{c:?}");
    }

    #[test]
    fn rafters_push_each_other_at_the_ridge() {
        let mut s = spec(SeatPosition::Ridge);
        s.tail = 0.0;
        let mut c = case(3.0, -5.0);
        c.forces.fh_mate = -4.0;
        let r = &check_seat(&s, &[c.clone()]).cases[0];
        // 4 kN trec prin contact, doar 1 kN rămâne pe șurub
        assert!((r.lateral - 1.0).abs() < 1e-9);
        assert!(r.checks.iter().any(|x| x.title.contains("la coamă")));
        // dacă perechea trage, nu există contact
        c.forces.fh_mate = 1.0;
        assert!((check_seat(&s, &[c]).cases[0].lateral - 5.0).abs() < 1e-9);
    }

    #[test]
    fn design_picks_the_first_that_holds() {
        let list: Vec<Fastener> = [200.0, 240.0, 280.0, 320.0].map(screw).to_vec();
        let cs = [case(4.0, 0.8), case(-0.8, 0.1)];
        let s = design_seat(&spec(SeatPosition::Eave), &cs, &list);
        let r = check_seat(&s, &cs);
        assert!(r.max_utilization <= 1.0, "{r:#?}");
        // unul mai scurt nu ține sau nu are filet destul în pană
        for l in list.iter().filter(|l| l.length < s.fastener.length) {
            let t = design_seat(&spec(SeatPosition::Eave), &cs, &[*l]);
            assert!(check_seat(&t, &cs).max_utilization > 1.0);
        }
    }

    #[test]
    fn notch_is_at_most_a_third_of_the_rafter() {
        let limit = |depth: f64| {
            let r = check_seat(
                &SeatSpec {
                    depth,
                    ..spec(SeatPosition::Over)
                },
                &[],
            );
            let c = r.layout.iter().find(|c| c.title.contains("o treime"));
            c.unwrap().utilization
        };
        assert!((limit(40.0) - 40.0 / (160.0 / 3.0)).abs() < 1e-9);
        assert!(limit(53.0) < 1.0 && limit(54.0) > 1.0);
    }

    #[test]
    fn anchor_plates_take_the_uplift_and_leave_the_thrust_to_the_screw() {
        let mut s = spec(SeatPosition::Over);
        let up = case(-5.0, 1.5);
        let screw_only = check_seat(&s, std::slice::from_ref(&up));
        assert!(screw_only.cases[0].axial > 4.9);
        s.anchor = Some(SeatAnchor {
            model: "universal 210".into(),
            length: 210.0,
            nails: 10,
            f_nail_k: 8.64,
            f_steel_k: 10.1,
            eta: "ETA-08/0186".into(),
        });
        let r = check_seat(&s, &[up, case(6.0, 1.5)]);
        let find = |k: usize, t: &str| r.cases[k].checks.iter().find(|c| c.title.contains(t));
        assert!(r.cases[0].axial.abs() < 1e-9);
        assert!((r.cases[0].lateral - 1.5).abs() < 1e-9);
        // cuiele hotărăsc: 0,9 · 8,64 / 1,3 = 5,98 kN < 10,1 / 1,25
        let u = find(0, "Plăcuțele-ancoră la ridicarea")
            .unwrap()
            .utilization;
        assert!((u - 5.0 / (0.9 * 8.64 / 1.3)).abs() < 1e-9, "{u}");
        // B.1: b = 120, h = 200, he = 105 − 20
        let rk = 14.0 * 120.0 * (85.0f64 / (1.0 - 85.0 / 200.0)).sqrt() / 1000.0;
        let split = find(0, "Despicarea penei la plăcuțe").unwrap().utilization;
        assert!((split - 5.0 / (0.9 * rk / 1.3)).abs() < 1e-9, "{split}");
        // când căpriorul apasă, plăcuțele nu lucrează
        assert!(find(1, "Plăcuțele-ancoră").is_none());
    }
}
