//! Cosoroaba: grinda de lemn așezată pe zid, pe care reazemă căpriorii.
//!
//! Model simplificat:
//! - vertical în jos, cosoroaba reazemă continuu pe zid: se verifică doar strivirea sub căprior
//!   (compresiune ⊥ fibre, EC5 6.1.5);
//! - orizontal (împingere, vânt) și la ridicare (suctiune), cosoroaba e ținută doar de ancore:
//!   grindă continuă pe ancore, încărcată cu forțele concentrate de la căpriori;
//! - toți căpriorii au aceleași reacțiuni, deci eforturile sunt cele din cazul unitar × forța pe
//!   căprior. Momentul pe orizontală (m_z) și cel la ridicare (m_y) au aceeași diagramă, deci se
//!   suprapun exact în aceeași secțiune (încovoiere oblică, EC5 6.1.6).
//!
//! Ancorele se verifică la etapa de îmbinări; aici se dau forțele de calcul pe ancoră.

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action};
use wc_common::units::{in_kn, in_knm, kn, knm, m, mm};
use wc_ec5::{check_member, Bearing, DesignForces, MemberDesign, Stability};
use wc_statics::{solve, BeamLoad, BeamModel, LoadDirection, Stiffness, SupportKind};

use crate::workflows::{CombinationResult, ElementReport};

/// Rezultatul verificării unei cosoroabe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallPlateResult {
    pub name: String,
    /// Lungimea cosoroabei [m] și distanța dintre ancore [m]
    pub length: f64,
    pub anchor_spacing: f64,
    pub anchors: usize,
    /// Pe fiecare acțiune, forța de la un căprior [kN]: orizontală (pozitiv = spre exterior)
    /// și verticală (pozitiv = apasă pe cosoroabă, negativ = ridicare)
    pub h_per_action: Vec<f64>,
    pub v_per_action: Vec<f64>,
    /// Valorile de calcul maxime pe căprior [kN]: apăsare, ridicare (≥ 0), orizontală (în modul)
    pub press_d: f64,
    pub uplift_d: f64,
    pub horizontal_d: f64,
    /// Forțele de calcul maxime pe o ancoră [kN]: forfecare (orizontal) și smulgere (ridicare)
    pub anchor_shear_d: f64,
    pub anchor_tension_d: f64,
    /// Reacțiunea maximă pe o ancoră la 1 kN pe fiecare căprior (din grinda continuă pe ancore)
    #[serde(default)]
    pub anchor_ratio: f64,
    /// Căpriorul scaunului cu pop de coamă pe clește: forțele în plus față de un căprior curent
    #[serde(default)]
    pub scaun: Option<ScaunAtPlate>,
    pub report: ElementReport,
    pub max_utilization: f64,
}

/// Forțele în plus aduse pe cosoroabă de căpriorul scaunului (cadrul cu popul de coamă pe
/// clește), pe acțiuni [kN]: orizontal (pozitiv = spre exterior) și vertical (pozitiv = apasă).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScaunAtPlate {
    pub h_per_action: Vec<f64>,
    pub v_per_action: Vec<f64>,
    /// Valorile de calcul maxime la căpriorul scaunului (cu tot cu forța lui curentă) [kN]
    pub press_d: f64,
    pub horizontal_d: f64,
}

