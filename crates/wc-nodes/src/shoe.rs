//! Papuc metalic sudat (aparat de reazem): placă de bază, două plăci laterale (U), rigidizări,
//! prins în piesa de lemn cu tije prin plăcile laterale și ancorat în beton.
//!
//! Modelul pieselor e din plăci ([`Plate3`]), ca editorul liber de plăci să poată folosi mai
//! târziu aceleași verificări; șablonul de aici generează plăcile din câteva dimensiuni.
//!
//! Sistemul de axe: z normal pe placa de bază (spre piesă), x în lungul plăcii de bază, în planul
//! plăcilor laterale, y transversal. Originea e punctul în care axa piesei atinge placa de bază.
//! Piesa e înclinată cu `angle_deg` față de normala pe placă (0 = perpendiculară), spre +x.
//!
//! Drumul forțelor:
//! - compresiunea normală pe placa de bază trece prin contactul capătului piesei (tăiat paralel
//!   cu placa); restul (forța tangențială, întinderea, momentul) trece prin tije în plăcile
//!   laterale — calculat cu solverul de noduri (piesa legată de placa fixă prin tije-arc);
//! - plăcile laterale → sudurile de colț pe placa de bază → placa de bază → ancore / beton.

use serde::{Deserialize, Serialize};
use wc_common::{v, CheckResult, LoadDuration, ServiceClass, Value};
use wc_materials::coefficients::{gamma_m, k_mod};
use wc_materials::StrengthClass;

use crate::geometry::P2;
use crate::node::{
    check_node, FastenerGroup, Link, MemberForces, NodeCase, NodeMember, NodePlate, NodeReport,
    NodeSpec, PlatePosition,
};
use crate::steel::{
    anchor_interaction, bearing_c, f_jd, fillet_rd, l_eff_row, t_stub, weld_line_force,
};

