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

use wc_common::math::rank_key;
use wc_common::{v, CheckResult, ServiceClass};
use wc_materials::StrengthClass;

use crate::anchors::ConcreteBlock;
use crate::node::{check_node, FastenerGroup, Link, NodeCase, PlatePosition};
use crate::steel::{AnchorDesign, AnchorKind};

mod case;
mod geometry;
mod types;
use case::Shoe;
pub(crate) use geometry::*;
pub use types::*;
#[cfg(test)]
mod tests;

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

    let shoe = Shoe::new(sp);
    layout_checks(&shoe, &node, &mut geometry, &mut notes);

    let mut out = Vec::with_capacity(cases.len());
    for (ci, c) in cases.iter().enumerate() {
        wc_common::cancel::point();
        out.push(shoe.case(c, &node.cases[ci], &mut notes));
    }
    notes.dedup();
    // ipoteza determinantă: prima dintre cele egale până la zgomotul de calcul
    let mut gov: Option<(usize, f64)> = None;
    for (i, r) in out.iter().enumerate() {
        if gov.is_none_or(|g| rank_key(r.utilization) > rank_key(g.1)) {
            gov = Some((i, r.utilization));
        }
    }
    let case_max = out.iter().map(|r| r.utilization).fold(0.0, f64::max);
    let geo = geometry.iter().map(|c| c.utilization).fold(0.0, f64::max);
    method_notes(sp, &mut notes);
    notes.extend(node.notes.iter().cloned());
    ShoeReport {
        plates,
        holes,
        member: member_box,
        items,
        node,
        geometry,
        max_utilization: geo.max(case_max),
        governing: gov.map(|g| g.0),
        cases: out,
        notes,
    }
}

/// Alcătuirea: plăcile laterale stau pe placa de bază și încap pe lățimea ei, tijele sunt pe
/// plăcile laterale.
fn layout_checks(
    shoe: &Shoe,
    node: &crate::node::NodeReport,
    geometry: &mut Vec<CheckResult>,
    notes: &mut Vec<String>,
) {
    let Shoe {
        sp,
        ref so,
        bx0,
        bx1,
        fx0,
        fx1,
        y_out,
        ..
    } = *shoe;
    let bp = &sp.base;
    if fx0 < bx0 - 1e-6 || fx1 > bx1 + 1e-6 {
        geometry.push(CheckResult::new_or_zero(
            "papuc",
            "Plăcile laterale stau pe placa de bază",
            f64::INFINITY,
            vec![v("x laterală", fx0, "mm"), v("x laterală", fx1, "mm")],
        ));
    }
    if y_out > bp.width / 2.0 + 1e-6 {
        geometry.push(CheckResult::new_or_zero(
            "papuc",
            "Plăcile laterale încap pe lățimea plăcii de bază",
            f64::INFINITY,
            vec![v("b + 2t", 2.0 * y_out, "mm"), v("lățime", bp.width, "mm")],
        ));
    }
    if let Some(a) = &sp.anchors {
        let e = a.concrete.edges;
        let over = [
            (e[0], -bx0),
            (e[1], bx1),
            (e[2], bp.width / 2.0),
            (e[3], bp.width / 2.0),
        ]
        .iter()
        .filter(|(edge, ext)| *edge > 0.0 && *ext > *edge + 1e-6)
        .map(|(edge, ext)| ext - edge)
        .fold(0.0, f64::max);
        if over > 0.0 {
            notes.push(format!(
                "Placa de bază iese cu {over:.0} mm peste marginea betonului: strivirea betonului se calculează pe toată amprenta, verifică rezemarea."
            ));
        }
    }
    let outside = node
        .bolts
        .iter()
        .filter(|b| !crate::geometry::inside(so, b.p))
        .count();
    if outside > 0 {
        geometry.push(CheckResult::new_or_zero(
            "papuc",
            "Tijele sunt pe plăcile laterale",
            f64::INFINITY,
            vec![v("în afară", outside as f64, "tije")],
        ));
    }
    if sp.side.height + 1e-6 < sp.member.h * 0.5 {
        notes.push("Plăcile laterale acoperă mai puțin de jumătate din înălțimea piesei.".into());
    }
}

/// Observațiile despre metoda de calcul folosită.
fn method_notes(sp: &ShoeSpec, notes: &mut Vec<String>) {
    notes.push(
        "Compresiunea normală pe placa de bază trece prin contactul capătului piesei; forța tangențială, întinderea și momentul trec prin tije în plăcile laterale."
            .into(),
    );
    if sp.gussets.as_ref().is_some_and(|g| g.count > 0) {
        notes.push(
            "Rigidizările: sudurile lor pe placa de bază intră în grupul de suduri, lucrează ca nervuri ale plăcii laterale la forța transversală, lărgesc amprenta pe beton, iar la o ancoră de lângă rigidizare l_eff = α·m cu α = 4,45 (acoperitor, minimul din Fig. 6.11). Sudura rigidizării pe placa laterală și flambajul rigidizării nu se verifică încă."
                .into(),
        );
    }
    match sp.anchors.as_ref().and_then(|a| a.design.as_ref().map(|d| (a, d))) {
        Some((_, d)) => {
            notes.push(
                "Ancorele, după SR EN 1992-4 pe grup: oțel (7.54) pe ancora cea mai solicitată; smulgere / aderență din ETA; conul de beton cu A_c,N tăiat de margini, ψs,N și ψec,N (ψre,N = 1); despicare dacă ETA dă c_cr,sp; pryout k8·NRk,c; cedarea marginii la forfecare spre fiecare margine dată (toată forfecarea pe rândul din față); interacțiunea în beton (7.55). γMc = 1,5·γinst (1,5 la forfecare). Distribuția întinderilor: placă rigidă, ancore elastice."
                    .into(),
            );
            let missing = match d.kind {
                crate::steel::AnchorKind::Expansion => d.n_rk_p <= 0.0,
                crate::steel::AnchorKind::Bonded => d.tau_rk <= 0.0,
            };
            if missing {
                notes.push(
                    "Lipsește rezistența la smulgere / aderență din ETA (NRk,p sau τRk): de obicei ea e determinantă, completeaz-o."
                        .into(),
                );
            }
        }
        None => notes.push(
            "Ancorele: NRd și VRd de calcul din ETA, cu efectele de margine și distanțe incluse acolo; interacțiunea (7.55) din SR EN 1992-4."
                .into(),
        ),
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
                points: vec![],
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
                points: vec![],
            },
        ],
        anchors: Some(Anchors {
            label: "fischer FAZ II M20".into(),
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
            design: Some(AnchorDesign {
                kind: AnchorKind::Expansion,
                h_ef: 100.0,
                f_uk: 800.0,
                f_yk: 640.0,
                cracked: true,
                gamma_inst: 1.0,
                n_rk_p: 34.4,
                n_rk_p_ucr: 49.2,
                psi_c_exp: 0.5,
                n_rk_s: 123.3,
                gamma_ms_n: 1.5,
                v_rk_s: 81.4,
                gamma_ms_v: 1.25,
                k8: 2.6,
                c_cr_sp: 240.0,
                h_min: 160.0,
                source: "fischer FAZ II, ETA-05/0069 din 24.04.2020, tab. C1.1, C2.1, B3.1".into(),
                ..AnchorDesign::default()
            }),
            concrete: ConcreteBlock::default(),
        }),
        plastic: true,
        slip_limit: 10.0,
    }
}