/// Cazul unitar: 1 kN la fiecare căprior, cosoroaba continuă pe ancore.
/// Întoarce (|M| max [kNm], |V| max [kN], reacțiunea maximă pe ancoră [kN], nr. ancore).
fn unit_case(
    length: f64,
    rafters: &[f64],
    anchor_spacing: f64,
    member: &MemberDesign,
) -> Option<(f64, f64, f64, usize)> {
    let n_spans = ((length / anchor_spacing) - 1e-9).ceil().max(1.0) as usize;
    let span = length / n_spans as f64;
    let mut supports = vec![SupportKind::Pinned];
    supports.extend(std::iter::repeat_n(SupportKind::Roller, n_spans));
    let model = BeamModel {
        spans: vec![m(span); n_spans],
        supports,
        cantilever_left: None,
        cantilever_right: None,
        slope_deg: 0.0,
        hinges: vec![],
    };
    let p = member.material.props();
    let frame = model
        .to_frame(Stiffness {
            e: p.e0_mean,
            g: p.g_mean,
            area: member.section.area(),
            inertia: member.section.i_y(),
        })
        .ok()?;
    let loads: Vec<BeamLoad> = rafters
        .iter()
        .filter(|&&x| (0.0..=length).contains(&x))
        .map(|&x| BeamLoad::Point {
            p: kn(1.0),
            x: m(x),
            direction: LoadDirection::GravityLength,
        })
        .collect();
    let lc = model.load_case(&loads).ok()?;
    let r = solve(&frame, &lc).ok()?;
    let st = r.members.iter().flat_map(|mr| mr.stations.iter());
    let m_max = st.clone().map(|s| in_knm(s.m).abs()).fold(0.0, f64::max);
    let v_max = st.map(|s| in_kn(s.v).abs()).fold(0.0, f64::max);
    let r_max = r
        .reactions
        .iter()
        .map(|x| in_kn(x.fz).abs())
        .fold(0.0, f64::max);
    Some((m_max, v_max, r_max, n_spans + 1))
}