fn default_fy() -> f64 {
    235.0
}
fn default_fu() -> f64 {
    360.0
}
fn default_true() -> bool {
    true
}
fn default_slip() -> f64 {
    10.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeMember {
    pub material: StrengthClass,
    /// Lățimea (între plăcile laterale) și înălțimea secțiunii [mm]
    pub b: f64,
    pub h: f64,
    /// Înclinarea axei față de normala pe placa de bază [°]
    #[serde(default)]
    pub angle_deg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SidePlates {
    pub t: f64,
    /// Înălțimea plăcii, perpendicular pe axa piesei [mm]
    pub height: f64,
    /// Lungimea în lungul piesei, de la placa de bază [mm]
    pub length: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BasePlate {
    pub t: f64,
    /// Dimensiunea pe x (în planul plăcilor laterale) și pe y [mm]
    pub length: f64,
    pub width: f64,
    /// Deplasarea centrului plăcii pe x față de origine [mm]
    #[serde(default)]
    pub offset_x: f64,
}

/// Rigidizări triunghiulare pe fața exterioară a plăcilor laterale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gussets {
    /// Pe fiecare placă laterală
    pub count: usize,
    pub t: f64,
    /// Lățimea (pe y, pe placa de bază) și înălțimea (pe z) [mm]
    pub width: f64,
    pub height: f64,
}

/// Ancore în beton, cu rezistențele de calcul din ETA (pe ancoră).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchors {
    /// Denumirea (ex. „Conexpand M20”)
    #[serde(default)]
    pub label: String,
    pub d: f64,
    /// Pozițiile pe placa de bază (x, y) [mm]
    pub positions: Vec<P2>,
    /// NRd și VRd pe ancoră [kN]
    pub n_rd: f64,
    pub v_rd: f64,
    /// Rezistența caracteristică a betonului fck [N/mm²]
    pub f_ck: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeSpec {
    pub member: ShoeMember,
    pub service_class: ServiceClass,
    pub side: SidePlates,
    pub base: BasePlate,
    #[serde(default)]
    pub gussets: Option<Gussets>,
    #[serde(default = "default_fy")]
    pub f_y: f64,
    #[serde(default = "default_fu")]
    pub f_u: f64,
    /// Grosimea sudurii de colț a plăcilor laterale pe placa de bază [mm]
    pub weld_a: f64,
    /// Grupurile de tije prin plăcile laterale; `a3` = de la capătul piesei, `plate_position`
    /// = outer_both (tije prin tot) sau both_faces_single (holzșuruburi din fiecare față)
    pub groups: Vec<FastenerGroup>,
    #[serde(default)]
    pub anchors: Option<Anchors>,
    #[serde(default = "default_true")]
    pub plastic: bool,
    #[serde(default = "default_slip")]
    pub slip_limit: f64,
}

/// Eforturile din piesă la placa de bază (kN, kNm): N > 0 întindere, V în planul plăcilor
/// laterale (perpendicular pe axă), M în același plan, V_lat transversal (pe y).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ShoeForces {
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub v: f64,
    #[serde(default)]
    pub m: f64,
    #[serde(default)]
    pub v_lat: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeCase {
    pub name: String,
    pub duration: LoadDuration,
    pub forces: ShoeForces,
}

/// O placă, pentru desen și extras: conturul 3D (fața din mijloc) și grosimea.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plate3 {
    pub name: String,
    pub kind: String,
    pub outline: Vec<[f64; 3]>,
    /// Normala feței (versor) și grosimea [mm]
    pub normal: [f64; 3],
    pub t: f64,
    /// Lățimea × lungimea dreptunghiului circumscris, pentru extras [mm]
    pub width: f64,
    pub length: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hole3 {
    pub p: [f64; 3],
    /// Direcția tijei (versor) și lungimea desenată [mm]
    pub dir: [f64; 3],
    pub length: f64,
    pub d: f64,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlateItem {
    pub label: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeCaseResult {
    pub name: String,
    pub duration: LoadDuration,
    /// Forța pe contact (compresiune pe placa de bază) și pe tije [kN]
    pub contact: f64,
    pub groups: Vec<(String, Vec<CheckResult>)>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeReport {
    pub plates: Vec<Plate3>,
    pub holes: Vec<Hole3>,
    /// Piesa de lemn (colțurile cutiei, pentru desen)
    pub member: Vec<[f64; 3]>,
    pub items: Vec<PlateItem>,
    /// Tijele din lemn: nodul plan (piesa + plăcile laterale fixe)
    pub node: NodeReport,
    pub cases: Vec<ShoeCaseResult>,
    pub geometry: Vec<CheckResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
}

fn check(reference: &str, title: &str, u: f64, values: Vec<Value>) -> CheckResult {
    CheckResult {
        reference: reference.into(),
        title: title.into(),
        utilization: if u.is_nan() { 0.0 } else { u },
        values,
    }
}

fn ratio(e: f64, r: f64) -> f64 {
    if r > 0.0 {
        e / r
    } else if e > 0.0 {
        f64::INFINITY
    } else {
        0.0
    }
}

/// Axele piesei în planul x–z: axa e (dinspre placă spre piesă) și perpendiculara n.
fn axes(theta_deg: f64) -> (P2, P2) {
    let t = theta_deg.to_radians();
    let e = [t.sin(), t.cos()];
    let n = [-t.cos(), t.sin()];
    (e, n)
}

/// Punctul de coordonate piesă (s, u) în planul x–z.
fn xz(e: P2, n: P2, s: f64, u: f64) -> P2 {
    [s * e[0] + u * n[0], s * e[1] + u * n[1]]
}

/// Conturul plăcii laterale în planul x–z (fața de jos pe placa de bază).
fn side_outline(sp: &ShoeSpec) -> Vec<P2> {
    let (e, n) = axes(sp.member.angle_deg);
    let tan = sp.member.angle_deg.to_radians().tan();
    let h2 = sp.side.height / 2.0;
    let l = sp.side.length;
    // capătul piesei, tăiat paralel cu placa: s0(u) = −u·tanθ
    let s0 = |u: f64| -u * tan;
    vec![
        xz(e, n, s0(-h2), -h2),
        xz(e, n, s0(-h2) + l, -h2),
        xz(e, n, s0(h2) + l, h2),
        xz(e, n, s0(h2), h2),
    ]
}

/// Nodul plan echivalent: piesa (unghiul axei față de x) legată de plăcile laterale fixe.
fn node_spec(sp: &ShoeSpec) -> NodeSpec {
    let phi = 90.0 - sp.member.angle_deg;
    let mut groups = sp.groups.clone();
    for g in &mut groups {
        g.link = Link::Plate;
        if g.plate_position.is_none() {
            g.plate_position = Some(PlatePosition::OuterBoth);
        }
    }
    let mut it = groups.into_iter();
    NodeSpec {
        members: vec![NodeMember {
            name: "Piesa".into(),
            material: sp.member.material,
            b: sp.member.b,
            h: sp.member.h,
            angle_deg: phi,
            continuous: false,
            end: 0.0,
            // capătul tăiat paralel cu placa de bază: s0(y) = −y·tanθ
            end_cut_deg: -sp.member.angle_deg,
            group: it.next(),
            extra_groups: it.collect(),
        }],
        plate: Some(NodePlate {
            position: PlatePosition::OuterBoth,
            t: sp.side.t,
            f_y: sp.f_y,
            f_u: sp.f_u,
            outline: side_outline(sp),
            margin: 0.0,
        }),
        bearing: 1,
        service_class: sp.service_class,
        plastic: sp.plastic,
        slip_limit: sp.slip_limit,
    }
}

/// Forța totală din piesă în planul x–z [kN] și momentul în origine [kNm].
fn member_force(sp: &ShoeSpec, f: &ShoeForces) -> (P2, f64) {
    let (e, n) = axes(sp.member.angle_deg);
    ([f.n * e[0] + f.v * n[0], f.n * e[1] + f.v * n[1]], f.m)
}

/// Împarte forța: compresiunea normală pe placă trece prin contact, restul prin tije. Întoarce
/// (forța pe contact [kN, ≤ 0 pe z], eforturile pe tije în axele piesei).
fn split(sp: &ShoeSpec, f: &ShoeForces) -> (f64, MemberForces) {
    let (fv, m) = member_force(sp, f);
    let contact = fv[1].min(0.0);
    let rest = [fv[0], fv[1] - contact];
    let (e, n) = axes(sp.member.angle_deg);
    // în nod, axa piesei e la 90° − θ față de x: e_nod = e, n_nod = perp(e) = n
    let nn = rest[0] * e[0] + rest[1] * e[1];
    let vv = rest[0] * n[0] + rest[1] * n[1];
    (contact, MemberForces { n: nn, v: vv, m })
}

/// Geometria 3D (plăci, găuri, piesa) și extrasul de plăci.
fn geometry3(
    sp: &ShoeSpec,
    node: &NodeReport,
) -> (Vec<Plate3>, Vec<Hole3>, Vec<[f64; 3]>, Vec<PlateItem>) {
    let b2 = sp.member.b / 2.0;
    let ys = b2 + sp.side.t / 2.0;
    let mut plates = Vec::new();
    let bp = &sp.base;
    let (x0, x1) = (bp.offset_x - bp.length / 2.0, bp.offset_x + bp.length / 2.0);
    let (y0, y1) = (-bp.width / 2.0, bp.width / 2.0);
    let zb = -bp.t / 2.0;
    plates.push(Plate3 {
        name: "Placa de bază".into(),
        kind: "base".into(),
        outline: vec![[x0, y0, zb], [x1, y0, zb], [x1, y1, zb], [x0, y1, zb]],
        normal: [0.0, 0.0, 1.0],
        t: bp.t,
        width: bp.width,
        length: bp.length,
    });
    let so = side_outline(sp);
    let xs: Vec<f64> = so.iter().map(|p| p[0]).collect();
    let zs: Vec<f64> = so.iter().map(|p| p[1]).collect();
    let (sx0, sx1) = (
        xs.iter().cloned().fold(f64::INFINITY, f64::min),
        xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
    );
    let sz1 = zs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    for (k, y) in [(1, -ys), (2, ys)] {
        plates.push(Plate3 {
            name: format!("Placa laterală {k}"),
            kind: "side".into(),
            outline: so.iter().map(|p| [p[0], y, p[1]]).collect(),
            normal: [0.0, 1.0, 0.0],
            t: sp.side.t,
            width: sp.side.height,
            length: sp.side.length,
        });
    }
    let mut items = vec![
        PlateItem {
            label: format!("PL{}×{} L={}", bp.t, bp.width, bp.length),
            count: 1,
        },
        PlateItem {
            label: format!("PL{}×{} L={}", sp.side.t, sp.side.height, sp.side.length),
            count: 2,
        },
    ];
    if let Some(g) = &sp.gussets {
        let yo = b2 + sp.side.t;
        let n = g.count.max(1);
        for i in 0..g.count {
            let x = if n == 1 {
                (sx0 + sx1) / 2.0
            } else {
                sx0 + g.t + (sx1 - sx0 - 2.0 * g.t) * i as f64 / (n as f64 - 1.0)
            };
            for s in [-1.0, 1.0] {
                plates.push(Plate3 {
                    name: "Rigidizare".into(),
                    kind: "gusset".into(),
                    outline: vec![
                        [x, s * yo, 0.0],
                        [x, s * (yo + g.width), 0.0],
                        [x, s * yo, g.height],
                    ],
                    normal: [1.0, 0.0, 0.0],
                    t: g.t,
                    width: g.width,
                    length: g.height,
                });
            }
        }
        if g.count > 0 {
            items.push(PlateItem {
                label: format!("PL{}×{} L={}", g.t, g.width, g.height),
                count: 2 * g.count,
            });
        }
    }
    // tijele: din nodul plan (x, z), pe toată lățimea sau din fiecare față
    let mut holes = Vec::new();
    let mut k = 0;
    for g in &sp.groups {
        let n = g.rows.max(1) * g.per_row.max(1);
        let through = g.plate_position != Some(PlatePosition::BothFacesSingle);
        for b in node.bolts.iter().skip(k).take(n) {
            if through {
                holes.push(Hole3 {
                    p: [b.p[0], -(b2 + sp.side.t + 10.0), b.p[1]],
                    dir: [0.0, 1.0, 0.0],
                    length: sp.member.b + 2.0 * sp.side.t + 20.0,
                    d: g.fastener.d,
                    kind: "rod".into(),
                });
            } else {
                let len = if g.fastener.length > 0.0 {
                    g.fastener.length
                } else {
                    b2
                };
                for s in [-1.0, 1.0] {
                    holes.push(Hole3 {
                        p: [b.p[0], s * (b2 + sp.side.t), b.p[1]],
                        dir: [0.0, -s, 0.0],
                        length: len.min(sp.member.b),
                        d: g.fastener.d,
                        kind: "screw".into(),
                    });
                }
            }
        }
        k += n;
    }
    if let Some(a) = &sp.anchors {
        for p in &a.positions {
            holes.push(Hole3 {
                p: [p[0], p[1], 0.0],
                dir: [0.0, 0.0, -1.0],
                length: 120.0,
                d: a.d,
                kind: "anchor".into(),
            });
        }
    }
    // piesa: cutia de la capătul tăiat, pe o lungime cât plăcile laterale + 250 mm
    let (e, n) = axes(sp.member.angle_deg);
    let tan = sp.member.angle_deg.to_radians().tan();
    let lm = sp.side.length + 250.0;
    let h2 = sp.member.h / 2.0;
    let mut member = Vec::new();
    for (s_add, u) in [(0.0, -h2), (lm, -h2), (lm, h2), (0.0, h2)] {
        let p = xz(e, n, -u * tan + s_add, u);
        member.push([p[0], -b2, p[1]]);
    }
    for i in 0..4 {
        let p = member[i];
        member.push([p[0], b2, p[2]]);
    }
    let _ = sz1;
    (plates, holes, member, items)
}

/// Verifică papucul pentru ipotezele date.
pub fn check_shoe(sp: &ShoeSpec, cases: &[ShoeCase]) -> ShoeReport {
    let mut notes = Vec::new();
    let mut geometry = Vec::new();
    let ns = node_spec(sp);
    let node_cases: Vec<NodeCase> = cases
        .iter()
        .map(|c| NodeCase {
            name: c.name.clone(),
            duration: c.duration,
            forces: vec![split(sp, &c.forces).1],
        })
        .collect();
    let node = check_node(&ns, &node_cases);
    let (plates, holes, member_box, items) = geometry3(sp, &node);
    geometry.extend(node.geometry.iter().cloned());

    // geometrie: piesa încape între plăcile laterale, plăcile laterale pe placa de bază
    let so = side_outline(sp);
    let bp = &sp.base;
    let (bx0, bx1) = (bp.offset_x - bp.length / 2.0, bp.offset_x + bp.length / 2.0);
    let foot_x: Vec<f64> = so
        .iter()
        .filter(|p| p[1].abs() < 1e-6)
        .map(|p| p[0])
        .collect();
    let fx0 = foot_x.iter().cloned().fold(f64::INFINITY, f64::min);
    let fx1 = foot_x.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    if fx0 < bx0 - 1e-6 || fx1 > bx1 + 1e-6 {
        geometry.push(check(
            "papuc",
            "Plăcile laterale stau pe placa de bază",
            f64::INFINITY,
            vec![v("x laterală", fx0, "mm"), v("x laterală", fx1, "mm")],
        ));
    }
    let y_out = sp.member.b / 2.0 + sp.side.t;
    if y_out > bp.width / 2.0 + 1e-6 {
        geometry.push(check(
            "papuc",
            "Plăcile laterale încap pe lățimea plăcii de bază",
            f64::INFINITY,
            vec![v("b + 2t", 2.0 * y_out, "mm"), v("lățime", bp.width, "mm")],
        ));
    }
    if sp.side.height + 1e-6 < sp.member.h * 0.5 {
        notes.push("Plăcile laterale acoperă mai puțin de jumătate din înălțimea piesei.".into());
    }
    let l_weld = fx1 - fx0;
    let props = sp.member.material.props();
    let fc0k = wc_common::units::in_n_mm2(props.f_c0_k);
    let fc90k = wc_common::units::in_n_mm2(props.f_c90_k);
    let gm_t = gamma_m(sp.member.material.kind());
    let theta = sp.member.angle_deg.to_radians();

    let mut out = Vec::with_capacity(cases.len());
    for (ci, c) in cases.iter().enumerate() {
        let kmod = k_mod(sp.member.material.kind(), sp.service_class, c.duration);
        let (contact, _) = split(sp, &c.forces);
        let (fv, m_in) = member_force(sp, &c.forces);
        let nr = &node.cases[ci];
        let mut groups: Vec<(String, Vec<CheckResult>)> = Vec::new();

        // ---- lemnul și tijele (din nodul plan) ----
        let mut timber: Vec<CheckResult> =
            nr.members.iter().flat_map(|m| m.checks.clone()).collect();
        if contact < 0.0 {
            // compresiunea pe capătul tăiat, la unghiul θ față de fibre (EC5 6.2.2 (6.16))
            let a = sp.member.b * sp.member.h / theta.cos().max(0.1);
            let sigma = -contact * 1000.0 / a;
            let fc0d = kmod * fc0k / gm_t;
            let fc90d = kmod * fc90k / gm_t;
            let fca = fc0d / (fc0d / fc90d * theta.sin().powi(2) + theta.cos().powi(2));
            timber.push(check(
                "EC5 6.2.2 (6.16)",
                "Compresiunea pe capătul piesei (contact pe placa de bază)",
                ratio(sigma, fca),
                vec![
                    v("F_c", -contact, "kN"),
                    v("A", a, "mm²"),
                    v("σc,α,d", sigma, "N/mm²"),
                    v("α", sp.member.angle_deg, "°"),
                    v("fc,α,d", fca, "N/mm²"),
                ],
            ));
        }
        groups.push(("Lemnul și tijele".into(), timber));

        // ---- plăcile laterale și sudurile ----
        let mut steel = nr.plate.clone();
        // forța din tije pe plăci = cea transmisă prin tije (fără contact), câte jumătate pe placă
        let fr = [fv[0], fv[1] - contact];
        let half = [fr[0] / 2.0 * 1000.0, fr[1] / 2.0 * 1000.0];
        // momentul în centrul sudurii (x = mijlocul tălpii plăcii laterale, z = 0)
        let xc = (fx0 + fx1) / 2.0;
        let m_w = (m_in * 1e6 - (0.0 - xc) * fr[1] * 1000.0) / 2.0;
        let fwr = fillet_rd(sp.weld_a, sp.f_u);
        let fw = weld_line_force(2.0 * l_weld, half[0], half[1], m_w);
        steel.push(check(
            "SR EN 1993-1-8 4.5.3.3",
            "Sudura plăcii laterale pe placa de bază (2 cordoane)",
            ratio(fw, fwr),
            vec![
                v("a", sp.weld_a, "mm"),
                v("L", l_weld, "mm"),
                v("F_w,Ed", fw, "N/mm"),
                v("F_w,Rd", fwr, "N/mm"),
            ],
        ));
        if c.forces.v_lat.abs() > 0.0 {
            // forța transversală: împinge piesa într-o placă laterală, care lucrează în consolă din
            // sudură, cu brațul până la centrul plăcii laterale
            let z_arm = so.iter().map(|p| p[1]).fold(0.0, f64::max) / 2.0;
            let mm = c.forces.v_lat.abs() * 1000.0 * z_arm;
            let w = l_weld * sp.side.t * sp.side.t / 6.0;
            let sigma = mm / w.max(1e-9);
            steel.push(check(
                "SR EN 1993-1-1 6.2.5",
                "Încovoierea plăcii laterale din forța transversală",
                ratio(sigma, sp.f_y),
                vec![
                    v("V_lat", c.forces.v_lat, "kN"),
                    v("z", z_arm, "mm"),
                    v("σ", sigma, "N/mm²"),
                    v("fy", sp.f_y, "N/mm²"),
                ],
            ));
            // sudura: cuplu între cele două cordoane (brațul ≈ t + a) + forfecare
            let fw2 = (c.forces.v_lat.abs() * 1000.0 / (2.0 * l_weld))
                .hypot(mm / (l_weld * (sp.side.t + sp.weld_a)));
            steel.push(check(
                "SR EN 1993-1-8 4.5.3.3",
                "Sudura plăcii laterale din forța transversală",
                ratio(fw2, fwr),
                vec![v("F_w,Ed", fw2, "N/mm"), v("F_w,Rd", fwr, "N/mm")],
            ));
        }
        groups.push(("Plăcile laterale și sudurile".into(), steel));

        // ---- placa de bază, betonul și ancorele ----
        let mut base = Vec::new();
        let fz = fv[1] * 1000.0; // > 0: smulge placa
        let fx = fv[0] * 1000.0;
        let fy = c.forces.v_lat * 1000.0;
        let my = m_in * 1e6; // în planul x–z
        let z_lat = so.iter().map(|p| p[1]).fold(0.0, f64::max) / 2.0;
        let mx = fy * z_lat;
        if let Some(a) = &sp.anchors {
            let na = a.positions.len().max(1) as f64;
            let fjd = f_jd(a.f_ck);
            if fz < 0.0 {
                let cc = bearing_c(bp.t, sp.f_y, fjd);
                // amprenta: capătul piesei + plăcile laterale, lărgită cu c, în placa de bază
                let fx0b = (fx0 - cc).max(bx0);
                let fx1b = (fx1 + cc).min(bx1);
                let wy = (2.0 * y_out + 2.0 * cc).min(bp.width);
                let a_eff = (fx1b - fx0b).max(0.0) * wy;
                let sigma = -fz / a_eff.max(1e-9);
                base.push(check(
                    "SR EN 1993-1-8 6.2.5",
                    "Strivirea betonului sub placa de bază",
                    ratio(sigma, fjd),
                    vec![
                        v("F_c", -fz / 1000.0, "kN"),
                        v("c", cc, "mm"),
                        v("A_eff", a_eff, "mm²"),
                        v("σ", sigma, "N/mm²"),
                        v("fjd", fjd, "N/mm²"),
                    ],
                ));
            }
            // întinderea în ancore: placă rigidă, ancore elastice; compresiunea micșorează
            // întinderea doar prin termenul axial
            let cx = a.positions.iter().map(|p| p[0]).sum::<f64>() / na;
            let cy = a.positions.iter().map(|p| p[1]).sum::<f64>() / na;
            let ix: f64 = a.positions.iter().map(|p| (p[0] - cx).powi(2)).sum();
            let iy: f64 = a.positions.iter().map(|p| (p[1] - cy).powi(2)).sum();
            // momentele în centrul grupului de ancore
            let my_g = my - fz * (0.0 - cx);
            let mx_g = mx;
            let v_each = fx.hypot(fy) / na / 1000.0;
            let mut worst: Option<(f64, Vec<Value>, f64, usize)> = None;
            for (ai, p) in a.positions.iter().enumerate() {
                let mut t = fz / na;
                if ix > 0.0 {
                    t += -my_g * (p[0] - cx) / ix;
                }
                if iy > 0.0 {
                    t += mx_g * (p[1] - cy) / iy;
                }
                let t = t.max(0.0) / 1000.0;
                let u = anchor_interaction(t, a.n_rd, v_each, a.v_rd);
                if worst.as_ref().is_none_or(|w| u > w.0) {
                    worst = Some((
                        u,
                        vec![
                            v("N_Ed", t, "kN"),
                            v("V_Ed", v_each, "kN"),
                            v("N_Rd", a.n_rd, "kN"),
                            v("V_Rd", a.v_rd, "kN"),
                        ],
                        t,
                        ai,
                    ));
                }
            }
            if let Some((u, vals, t, ai)) = worst {
                base.push(check(
                    "SR EN 1992-4 7.2.3 (7.55)",
                    &format!(
                        "Ancora cea mai solicitată{} (N–V)",
                        if a.label.is_empty() {
                            String::new()
                        } else {
                            format!(" ({})", a.label)
                        }
                    ),
                    u,
                    vals,
                ));
                // T-stub: placa de bază între ancoră și placa laterală
                if t > 0.0 {
                    let p = a.positions[ai];
                    let dy = p[1].abs() - y_out;
                    let dx = if p[0] < fx0 {
                        fx0 - p[0]
                    } else if p[0] > fx1 {
                        p[0] - fx1
                    } else {
                        f64::INFINITY
                    };
                    let (m_raw, e_edge, trib) = if dy > 0.0 && dy <= dx {
                        let same = a
                            .positions
                            .iter()
                            .filter(|q| {
                                (q[1].signum() == p[1].signum()) && (q[1].abs() - y_out) > 0.0
                            })
                            .count()
                            .max(1);
                        (
                            dy,
                            bp.width / 2.0 - p[1].abs(),
                            (fx1 - fx0 + 2.0 * dy) / same as f64,
                        )
                    } else {
                        let e = if p[0] < fx0 { p[0] - bx0 } else { bx1 - p[0] };
                        (dx, e, 2.0 * y_out + 2.0 * dx.min(bp.width))
                    };
                    let m = (m_raw - 0.8 * sp.weld_a * 2f64.sqrt()).max(1.0);
                    let leff = l_eff_row(m, e_edge.max(0.0), trib);
                    let ts = t_stub(leff, bp.t, sp.f_y, m, e_edge.max(0.0), 1, a.n_rd * 1000.0);
                    base.push(check(
                        "SR EN 1993-1-8 6.2.4 (T-stub)",
                        "Placa de bază întinsă în dreptul ancorei",
                        ratio(t * 1000.0, ts.f_t_rd),
                        vec![
                            v("F_T,Ed", t, "kN"),
                            v("m", ts.m, "mm"),
                            v("n", ts.n, "mm"),
                            v("l_eff", ts.l_eff, "mm"),
                            v("mod 1", ts.mode1 / 1000.0, "kN"),
                            v("mod 2", ts.mode2 / 1000.0, "kN"),
                            v("mod 3", ts.mode3 / 1000.0, "kN"),
                        ],
                    ));
                }
            }
        } else {
            notes.push("Papucul nu are ancore: placa de bază și reazemul nu se verifică.".into());
        }
        groups.push(("Placa de bază și ancorele".into(), base));
        let utilization = if nr.mechanism {
            f64::INFINITY
        } else {
            groups
                .iter()
                .flat_map(|g| g.1.iter())
                .map(|c| c.utilization)
                .fold(0.0, f64::max)
        };
        out.push(ShoeCaseResult {
            name: c.name.clone(),
            duration: c.duration,
            contact: -contact,
            groups,
            utilization,
        });
    }
    notes.dedup();
    let mut gov: Option<(usize, f64)> = None;
    for (i, r) in out.iter().enumerate() {
        if gov.is_none_or(|g| r.utilization > g.1) {
            gov = Some((i, r.utilization));
        }
    }
    let geo = geometry.iter().map(|c| c.utilization).fold(0.0, f64::max);
    notes.push(
        "Compresiunea normală pe placa de bază trece prin contactul capătului piesei; forța tangențială, întinderea și momentul trec prin tije în plăcile laterale."
            .into(),
    );
    if sp.gussets.as_ref().is_some_and(|g| g.count > 0) {
        notes.push(
            "Rigidizările nu sunt luate în calcul la placa de bază și la sudură (acoperitor)."
                .into(),
        );
    }
    notes.push(
        "Ancorele: NRd și VRd de calcul din ETA, cu efectele de margine și distanțe incluse acolo; interacțiunea (7.55) din SR EN 1992-4."
            .into(),
    );
    notes.extend(node.notes.iter().cloned());
    ShoeReport {
        plates,
        holes,
        member: member_box,
        items,
        node,
        geometry,
        max_utilization: geo.max(gov.map(|g| g.1).unwrap_or(0.0)),
        governing: gov.map(|g| g.0),
        cases: out,
        notes,
    }
}

/// Șablonul „pop înclinat pe centura de beton” (ca aparatul de reazem 4 din plan), pentru
/// valori implicite și teste.
pub fn template_inclined_post() -> ShoeSpec {
    use wc_connections::{Fastener, FastenerKind};
    let screw = Fastener::new(FastenerKind::Screw, 8.0, 80.0, 400.0);
    let rod = Fastener::bolt(16.0, 400.0);
    ShoeSpec {
        member: ShoeMember {
            material: StrengthClass::C24,
            b: 150.0,
            h: 200.0,
            angle_deg: 30.0,
        },
        service_class: ServiceClass::SC2,
        side: SidePlates {
            t: 8.0,
            height: 250.0,
            length: 230.0,
        },
        base: BasePlate {
            t: 10.0,
            length: 410.0,
            width: 400.0,
            offset_x: 0.0,
        },
        gussets: None,
        f_y: 235.0,
        f_u: 360.0,
        weld_a: 5.0,
        groups: vec![
            FastenerGroup {
                fastener: rod,
                link: Link::Plate,
                rows: 1,
                per_row: 1,
                a1: 112.0,
                a2: 64.0,
                a3: 120.0,
                offset: 0.0,
                plate_position: Some(PlatePosition::OuterBoth),
            },
            FastenerGroup {
                fastener: screw,
                link: Link::Plate,
                rows: 2,
                per_row: 2,
                a1: 60.0,
                a2: 120.0,
                a3: 80.0,
                offset: 0.0,
                plate_position: Some(PlatePosition::BothFacesSingle),
            },
        ],
        anchors: Some(Anchors {
            label: "Conexpand M20".into(),
            d: 20.0,
            positions: vec![
                [-140.0, 140.0],
                [140.0, 140.0],
                [-140.0, -140.0],
                [140.0, -140.0],
            ],
            n_rd: 15.0,
            v_rd: 20.0,
            f_ck: 20.0,
        }),
        plastic: true,
        slip_limit: 10.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(n: f64, v: f64) -> ShoeCase {
        ShoeCase {
            name: "c".into(),
            duration: LoadDuration::ShortTerm,
            forces: ShoeForces {
                n,
                v,
                m: 0.0,
                v_lat: 0.0,
            },
        }
    }

    #[test]
    fn compression_goes_to_contact_shear_to_fasteners() {
        let mut sp = template_inclined_post();
        sp.member.angle_deg = 0.0;
        let r = check_shoe(&sp, &[case(-30.0, 0.0)]);
        let c = &r.cases[0];
        assert!((c.contact - 30.0).abs() < 1e-9);
        // fără forță pe tije
        assert!(r.node.cases[0].bolts.iter().all(|b| b.f_abs < 1e-6));
        assert!(
            r.geometry.iter().all(|g| g.utilization.is_finite()),
            "{:?}",
            r.geometry
        );
        assert!(c.groups[0]
            .1
            .iter()
            .any(|k| k.title.contains("Compresiunea")));
        assert!(c.groups[2]
            .1
            .iter()
            .any(|k| k.title.contains("Strivirea betonului")));
    }

    #[test]
    fn inclined_compression_sends_tangential_part_to_fasteners() {
        let sp = template_inclined_post();
        let r = check_shoe(&sp, &[case(-10.0, 0.0)]);
        let c = &r.cases[0];
        let t = 30f64.to_radians();
        assert!((c.contact - 10.0 * t.cos()).abs() < 1e-6);
        // suma forțelor pe tije = componenta tangențială 10·sin30 = 5 kN
        let nc = &r.node.cases[0];
        let sx: f64 = nc.bolts.iter().map(|b| b.f[0]).sum();
        assert!((sx.abs() - 5.0).abs() < 0.02, "{sx}");
        assert!(!nc.mechanism && nc.converged, "{nc:?}");
        assert_eq!(r.items.len(), 2);
    }

    #[test]
    fn overload_is_plastic_collapse() {
        let sp = template_inclined_post();
        let r = check_shoe(&sp, &[case(-60.0, 0.0)]);
        assert!(r.cases[0].utilization > 1.0);
    }

    #[test]
    fn tension_loads_anchors_and_tstub() {
        let sp = template_inclined_post();
        let r = check_shoe(&sp, &[case(20.0, 0.0)]);
        let c = &r.cases[0];
        assert_eq!(c.contact, 0.0);
        let base = &c.groups[2].1;
        assert!(
            base.iter()
                .any(|k| k.title.contains("T-stub") || k.title.contains("întinsă")),
            "{base:?}"
        );
        assert!(base.iter().any(|k| k.title.contains("Ancora")));
        assert!(c.utilization.is_finite() && c.utilization > 0.0);
        let json = serde_json::to_string(&r).unwrap();
        assert!(json.contains("Placa de bază"));
    }
}
