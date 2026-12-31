//! Fundații sub structura de lemn: talpa (presiunea pe teren, `wc-foundation`) și ancorele din
//! beton ale piesei de reazem (SR EN 1992-4, `wc-nodes::anchors`), pe aceleași reacțiuni.
//!
//! Reacțiunile vin fie pe acțiuni (valori caracteristice, combinate aici după CR 0), fie ca
//! ipoteze de calcul date direct. Marginile betonului pentru ancore se iau din talpă.

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action, ActionKind, CombinationKind};
use wc_common::{v, CheckResult};
use wc_foundation::{
    check_footing, size_footing, Footing, FootingCase, FootingKind, FootingReport,
};
use wc_nodes::anchors::{check_group, ConcreteBlock, GroupLoad};
use wc_nodes::shoe::Anchors;
use wc_nodes::steel::anchor_interaction;

/// Reacțiunea caracteristică a unei acțiuni pe fundație (kN, kNm; la talpa continuă, pe metru).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct FoundationForces {
    /// Vertical, pozitiv în jos
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub hx: f64,
    #[serde(default)]
    pub hy: f64,
    /// Momentele care mută rezultanta spre +x, respectiv +y
    #[serde(default)]
    pub mx: f64,
    #[serde(default)]
    pub my: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundationInput {
    pub footing: Footing,
    /// Ancorele piesei de reazem, în jurul poziției stâlpului (x, y față de ea)
    #[serde(default)]
    pub anchors: Option<Anchors>,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Pe acțiuni (aceeași ordine ca `actions`)
    #[serde(default)]
    pub forces: Vec<FoundationForces>,
    /// Ipoteze de calcul date direct (se adaugă la cele din combinații)
    #[serde(default)]
    pub direct: Vec<FootingCase>,
}

