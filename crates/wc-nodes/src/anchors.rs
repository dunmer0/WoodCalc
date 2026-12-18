//! Grupuri de ancore post-instalate în beton după SR EN 1992-4 (cap. 7): oțel, smulgere, con de
//! beton pe grup (A_c,N cu margini, ψs,N, ψec,N), despicare, pryout, cedarea marginii la
//! forfecare, interacțiunile (7.54) și (7.55). Unități: N, mm, N/mm²; forțele în kN la interfață.

use serde::{Deserialize, Serialize};
use wc_common::{v, CheckResult, Value};

use crate::geometry::P2;
use crate::steel::{anchor_rd, AnchorDesign};

/// Blocul de beton în care intră ancorele: grosimea și distanțele de la originea plăcii de bază
/// la margini (x−, x+, y−, y+), pozitive; 0 = margine departe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ConcreteBlock {
    /// Grosimea elementului de beton [mm] (0 = masiv)
    #[serde(default)]
    pub h: f64,
    #[serde(default)]
    pub edges: [f64; 4],
}

impl ConcreteBlock {
    /// Limitele [x0, x1, y0, y1] ale blocului (±∞ unde nu e margine).
    fn bounds(&self) -> [f64; 4] {
        let e = |k: usize, s: f64| {
            if self.edges[k] > 0.0 {
                s * self.edges[k]
            } else {
                s * f64::INFINITY
            }
        };
        [e(0, -1.0), e(1, 1.0), e(2, -1.0), e(3, 1.0)]
    }
    /// Distanța minimă de la un punct la o margine dată (∞ dacă nu are margini).
    fn edge_distance(&self, p: P2) -> f64 {
        let b = self.bounds();
        (p[0] - b[0])
            .min(b[1] - p[0])
            .min(p[1] - b[2])
            .min(b[3] - p[1])
    }
}

/// Aria reuniunii pătratelor de latură `s` centrate în ancore, tăiate de marginile blocului
/// (A_c,N, Fig. 7.4) [mm²].
pub fn cone_area(points: &[P2], s: f64, block: &ConcreteBlock) -> f64 {
    if points.is_empty() || s <= 0.0 {
        return 0.0;
    }
    let b = block.bounds();
    let h = s / 2.0;
    let rects: Vec<[f64; 4]> = points
        .iter()
        .map(|p| {
            [
                (p[0] - h).max(b[0]),
                (p[0] + h).min(b[1]),
                (p[1] - h).max(b[2]),
                (p[1] + h).min(b[3]),
            ]
        })
        .filter(|r| r[1] > r[0] && r[3] > r[2])
        .collect();
    let mut xs: Vec<f64> = rects.iter().flat_map(|r| [r[0], r[1]]).collect();
    let mut ys: Vec<f64> = rects.iter().flat_map(|r| [r[2], r[3]]).collect();
    xs.sort_by(f64::total_cmp);
    ys.sort_by(f64::total_cmp);
    let mut area = 0.0;
    for wx in xs.windows(2) {
        for wy in ys.windows(2) {
            let (cx, cy) = ((wx[0] + wx[1]) / 2.0, (wy[0] + wy[1]) / 2.0);
            if rects
                .iter()
                .any(|r| cx > r[0] && cx < r[1] && cy > r[2] && cy < r[3])
            {
                area += (wx[1] - wx[0]) * (wy[1] - wy[0]);
            }
        }
    }
    area
}

/// ψ_s,N = 0,7 + 0,3·c / c_cr ≤ 1 (7.4).
pub fn psi_s(c: f64, c_cr: f64) -> f64 {
    if !c.is_finite() || c_cr <= 0.0 {
        1.0
    } else {
        (0.7 + 0.3 * c / c_cr).min(1.0)
    }
}

/// ψ_ec,N = 1 / (1 + 2·e_N / s_cr) (7.6), pe fiecare direcție.
pub fn psi_ec(e: f64, s_cr: f64) -> f64 {
    if s_cr <= 0.0 {
        1.0
    } else {
        1.0 / (1.0 + 2.0 * e.abs() / s_cr)
    }
}