/// Verifică o cosoroabă.
///
/// `rafter_width` = lățimea căpriorului [mm] (lungimea de rezemare pe cosoroabă).
#[allow(clippy::too_many_arguments)]
pub fn check_wall_plate(
    name: String,
    member: &MemberDesign,
    rafter_width_mm: f64,
    rafter_spacing: f64,
    length: f64,
    rafters: &[f64],
    anchor_spacing: f64,
    actions: &[Action],
    h_per_action: Vec<f64>,
    v_per_action: Vec<f64>,
    scaun: Option<(Vec<f64>, Vec<f64>)>,
) -> Option<WallPlateResult> {
    if anchor_spacing <= 0.0 || length <= 0.0 {
        return None;
    }
    let (mu, vu, ru, anchors) = unit_case(length, rafters, anchor_spacing, member)?;
    // căpriorul scaunului: o forță în plus, în poziția cea mai defavorabilă (mijlocul deschiderii
    // de capăt pentru moment; deasupra unei ancore pentru reacțiune = toată forța)
    let span1 = length / (anchors - 1) as f64;
    let (mu1, vu1) = match &scaun {
        Some(_) => {
            let (a, b, _, _) = unit_case(length, &[span1 / 2.0], anchor_spacing, member)?;
            (a, b.max(1.0))
        }
        None => (0.0, 0.0),
    };
    let (dh, dv) = scaun.clone().unwrap_or_default();
    let (mut sc_press, mut sc_h) = (0.0f64, 0.0f64);
    let mut anchor_shear = 0.0f64;
    let mut anchor_tension = 0.0f64;
    let mut mem = member.clone();
    // cosoroaba e ținută pe toată lungimea de căpriori și de zid: fără flambaj / deversare
    mem.stability = Stability::default();
    // EC5 6.1.5(4): reazem continuu, căpriori la distanță ≥ 2h
    let k_c90 = crate::joints::sill::k_c90_continuous(member, rafter_spacing * 1000.0);
    let mut press_d = 0.0f64;
    let mut uplift_d = 0.0f64;
    let mut horizontal_d = 0.0f64;
    let results: Vec<CombinationResult> = combinations::uls(actions)
        .into_iter()
        .map(|c| {
            let sum = |v: &[f64]| -> f64 { c.factors.iter().zip(v).map(|(f, x)| f * x).sum() };
            let h = sum(&h_per_action);
            let vd = sum(&v_per_action);
            let up = (-vd).max(0.0);
            press_d = press_d.max(vd);
            uplift_d = uplift_d.max(up);
            horizontal_d = horizontal_d.max(h.abs());
            let (dhd, dvd) = if scaun.is_some() {
                (sum(&dh), sum(&dv))
            } else {
                (0.0, 0.0)
            };
            // la scaun: ridicarea și împingerea în plus se adaugă (acoperitor, în modul)
            let dup = (-(vd + dvd)).max(0.0) - up;
            let dup = dup.max(0.0);
            sc_press = sc_press.max(vd + dvd);
            sc_h = sc_h.max((h + dhd).abs());
            anchor_shear = anchor_shear.max(h.abs() * ru + dhd.abs());
            anchor_tension = anchor_tension.max(up * ru + dup);
            let forces = DesignForces {
                n: kn(0.0),
                m_y: knm(up * mu + dup * mu1),
                m_z: knm(h.abs() * mu + dhd.abs() * mu1),
                v_z: kn(up * vu + dup * vu1),
                v_y: kn(h.abs() * vu + dhd.abs() * vu1),
                m_x: knm(0.0),
            };
            let vd = vd + dvd.max(0.0);
            mem.bearing = (vd > 0.0).then(|| Bearing {
                force: kn(vd),
                length: mm(rafter_width_mm),
                extension: mm(60.0),
                k_c90,
                notch: None,
            });
            let report = check_member(&mem, &forces, c.duration);
            CombinationResult {
                combination: c,
                forces,
                report,
            }
        })
        .collect();
    let governing = results
        .iter()
        .enumerate()
        .max_by(|a, b| {
            a.1.report
                .max_utilization
                .total_cmp(&b.1.report.max_utilization)
        })
        .map(|(i, _)| i);
    let max_utilization = governing
        .map(|g| results[g].report.max_utilization)
        .unwrap_or(0.0);
    Some(WallPlateResult {
        name,
        length,
        anchor_spacing: length / (anchors - 1) as f64,
        anchors,
        h_per_action,
        v_per_action,
        press_d,
        uplift_d,
        horizontal_d,
        anchor_shear_d: anchor_shear,
        anchor_tension_d: anchor_tension,
        anchor_ratio: ru,
        scaun: scaun.map(|(h, v)| ScaunAtPlate {
            h_per_action: h,
            v_per_action: v,
            press_d: sc_press,
            horizontal_d: sc_h,
        }),
        report: ElementReport { results, governing },
        max_utilization,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_actions::ActionKind;
    use wc_common::ServiceClass;
    use wc_materials::{RectSection, StrengthClass};

    fn plate() -> MemberDesign {
        MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(150.0, 150.0),
            service_class: ServiceClass::SC2,
            k_sys: 1.0,
            stability: Stability::default(),
            bearing: None,
        }
    }

    #[test]
    fn one_rafter_mid_span() {
        // o deschidere de 1 m, un căprior la mijloc: M = P·L/4, V = P/2, R = P/2
        let (mu, vu, ru, n) = unit_case(1.0, &[0.5], 1.0, &plate()).unwrap();
        assert_eq!(n, 2);
        assert!((mu - 0.25).abs() < 1e-9, "{mu}");
        assert!((vu - 0.5).abs() < 1e-9);
        assert!((ru - 0.5).abs() < 1e-9);
    }

    #[test]
    fn thrust_and_uplift() {
        // G apasă 3 kN, W ridică 5 kN și împinge 2 kN spre exterior; S apasă 4 kN, împinge 1 kN
        let actions = vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("S", ActionKind::Snow),
            Action::new("W", ActionKind::Wind),
        ];
        let r = check_wall_plate(
            "Cosoroabă".into(),
            &plate(),
            100.0,
            0.9,
            1.0,
            &[0.5],
            1.0,
            &actions,
            vec![0.0, 1.0, 2.0],
            vec![3.0, 4.0, -5.0],
            None,
        )
        .unwrap();
        // ridicare maximă: 1,0·G − 1,5·W = 3 − 7,5 = −4,5 → 4,5 kN
        assert!((r.uplift_d - 4.5).abs() < 1e-9, "{}", r.uplift_d);
        // apăsare maximă: 1,35·3 + 1,5·4 = 10,05
        assert!((r.press_d - 10.05).abs() < 1e-9, "{}", r.press_d);
        // orizontal maxim: 1,5·2 + 1,5·0,7·1 = 4,05 (vânt predominant, ψ0 zăpadă 0,7)
        assert!(r.horizontal_d >= 3.0, "{}", r.horizontal_d);
        assert!((r.anchor_tension_d - 2.25).abs() < 1e-9);
        assert!(r.max_utilization > 0.0 && r.max_utilization < 1.0);
        // strivirea apare doar în combinațiile cu apăsare
        assert!(r.report.results.iter().any(|c| c
            .report
            .checks
            .iter()
            .any(|k| k.reference.starts_with("EC5 6.1.5"))));
    }
}