/// Ancorele la o ipoteză.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnchorCaseResult {
    pub name: String,
    /// Întinderea din fiecare ancoră [kN]
    pub tensions: Vec<f64>,
    pub checks: Vec<CheckResult>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnchorReport {
    pub title: String,
    /// Blocul de beton luat din talpă
    pub concrete: ConcreteBlock,
    pub cases: Vec<AnchorCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundationReport {
    pub footing: FootingReport,
    pub anchors: Option<AnchorReport>,
    /// Ipotezele de calcul folosite (din combinații și cele date direct)
    pub cases: Vec<FootingCase>,
    pub max_utilization: f64,
}

/// Ipotezele de calcul: combinațiile SLU CR 0 ale reacțiunilor pe acțiuni, plus cele directe.
pub fn foundation_cases(inp: &FoundationInput) -> Vec<FootingCase> {
    let n = inp.actions.len().min(inp.forces.len());
    let mut cases: Vec<FootingCase> = if n > 0 {
        combinations::uls(&inp.actions[..n])
            .into_iter()
            .map(|c| {
                let mut s = FoundationForces::default();
                // la ridicare, permanentele care apasă intră cu γ_G;stb = 0,9
                let mut uplift = 0.0;
                for ((f, e), a) in c.factors.iter().zip(&inp.forces[..n]).zip(&inp.actions) {
                    let stab = a.kind == ActionKind::Permanent && e.n > 0.0 && *f > 0.0;
                    uplift += if stab { 0.9 } else { *f } * e.n;
                    s.n += f * e.n;
                    s.hx += f * e.hx;
                    s.hy += f * e.hy;
                    s.mx += f * e.mx;
                    s.my += f * e.my;
                }
                FootingCase {
                    name: c.name,
                    seismic: c.kind == CombinationKind::UlsSeismic,
                    n: s.n,
                    hx: s.hx,
                    hy: s.hy,
                    mx: s.mx,
                    my: s.my,
                    uplift_n: (c.kind != CombinationKind::UlsSeismic).then_some(uplift),
                }
            })
            .collect()
    } else {
        vec![]
    };
    cases.extend(inp.direct.iter().cloned());
    cases
}

/// Blocul de beton al ancorelor: talpa, cu marginile măsurate de la poziția stâlpului [mm].
pub fn concrete_block(f: &Footing) -> ConcreteBlock {
    let mm = 1000.0;
    let (bx, ox) = (f.b * mm / 2.0, f.offset_x * mm);
    let y = match f.kind {
        // talpa continuă: fără margini în lung
        FootingKind::Strip => [0.0, 0.0],
        FootingKind::Pad => {
            let (ly, oy) = (f.l * mm / 2.0, f.offset_y * mm);
            [ly + oy, ly - oy]
        }
    };
    ConcreteBlock {
        h: f.h * mm,
        edges: [bx + ox, bx - ox, y[0], y[1]],
    }
}

/// Întinderea din fiecare ancoră [kN]: grupul ca secțiune de puncte, N împărțit egal și
/// momentele după distanța la centrul grupului; ancorele comprimate rămân la zero (apasă placa).
fn tensions(a: &Anchors, c: &FootingCase) -> Vec<f64> {
    let n = a.positions.len().max(1) as f64;
    let gx = a.positions.iter().map(|p| p[0]).sum::<f64>() / n;
    let gy = a.positions.iter().map(|p| p[1]).sum::<f64>() / n;
    let ix: f64 = a.positions.iter().map(|p| (p[0] - gx).powi(2)).sum();
    let iy: f64 = a.positions.iter().map(|p| (p[1] - gy).powi(2)).sum();
    a.positions
        .iter()
        .map(|p| {
            // momentul care mută rezultanta spre +x întinde ancorele dinspre −x
            let mut t = -c.n / n;
            if ix > 0.0 {
                t -= c.mx * 1000.0 * (p[0] - gx) / ix;
            }
            if iy > 0.0 {
                t -= c.my * 1000.0 * (p[1] - gy) / iy;
            }
            t.max(0.0)
        })
        .collect()
}

fn check_anchors(f: &Footing, a: &Anchors, cases: &[FootingCase]) -> AnchorReport {
    let mut notes = vec![
        "Marginile și grosimea betonului sunt cele ale tălpii, măsurate de la poziția stâlpului.".into(),
        "Întinderea din ancore: N împărțit egal și momentele după distanța la centrul grupului, fără pârghia dată de apăsarea plăcii pe beton. Pentru o piesă de reazem anume, verificarea completă e la „Papuc metalic sudat” / „Piesă metalică liberă”.".into(),
    ];
    let block = concrete_block(f);
    let strip = f.kind == FootingKind::Strip;
    if strip {
        notes.push("Talpă continuă: forțele sunt pe metru, deci grupul de ancore dat se repetă la fiecare metru.".into());
    }
    let (n_rd, v_rd, _) = a.rd();
    let na = a.positions.len().max(1) as f64;
    let mut out = Vec::with_capacity(cases.len());
    for c in cases {
        let t = tensions(a, c);
        let shear = [c.hx, if strip { 0.0 } else { c.hy }];
        let checks = match &a.design {
            Some(des) => {
                let g = check_group(
                    &a.positions,
                    a.d,
                    des,
                    a.f_ck,
                    &block,
                    &GroupLoad {
                        tensions: t.clone(),
                        shear,
                    },
                );
                for n in g.notes {
                    if !notes.contains(&n) {
                        notes.push(n);
                    }
                }
                g.checks
            }
            None => {
                let v_each = shear[0].hypot(shear[1]) / na;
                let t_max = t.iter().copied().fold(0.0, f64::max);
                vec![CheckResult::new_or_zero(
                    "SR EN 1992-4 7.2.3 (7.55)",
                    "Ancora cea mai solicitată (N–V)",
                    anchor_interaction(t_max, n_rd, v_each, v_rd),
                    vec![
                        v("N_Ed", t_max, "kN"),
                        v("V_Ed", v_each, "kN"),
                        v("N_Rd", n_rd, "kN"),
                        v("V_Rd", v_rd, "kN"),
                    ],
                )]
            }
        };
        out.push(AnchorCaseResult {
            name: c.name.clone(),
            utilization: checks.iter().map(|k| k.utilization).fold(0.0, f64::max),
            tensions: t,
            checks,
        });
    }
    let governing = wc_common::math::argmax_by(&out, |c| wc_common::math::rank_key(c.utilization));
    AnchorReport {
        title: format!(
            "{} ancore {}",
            a.positions.len(),
            if a.label.is_empty() {
                format!("M{:.0}", a.d)
            } else {
                a.label.clone()
            }
        ),
        concrete: block,
        max_utilization: out.iter().map(|c| c.utilization).fold(0.0, f64::max),
        cases: out,
        governing,
        notes,
    }
}

pub fn analyze_foundation(inp: &FoundationInput) -> FoundationReport {
    let cases = foundation_cases(inp);
    let footing = check_footing(&inp.footing, &cases);
    let anchors = inp
        .anchors
        .as_ref()
        .filter(|a| !a.positions.is_empty())
        .map(|a| check_anchors(&inp.footing, a, &cases));
    FoundationReport {
        max_utilization: footing
            .max_utilization
            .max(anchors.as_ref().map_or(0.0, |a| a.max_utilization)),
        footing,
        anchors,
        cases,
    }
}

/// Cea mai mică talpă care trece (lățimea din 5 în 5 cm, până la `b_max` [m]).
pub fn size_foundation(inp: &FoundationInput, b_max: f64) -> Option<Footing> {
    size_footing(&inp.footing, &foundation_cases(inp), b_max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_foundation::Limits;
    use wc_nodes::steel::AnchorDesign;

    fn input() -> FoundationInput {
        FoundationInput {
            footing: Footing {
                kind: FootingKind::Pad,
                b: 0.8,
                l: 0.8,
                h: 0.6,
                offset_x: 0.1,
                offset_y: 0.0,
                p_conv: 250.0,
                mu: 0.4,
                gamma_mu: 1.0,
                gamma_c: 25.0,
                extra_weight: 0.0,
                limits: Limits::default(),
            },
            anchors: Some(Anchors {
                label: String::new(),
                d: 16.0,
                positions: vec![[-80.0, -80.0], [80.0, -80.0], [-80.0, 80.0], [80.0, 80.0]],
                n_rd: 0.0,
                v_rd: 0.0,
                f_ck: 20.0,
                design: Some(AnchorDesign {
                    h_ef: 125.0,
                    ..AnchorDesign::default()
                }),
                concrete: ConcreteBlock::default(),
            }),
            actions: vec![],
            forces: vec![],
            direct: vec![FootingCase {
                name: "vânt".into(),
                n: -8.0,
                hx: 4.0,
                ..Default::default()
            }],
        }
    }

    #[test]
    fn concrete_edges_come_from_the_footing() {
        let i = input();
        let b = concrete_block(&i.footing);
        assert_eq!(b.h, 600.0);
        // stâlpul la +0,1 m de centru: 500 mm spre x−, 300 spre x+
        let e = b.edges;
        assert!((e[0] - 500.0).abs() < 1e-9 && (e[1] - 300.0).abs() < 1e-9);
        assert!((e[2] - 400.0).abs() < 1e-9 && (e[3] - 400.0).abs() < 1e-9);
        let mut f = i.footing.clone();
        f.kind = FootingKind::Strip;
        assert_eq!(concrete_block(&f).edges[2..], [0.0, 0.0]);
    }

    #[test]
    fn uplift_goes_into_the_anchors_and_into_the_footing() {
        let r = analyze_foundation(&input());
        let a = r.anchors.unwrap();
        // 8 kN în sus pe 4 ancore
        assert!(a.cases[0].tensions.iter().all(|t| (t - 2.0).abs() < 1e-12));
        assert!(a.max_utilization > 0.0 && a.max_utilization < 1.0, "{a:?}");
        assert!(a.cases[0]
            .checks
            .iter()
            .any(|c| c.title.contains("conului de beton")));
        // talpa: G_f = 25·0,8·0,8·0,6 = 9,6 kN → 8/(0,9·9,6)
        let up = r.footing.cases[0]
            .checks
            .iter()
            .find(|c| c.title.starts_with("Ridicarea"))
            .unwrap();
        assert!((up.utilization - 8.0 / 8.64).abs() < 1e-12);
    }

    #[test]
    fn moment_pulls_the_far_anchors() {
        let mut i = input();
        i.direct[0] = FootingCase {
            name: "m".into(),
            n: 0.0,
            mx: 3.2,
            ..Default::default()
        };
        let a = analyze_foundation(&i).anchors.unwrap();
        // 3,2 kNm pe brațul de 160 mm, două ancore pe latură: 3200/160/2 = 10 kN la x = −80
        let t = &a.cases[0].tensions;
        assert!((t[0] - 10.0).abs() < 1e-9 && t[1] == 0.0, "{t:?}");
    }

    #[test]
    fn reactions_per_action_are_combined() {
        let mut i = input();
        i.direct.clear();
        i.anchors = None;
        i.actions = vec![Action::new("G", wc_actions::ActionKind::Permanent)];
        i.forces = vec![FoundationForces {
            n: 40.0,
            ..Default::default()
        }];
        let r = analyze_foundation(&i);
        assert!(
            r.cases.iter().any(|c| (c.n - 54.0).abs() < 1e-9),
            "{:?}",
            r.cases
        );
        assert!(size_foundation(&i, 2.0).unwrap().b <= 0.8);
    }
}