/// Încărcarea grupului: întinderea în fiecare ancoră [kN] și forfecarea totală (x, y) [kN].
#[derive(Debug, Clone, PartialEq)]
pub struct GroupLoad {
    pub tensions: Vec<f64>,
    pub shear: P2,
}

/// Rezultatul verificării unui grup: verificările și utilizarea maximă.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupResult {
    pub checks: Vec<CheckResult>,
    pub utilization: f64,
    pub notes: Vec<String>,
}

fn check(reference: &str, title: &str, u: f64, values: Vec<Value>) -> CheckResult {
    CheckResult {
        reference: reference.into(),
        title: title.into(),
        utilization: u,
        values,
    }
}

fn ratio(e: f64, r: f64) -> f64 {
    if e <= 0.0 {
        0.0
    } else if r <= 0.0 {
        f64::INFINITY
    } else {
        e / r
    }
}

/// Verifică grupul de ancore (aceeași ancoră peste tot) după SR EN 1992-4.
pub fn check_group(
    positions: &[P2],
    d: f64,
    des: &AnchorDesign,
    f_ck: f64,
    block: &ConcreteBlock,
    load: &GroupLoad,
) -> GroupResult {
    let mut checks = Vec::new();
    let mut notes = Vec::new();
    let n = positions.len();
    if n == 0 {
        return GroupResult {
            checks,
            utilization: 0.0,
            notes,
        };
    }
    let r = anchor_rd(d, des, f_ck);
    if !des.source.is_empty() {
        notes.push(format!("Valorile ancorei din {}.", des.source));
    }
    if des.psi_sus() < 1.0 {
        notes.push(format!(
            "Încărcare de lungă durată: αsus = {:.2} > ψ⁰sus = {:.2} → τRk redus cu ψsus = {:.2} (SR EN 1992-4 7.2.1.6).",
            des.alpha_sus, des.psi0_sus, des.psi_sus()
        ));
    }
    let g_mc = 1.5 * des.gamma_inst.max(1.0);
    let n0_rk_c = des.k1() * f_ck.sqrt() * des.h_ef.powf(1.5) / 1000.0; // kN
    let a0 = r.s_cr * r.s_cr;
    let v_tot = load.shear[0].hypot(load.shear[1]);
    let v_each = v_tot / n as f64;

    // ---- oțel, pe ancora cea mai solicitată (7.54) ----
    let n_max = load.tensions.iter().cloned().fold(0.0, f64::max);
    let bn_s = ratio(n_max, r.n_rd_s);
    let bv_s = ratio(v_each, r.v_rd_s);
    checks.push(check(
        "SR EN 1992-4 7.2.1.3, 7.2.2.3, (7.54)",
        "Ancora: cedarea oțelului (N–V)",
        bn_s * bn_s + bv_s * bv_s,
        vec![
            v("N_Ed", n_max, "kN"),
            v("N_Rd,s", r.n_rd_s, "kN"),
            v("V_Ed", v_each, "kN"),
            v("V_Rd,s", r.v_rd_s, "kN"),
        ],
    ));

    // ---- beton la întindere ----
    let tensioned: Vec<(P2, f64)> = positions
        .iter()
        .zip(&load.tensions)
        .filter(|(_, t)| **t > 1e-9)
        .map(|(p, t)| (*p, *t))
        .collect();
    let n_grp: f64 = tensioned.iter().map(|x| x.1).sum();
    let mut bn_c = 0.0f64;
    if n_grp > 0.0 {
        // smulgere / aderență: ancora cea mai solicitată
        if let Some(p) = r.n_rd_p {
            let u = ratio(n_max, p);
            bn_c = bn_c.max(u);
            checks.push(check(
                "SR EN 1992-4 7.2.1.5 / 7.2.1.6",
                "Ancora: smulgere / aderență (ETA)",
                u,
                vec![v("N_Ed", n_max, "kN"), v("N_Rd,p", p, "kN")],
            ));
        }
        let pts: Vec<P2> = tensioned.iter().map(|x| x.0).collect();
        let cx = tensioned.iter().map(|x| x.0[0] * x.1).sum::<f64>() / n_grp;
        let cy = tensioned.iter().map(|x| x.0[1] * x.1).sum::<f64>() / n_grp;
        let gx = pts.iter().map(|p| p[0]).sum::<f64>() / pts.len() as f64;
        let gy = pts.iter().map(|p| p[1]).sum::<f64>() / pts.len() as f64;
        let c_min = pts
            .iter()
            .map(|p| block.edge_distance(*p))
            .fold(f64::INFINITY, f64::min);
        // con de beton pe grup (7.1)
        let a_c = cone_area(&pts, r.s_cr, block);
        let ps = psi_s(c_min, r.c_cr);
        let pe = psi_ec(cx - gx, r.s_cr) * psi_ec(cy - gy, r.s_cr);
        let n_rd_c = n0_rk_c * (a_c / a0) * ps * pe / g_mc;
        let u = ratio(n_grp, n_rd_c);
        bn_c = bn_c.max(u);
        checks.push(check(
            "SR EN 1992-4 7.2.1.4 (7.1)",
            "Grupul: cedarea conului de beton",
            u,
            vec![
                v("N_Ed,g", n_grp, "kN"),
                v("N0_Rk,c", n0_rk_c, "kN"),
                v("A_c,N/A0_c,N", a_c / a0, ""),
                v("ψs,N", ps, ""),
                v("ψec,N", pe, ""),
                v("N_Rd,c", n_rd_c, "kN"),
            ],
        ));
        // despicare (7.2.1.7), dacă ETA dă c_cr,sp
        let c_cr_sp = des.c_cr_sp_for(block.h);
        if c_cr_sp > 0.0 {
            let skip = c_min >= 1.2 * c_cr_sp
                && (des.h_min <= 0.0 || block.h <= 0.0 || block.h >= des.h_min);
            if !skip {
                let s_sp = 2.0 * c_cr_sp;
                let a_sp = cone_area(&pts, s_sp, block);
                let n0 = n0_rk_c.min(r.n_rd_p.map(|p| p * g_mc).unwrap_or(f64::INFINITY));
                let psh = if des.h_min > 0.0 && block.h > 0.0 {
                    let lim = (2.0 * des.h_ef / des.h_min).powf(2.0 / 3.0).max(1.0);
                    (block.h / des.h_min).powf(2.0 / 3.0).min(lim).min(2.0)
                } else {
                    1.0
                };
                let n_rd_sp = n0
                    * (a_sp / (s_sp * s_sp))
                    * psi_s(c_min, c_cr_sp)
                    * psi_ec(cx - gx, s_sp)
                    * psi_ec(cy - gy, s_sp)
                    * psh
                    / g_mc;
                let u = ratio(n_grp, n_rd_sp);
                bn_c = bn_c.max(u);
                checks.push(check(
                    "SR EN 1992-4 7.2.1.7 (7.23)",
                    "Grupul: despicarea betonului",
                    u,
                    vec![
                        v("N_Ed,g", n_grp, "kN"),
                        v("c_cr,sp", c_cr_sp, "mm"),
                        v("ψh,sp", psh, ""),
                        v("N_Rd,sp", n_rd_sp, "kN"),
                    ],
                ));
            }
        } else if c_min.is_finite() || block.h > 0.0 {
            notes.push(
                "Despicarea nu e verificată: lipsește c_cr,sp din ETA (completează-l pentru ancorele lângă margine sau în elemente subțiri)."
                    .into(),
            );
        }
    }

    // ---- beton la forfecare ----
    let mut bv_c = 0.0f64;
    if v_tot > 0.0 {
        // pryout pe tot grupul (7.39), fără excentricitate
        let a_all = cone_area(positions, r.s_cr, block);
        let c_all = positions
            .iter()
            .map(|p| block.edge_distance(*p))
            .fold(f64::INFINITY, f64::min);
        let n_rk_c_all = n0_rk_c * (a_all / a0) * psi_s(c_all, r.c_cr);
        let v_rd_cp = des.k8 * n_rk_c_all / g_mc;
        let u = ratio(v_tot, v_rd_cp);
        bv_c = bv_c.max(u);
        checks.push(check(
            "SR EN 1992-4 7.2.2.4 (7.39)",
            "Grupul: pryout (smulgerea betonului din spate)",
            u,
            vec![
                v("V_Ed", v_tot, "kN"),
                v("k8", des.k8, ""),
                v("V_Rd,cp", v_rd_cp, "kN"),
            ],
        ));
        // cedarea marginii (7.40), pe fiecare margine spre care merge forfecarea
        let b = block.bounds();
        let lf = des.h_ef.min(12.0 * d.max(1.0));
        let k9 = if des.cracked { 1.7 } else { 2.4 };
        for (k, (normal, label)) in [
            ([-1.0, 0.0], "x−"),
            ([1.0, 0.0], "x+"),
            ([0.0, -1.0], "y−"),
            ([0.0, 1.0], "y+"),
        ]
        .into_iter()
        .enumerate()
        {
            if block.edges[k] <= 0.0 {
                continue;
            }
            let toward = load.shear[0] * normal[0] + load.shear[1] * normal[1];
            if toward <= 1e-9 {
                continue;
            }
            // distanța fiecărei ancore la această margine; rândul din față = cel mai apropiat
            let dist = |p: &P2| match k {
                0 => p[0] - b[0],
                1 => b[1] - p[0],
                2 => p[1] - b[2],
                _ => b[3] - p[1],
            };
            let c1 = positions.iter().map(dist).fold(f64::INFINITY, f64::min);
            if c1 <= 0.0 {
                checks.push(check(
                    "SR EN 1992-4 7.2.2.5",
                    &format!("Ancorele în afara marginii {label}"),
                    f64::INFINITY,
                    vec![v("c1", c1, "mm")],
                ));
                continue;
            }
            if c1 >= (10.0 * des.h_ef).max(60.0 * d) {
                continue;
            }
            let front: Vec<&P2> = positions.iter().filter(|p| dist(p) <= c1 + 1e-6).collect();
            // în lungul marginii: coordonata paralelă și limitele date de marginile laterale
            let (par, lo, hi) = if k < 2 {
                (1usize, b[2], b[3])
            } else {
                (0usize, b[0], b[1])
            };
            let mut iv: Vec<(f64, f64)> = front
                .iter()
                .map(|p| ((p[par] - 1.5 * c1).max(lo), (p[par] + 1.5 * c1).min(hi)))
                .collect();
            iv.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut width = 0.0;
            let mut cur: Option<(f64, f64)> = None;
            for (a, z) in iv {
                match cur {
                    Some((ca, cz)) if a <= cz => cur = Some((ca, cz.max(z))),
                    Some((ca, cz)) => {
                        width += cz - ca;
                        cur = Some((a, z));
                    }
                    None => cur = Some((a, z)),
                }
            }
            if let Some((ca, cz)) = cur {
                width += cz - ca;
            }
            let height = if block.h > 0.0 {
                (1.5 * c1).min(block.h)
            } else {
                1.5 * c1
            };
            let a_cv = width * height;
            let a0_cv = 4.5 * c1 * c1;
            let c2 = front
                .iter()
                .map(|p| (p[par] - lo).min(hi - p[par]))
                .fold(f64::INFINITY, f64::min);
            let ps_v = psi_s(c2, 1.5 * c1);
            let ph_v = if block.h > 0.0 {
                (1.5 * c1 / block.h).sqrt().max(1.0)
            } else {
                1.0
            };
            let cos_a = (toward / v_tot).clamp(0.0, 1.0);
            let sin_a = (1.0 - cos_a * cos_a).sqrt();
            let pa_v = (1.0 / (cos_a * cos_a + (0.5 * sin_a).powi(2)))
                .sqrt()
                .max(1.0);
            let alpha = 0.1 * (lf / c1).sqrt();
            let beta = 0.1 * (d / c1).powf(0.2);
            let v0 = k9 * d.powf(alpha) * lf.powf(beta) * f_ck.sqrt() * c1.powf(1.5) / 1000.0;
            let v_rd_c = v0 * (a_cv / a0_cv) * ps_v * ph_v * pa_v / 1.5;
            let u = ratio(v_tot, v_rd_c);
            bv_c = bv_c.max(u);
            checks.push(check(
                "SR EN 1992-4 7.2.2.5 (7.40)",
                &format!("Grupul: cedarea marginii {label} la forfecare"),
                u,
                vec![
                    v("V_Ed", v_tot, "kN"),
                    v("c1", c1, "mm"),
                    v("V0_Rk,c", v0, "kN"),
                    v("A_c,V/A0_c,V", a_cv / a0_cv, ""),
                    v("ψs,V", ps_v, ""),
                    v("ψh,V", ph_v, ""),
                    v("ψα,V", pa_v, ""),
                    v("V_Rd,c", v_rd_c, "kN"),
                ],
            ));
        }
    }
    if n_grp > 0.0 || v_tot > 0.0 {
        let u = bn_c.powf(1.5) + bv_c.powf(1.5);
        checks.push(check(
            "SR EN 1992-4 (7.55)",
            "Grupul: interacțiunea N–V în beton",
            u,
            vec![v("βN,c", bn_c, ""), v("βV,c", bv_c, "")],
        ));
    }
    if des.h_min > 0.0 && block.h > 0.0 && block.h < des.h_min {
        checks.push(check(
            "ETA",
            "Grosimea betonului ≥ h_min",
            ratio(des.h_min, block.h),
            vec![v("h", block.h, "mm"), v("h_min", des.h_min, "mm")],
        ));
    }
    let utilization = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
    GroupResult {
        checks,
        utilization,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steel::AnchorKind;

    fn des() -> AnchorDesign {
        AnchorDesign {
            kind: AnchorKind::Expansion,
            h_ef: 100.0,
            f_uk: 800.0,
            f_yk: 640.0,
            cracked: true,
            gamma_inst: 1.0,
            n_rk_p: 0.0,
            tau_rk: 0.0,
            k8: 2.0,
            c_cr_sp: 0.0,
            h_min: 0.0,
            ..AnchorDesign::default()
        }
    }

    #[test]
    fn edge_clips_cone_area() {
        let far = ConcreteBlock::default();
        let a = cone_area(&[[0.0, 0.0]], 300.0, &far);
        assert!((a - 90_000.0).abs() < 1e-6);
        // margine x+ la 50 mm: pătratul se taie la 150 + 50 = 200 pe x
        let b = ConcreteBlock {
            h: 0.0,
            edges: [0.0, 50.0, 0.0, 0.0],
        };
        assert!((cone_area(&[[0.0, 0.0]], 300.0, &b) - 200.0 * 300.0).abs() < 1e-6);
    }

    #[test]
    fn single_anchor_far_from_edges_matches_formula() {
        let r = check_group(
            &[[0.0, 0.0]],
            16.0,
            &des(),
            20.0,
            &ConcreteBlock::default(),
            &GroupLoad {
                tensions: vec![10.0],
                shear: [0.0, 0.0],
            },
        );
        let cone = r
            .checks
            .iter()
            .find(|c| c.title.contains("conului"))
            .unwrap();
        let nrd = 7.7 * 20f64.sqrt() * 1000.0 / 1000.0 / 1.5; // hef^1,5 = 1000
        assert!((cone.utilization - 10.0 / nrd).abs() < 1e-9);
    }

    #[test]
    fn shear_toward_close_edge_governs() {
        let b = ConcreteBlock {
            h: 250.0,
            edges: [0.0, 80.0, 0.0, 0.0],
        };
        let load = GroupLoad {
            tensions: vec![0.0, 0.0],
            shear: [8.0, 0.0],
        };
        let pos = [[0.0, -100.0], [0.0, 100.0]];
        let r = check_group(&pos, 16.0, &des(), 20.0, &b, &load);
        let e = r
            .checks
            .iter()
            .find(|c| c.title.contains("marginii x+"))
            .expect("edge check");
        assert!(e.utilization > 0.0);
        // forfecarea spre margine îndepărtată nu dă verificare
        let load2 = GroupLoad {
            tensions: vec![0.0, 0.0],
            shear: [-8.0, 0.0],
        };
        let r2 = check_group(&pos, 16.0, &des(), 20.0, &b, &load2);
        assert!(!r2.checks.iter().any(|c| c.title.contains("marginii")));
    }
}
