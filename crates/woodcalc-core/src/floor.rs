//! Planșeu din grinzi de lemn (sistemul PAECO):
//! - **dulapi** simpli (ex. 50×200 / 50×250 la 50–70 cm);
//! - **panou** cu cadru dublu culcat: fața de jos din dulapi mai înalți (ex. 50×150 / 50×200),
//!   fața de sus din rigle 50×100, legate prin traverse; la îmbinarea modulelor grinzile se
//!   dublează (câte `per_face` piese pe fiecare față), interaxul = lățimea modulului.
//!
//! La panou fețele sunt legate prin traverse, deci au aceeași săgeată, dar nu lucrează compus:
//! încărcarea se împarte după rigiditatea la încovoiere, EI_jos / (EI_jos + EI_sus). Miezul
//! (paie) nu se ia în calcul.
//!
//! Fiecare grup de grinzi se calculează ca grindă (SLU, reazeme, săgeți EC5 / NB Tabel 7.3),
//! iar planșeul se verifică la vibrații după EC5 7.3.3 (clădiri de locuit).

pub mod deck;

use wc_actions::Action;
use wc_common::units::{in_kn, in_m, m};
use wc_common::{v, CheckResult};
use wc_ec5::MemberDesign;
use wc_statics::{BeamModel, LoadDirection, SupportKind};

use crate::beam_analysis::{
    analyze_beam, AnalysisError, BeamAnalysisInput, BeamElement, ElementLoad, LoadSpec, SlsOptions,
};

use wc_common::GRAVITY;

mod types;
pub use types::*;
#[cfg(test)]
mod tests;

/// f_mn = π/2·√(((EI)_l·(m/ℓ)⁴ + (EI)_b·(n/B)⁴)/μ), fără termenul de torsiune 2H (acoperitor).
/// ℓ, B [m], EI [Nm²/m], μ [kg/m²].
pub fn plate_modes(l: f64, b: f64, ei_l: f64, ei_b: f64, mu: f64, f_lim: f64) -> PlateModes {
    let f = |m: f64, n: f64| {
        std::f64::consts::FRAC_PI_2
            * ((ei_l * (m / l).powi(4) + ei_b * (n / b).powi(4)) / mu).sqrt()
    };
    let mut n40 = 0;
    for m in 1..=50 {
        if f(m as f64, 1.0) >= f_lim {
            break;
        }
        for n in 1..=500 {
            if f(m as f64, n as f64) >= f_lim {
                break;
            }
            n40 += 1;
        }
    }
    PlateModes {
        f11: f(1.0, 1.0),
        n40,
    }
}

/// EI [Nm²] al unei grinzi (E0,mean).
fn ei(md: &MemberDesign) -> f64 {
    let e = wc_common::units::in_n_mm2(md.material.props().e0_mean) * 1e6;
    let (b, h) = (in_m(md.section.b), in_m(md.section.h));
    e * b * h * h * h / 12.0
}

/// b din a (EC5 Figura 7.2, dreapta recomandată prin punctele (0,5;150) (1;120) (2;80) (4;50)).
pub fn b_from_a(a: f64) -> f64 {
    wc_common::math::interp_table(&[(0.5, 150.0), (1.0, 120.0), (2.0, 80.0), (4.0, 50.0)], a)
}

pub fn analyze_floor(inp: &FloorInput) -> Result<FloorAnalysis, AnalysisError> {
    let mut notes = Vec::new();
    let s = inp.spacing.max(0.05);
    let (groups_spec, kind_note): (Vec<(String, MemberDesign, usize)>, &str) = match &inp.kind {
        FloorKind::Joists => (vec![("Grinda planșeului".into(), inp.joist.clone(), 1)], ""),
        FloorKind::Panel { top, per_face, .. } => {
            let n = (*per_face).max(1);
            (
                vec![
                    (
                        format!("Fața de jos a panoului ({n} piese la îmbinare)"),
                        inp.joist.clone(),
                        n,
                    ),
                    (
                        format!("Fața de sus a panoului ({n} piese la îmbinare)"),
                        top.clone(),
                        n,
                    ),
                ],
                "Panou cu cadru dublu: fețele au aceeași săgeată (legate prin traverse), fără \
                 conlucrare; încărcarea se împarte după EI. Miezul (paie) nu se ia în calcul.",
            )
        }
    };
    if !kind_note.is_empty() {
        notes.push(kind_note.to_string());
    }
    let n_sp = inp.spans.len().max(1);
    let beam = BeamModel {
        spans: inp.spans.iter().map(|x| m(*x)).collect(),
        supports: (0..=n_sp)
            .map(|k| {
                if k == 0 {
                    SupportKind::Pinned
                } else {
                    SupportKind::Roller
                }
            })
            .collect(),
        cantilever_left: None,
        cantilever_right: None,
        slope_deg: 0.0,
        hinges: vec![],
    };
    // acțiunile planșeului + cele din șarpanta ai cărei popi stau pe el
    let mut actions = inp.actions.clone();
    let mut lines: Vec<FloorLineLoad> = inp.line_loads.clone();
    if let Some(fp) = &inp.posts {
        let total: f64 = inp.spans.iter().sum();
        if fp.x <= 0.0 || fp.x >= total {
            return Err(AnalysisError::Invalid(format!(
                "popii trebuie să stea în deschidere (0 < x < {total:.2} m)"
            )));
        }
        let pl = crate::roof::post_line_loads(&fp.roof, fp.purlin, 1.0)
            .map_err(AnalysisError::Invalid)?;
        for (k, a) in pl.actions.iter().enumerate() {
            let v = pl.p.get(k).copied().unwrap_or(0.0) / pl.spacing;
            if v.abs() < 1e-12 {
                continue;
            }
            let idx = match actions
                .iter()
                .position(|x| x.name == a.name && x.kind == a.kind)
            {
                Some(i) => i,
                None => {
                    actions.push(a.clone());
                    actions.len() - 1
                }
            };
            lines.push(FloorLineLoad {
                action: idx,
                x: fp.x,
                value: v,
            });
        }
        notes.push(format!(
            "{}: forța popului cel mai încărcat / lățimea lui aferentă {:.2} m, pe talpă la x = {:.2} m.",
            pl.label, pl.spacing, fp.x
        ));
    }
    // forța pe o grindă dintr-o încărcare liniară: q·interax·partea grupului
    let point_loads = |w: f64| -> Vec<ElementLoad> {
        lines
            .iter()
            .map(|l| ElementLoad {
                action: l.action,
                load: LoadSpec::Point {
                    value: l.value * w,
                    x: l.x,
                    direction: LoadDirection::GravityLength,
                },
            })
            .collect()
    };
    let g_action = actions.iter().position(|a| a.kind.is_permanent());
    let area_loads: Vec<ElementLoad> = inp
        .loads
        .iter()
        .map(|l| ElementLoad {
            action: l.action,
            load: LoadSpec::Area {
                value: l.value,
                direction: LoadDirection::GravityLength,
            },
        })
        .collect();
    // pereții de sus: încărcarea de la baza lor, pe acțiunile planșeului (cele lipsă se adaugă)
    // (nume, de-a lungul grinzilor, x, x1, x2, [(acțiune, q kN/m)])
    type WallLoad = (String, bool, f64, f64, f64, Vec<(usize, f64)>);
    let mut wall_loads: Vec<WallLoad> = Vec::new();
    let total: f64 = inp.spans.iter().sum();
    for fw in &inp.walls {
        let (r, q) = crate::wall::base_loads(&fw.wall)
            .map_err(|e| AnalysisError::Source(format!("peretele „{}”: {e}", fw.wall.name)))?;
        let mut per = Vec::new();
        for (a, qa) in r.actions.iter().zip(q) {
            if qa.abs() < 1e-9 {
                continue;
            }
            let k = match actions
                .iter()
                .position(|x| x.name == a.name && x.kind == a.kind)
            {
                Some(k) => k,
                None => {
                    actions.push(a.clone());
                    actions.len() - 1
                }
            };
            per.push((k, qa));
        }
        let clamp = |x: f64| x.clamp(0.0, total);
        let (x1, x2) = (clamp(fw.x1.min(fw.x2)), clamp(fw.x1.max(fw.x2)));
        wall_loads.push((fw.wall.name.clone(), fw.along, clamp(fw.x), x1, x2, per));
    }
    // perpendicular: forță concentrată pe fiecare grindă (q × interax), înmulțită cu `share`
    let cross_loads = |share: f64| -> Vec<ElementLoad> {
        wall_loads
            .iter()
            .filter(|w| !w.1)
            .flat_map(|(_, _, x, _, _, per)| {
                per.iter().map(move |(k, q)| ElementLoad {
                    action: *k,
                    load: LoadSpec::Point {
                        value: q * s * share,
                        x: *x,
                        direction: LoadDirection::GravityLength,
                    },
                })
            })
            .collect()
    };
    for (name, along, x, x1, x2, _) in &wall_loads {
        notes.push(if *along {
            format!(
                "Peretele „{name}” e paralel cu grinzile și stă pe o singură grindă (între {x1:.2} \
                 și {x2:.2} m): grinda de sub el e verificată separat. Reacțiunea ei e concentrată \
                 la capete și nu intră în reacțiunile pe metru."
            )
        } else {
            format!(
                "Peretele „{name}” trece peste grinzi la x = {x:.2} m: forță concentrată pe fiecare \
                 grindă (încărcarea de la baza peretelui × interax), acoperitor dacă peretele e mai \
                 scurt decât planșeul."
            )
        });
    }
    let sls_opt = SlsOptions {
        category: inp.sls,
        provisional: false,
        precamber: wc_common::units::mm(0.0),
    };
    let deck_model = match (&inp.kind, &inp.deck) {
        (FloorKind::Joists, Some(d)) => {
            let spans: Vec<f64> = inp.spans.iter().map(|x| x * 1000.0).collect();
            let dm = crate::floor::deck::DeckModel::new(d, &inp.joist, s * 1000.0, &spans)
                .map_err(AnalysisError::Deck)?;
            notes.push(format!(
                "Dulap + OSB {:.0} mm lucrând compus (EC5 Anexa B, metoda γ): b_ef = {:.0} mm, \
                 K_ser = {:.0} N/mm pe tijă, γ₁ = {:.2}, (EI)_ef = {:.0} kNm² față de {:.0} kNm² la \
                 dulapul singur. La SLU K_u = 2/3·K_ser, stările t = 0 și t = ∞; săgețile cu fluajul \
                 pe fiecare material (OSB/3 k_def = {:.2}).",
                d.t,
                dm.b_ef,
                dm.k_ser,
                dm.sls_inst.gamma[0],
                dm.sls_inst.ei_ef / 1e9,
                dm.ei_joist / 1e9,
                dm.beam.top.map_or(0.0, |x| x.0.kdef),
            ));
            Some(dm)
        }
        (FloorKind::Panel { .. }, Some(_)) => {
            notes.push(
                "Placa compusă se ia în calcul doar la dulapi simpli; la panou e ignorată.".into(),
            );
            None
        }
        _ => None,
    };
    let mut along_template: Option<BeamElement> = None;
    let (mut groups, ei_sum, sw_total) = if let FloorKind::Panel {
        top,
        per_face,
        girder: Some(gd),
    } = &inp.kind
    {
        let n = (*per_face).max(1);
        let mut gd = (**gd).clone();
        gd.lines = n;
        gd.bottom = Some(inp.joist.clone());
        notes.retain(|x| !x.starts_with("Panou cu cadru dublu"));
        notes.push(
            "Panou cu cadru dublu lucrând ca grindă Vierendeel pe grosime: fețele sunt tălpile, \
             traversele sunt montanții (noduri semi-rigide din tije). Miezul (paie) nu se ia în \
             calcul la rezistență."
                .into(),
        );
        let el = BeamElement {
            name: format!("Panou ({n} piese pe fiecare față la îmbinare)"),
            member: top.widened(n),
            beam: beam.clone(),
            tributary_width: Some(m(s)),
            self_weight: true,
            auto_snow: false,
            auto_wind: None,
            auto_seismic: false,
            loads: [area_loads.clone(), cross_loads(1.0), point_loads(s)].concat(),
            sls: sls_opt.clone(),
            panel: Some(gd),
            deck: None,
        };
        let analysis = analyze_beam(&BeamAnalysisInput {
            element: el.clone(),
            actions: actions.clone(),
            snow: None,
            wind: None,
            seismic: None,
        })?;
        along_template = Some(el);
        let pm = analysis.panel.as_ref().map(|p| p.model.clone());
        let ei_eff = pm.as_ref().map_or(0.0, |p| p.ei_eff * 1000.0);
        let sw = pm
            .as_ref()
            .map_or(0.0, |p| p.timber_weight + p.straw_weight);
        (
            vec![FloorGroup {
                name: "Panou Vierendeel".into(),
                pieces: n,
                share: 1.0,
                analysis,
            }],
            ei_eff,
            sw,
        )
    } else {
        let eis: Vec<f64> = groups_spec
            .iter()
            .map(|(_, md, n)| match &deck_model {
                // dulap + OSB: (EI)_ef instantaneu, cu K_ser [Nm²]
                Some(dm) => dm.sls_inst.ei_ef * 1e-6,
                None => ei(md) * *n as f64,
            })
            .collect();
        let ei_sum: f64 = eis.iter().sum();
        // greutatea proprie a tuturor grinzilor de pe un interax [kN/m], împărțită ca restul
        // încărcării (după EI), ca fețele să aibă aceeași săgeată
        let sw_total: f64 = groups_spec
            .iter()
            .map(|(_, md, n)| md.weight_per_m() * *n as f64)
            .sum();
        let mut groups = Vec::new();
        for ((name, md, n), e) in groups_spec.iter().zip(&eis) {
            let share = if ei_sum > 0.0 { e / ei_sum } else { 1.0 };
            let mut loads = area_loads.clone();
            loads.extend(cross_loads(share));
            loads.extend(point_loads(s * share));
            if let Some(g) = g_action {
                loads.push(ElementLoad {
                    action: g,
                    load: LoadSpec::Line {
                        value: sw_total * share,
                        direction: LoadDirection::GravityLength,
                    },
                });
            }
            let el = BeamElement {
                name: name.clone(),
                member: md.widened(*n),
                beam: beam.clone(),
                tributary_width: Some(m(s * share)),
                self_weight: g_action.is_none(),
                auto_snow: false,
                auto_wind: None,
                auto_seismic: false,
                loads,
                sls: sls_opt.clone(),
                panel: None,
                deck: if matches!(inp.kind, FloorKind::Joists) {
                    inp.deck
                } else {
                    None
                },
            };
            if along_template.is_none() {
                // grinda de sub un perete paralel: tot interaxul pe o singură linie de grinzi
                along_template = Some(BeamElement {
                    tributary_width: Some(m(s)),
                    member: md.widened(*n),
                    ..el.clone()
                });
            }
            let analysis = analyze_beam(&BeamAnalysisInput {
                element: el,
                actions: actions.clone(),
                snow: None,
                wind: None,
                seismic: None,
            })?;
            groups.push(FloorGroup {
                name: name.clone(),
                pieces: *n,
                share,
                analysis,
            });
        }

        (groups, ei_sum, sw_total)
    };

    let n_main = groups.len();
    if let Some(tpl) = &along_template {
        for (name, _, _, x1, x2, per) in wall_loads.iter().filter(|w| w.1) {
            let mut el = tpl.clone();
            el.name = format!("Grinda de sub peretele „{name}”");
            for (k, q) in per {
                el.loads.push(ElementLoad {
                    action: *k,
                    load: LoadSpec::LineRange {
                        value: *q,
                        value_end: None,
                        x1: *x1,
                        x2: *x2,
                        direction: LoadDirection::GravityLength,
                    },
                });
            }
            let analysis = analyze_beam(&BeamAnalysisInput {
                element: el,
                actions: actions.clone(),
                snow: None,
                wind: None,
                seismic: None,
            })?;
            groups.push(FloorGroup {
                name: format!("Grinda de sub peretele „{name}”"),
                pieces: 1,
                share: 1.0,
                analysis,
            });
        }
    }

    // reacțiunile pe acțiuni, însumate pe fețe, pe metru de reazem
    let mut reactions: Vec<FloorReaction> = Vec::new();
    for g in &groups[..n_main] {
        let a = &g.analysis;
        for (k, act) in a.actions.iter().enumerate() {
            let rs = &a.action_reactions[k];
            let (l, r) = (
                rs.first().map_or(0.0, |x| in_kn(x.fz)),
                rs.last().map_or(0.0, |x| in_kn(x.fz)),
            );
            let t: f64 = rs.iter().map(|x| in_kn(x.fz)).sum();
            let each: Vec<f64> = rs.iter().map(|x| in_kn(x.fz) / s).collect();
            match reactions
                .iter_mut()
                .find(|x| x.action.name == act.name && x.action.kind == act.kind)
            {
                Some(x) => {
                    x.left += l / s;
                    x.right += r / s;
                    x.total += t / s;
                    for (a, b) in x.supports.iter_mut().zip(&each) {
                        *a += b;
                    }
                }
                None => reactions.push(FloorReaction {
                    action: act.clone(),
                    left: l / s,
                    right: r / s,
                    total: t / s,
                    supports: each,
                }),
            }
        }
    }

    // vibrații EC5 7.3.3
    let vibration = inp.vibration.map(|vb| {
        let l = inp.spans.iter().copied().fold(0.0, f64::max);
        let g_area: f64 = inp
            .loads
            .iter()
            .filter(|x| {
                inp.actions
                    .get(x.action)
                    .is_some_and(|a| a.kind.is_permanent())
            })
            .map(|x| x.value)
            .sum();
        let self_w = sw_total / s;
        let mass = (g_area + self_w) * 1000.0 / GRAVITY;
        let ei_l = ei_sum / s;
        let f1 = std::f64::consts::PI / (2.0 * l * l) * (ei_l / mass.max(1.0)).sqrt();
        // modelul de placă ortotropă rezemată pe contur (fără rigiditatea la torsiune H,
        // acoperitor): f_mn = π/2·√((EI)_l·(m/ℓ)⁴ + (EI)_b·(n/B)⁴)/√m
        let plate = (vb.width > 0.0 && vb.deck_ei > 0.0)
            .then(|| plate_modes(l, vb.width, ei_l, vb.deck_ei, mass.max(1.0), 40.0));
        let mut values = vec![
            v("m", mass, "kg/m²"),
            v("(EI)_l", ei_l / 1000.0, "kNm²/m"),
            v("ℓ", l, "m"),
            v("f₁", f1, "Hz"),
        ];
        if let Some(pm) = &plate {
            values.push(v("f₁ placă", pm.f11, "Hz"));
            values.push(v("moduri < 40 Hz (placă)", pm.n40 as f64, ""));
        }
        let mut checks = vec![CheckResult {
            reference: "EC5 7.3.3(1) · (7.5)".into(),
            title: "Frecvența fundamentală f₁ > 8 Hz (altfel investigații speciale)".into(),
            utilization: 8.0 / f1.max(1e-6),
            values,
        }];
        // săgeata sub 1 kN: grinda (grupul) cu repartiția transversală a plăcii
        // k_dist = max(0,38 − 0,08·ln(14·(EI)_b / s⁴); 0,30)
        let k_dist = (0.38 - 0.08 * (14.0 * vb.deck_ei / s.powi(4)).ln()).clamp(0.30, 1.0);
        let ei_joist = ei_sum; // un interax (grupul de la o îmbinare)
        let w = k_dist * 1000.0 * l.powi(3) / (48.0 * ei_joist) * 1000.0;
        checks.push(CheckResult {
            reference: "EC5 7.3.3(2) · (7.3), NB: a = 1,0…1,6 mm/kN".into(),
            title: "Săgeata sub forța concentrată F = 1 kN: w/F ≤ a".into(),
            utilization: w / vb.a,
            values: vec![
                v("k_dist", k_dist, ""),
                v("(EI)_b", vb.deck_ei, "Nm²/m"),
                v("w/F", w, "mm/kN"),
                v("a", vb.a, "mm/kN"),
            ],
        });
        let (mut vv, mut v_lim) = (None, None);
        if f1 > 8.0 && vb.width > 0.0 && vb.deck_ei > 0.0 {
            let b = vb.width;
            let n40 = (((40.0 / f1).powi(2) - 1.0).max(0.0) * (b / l).powi(4) * ei_l / vb.deck_ei)
                .powf(0.25);
            let vel = 4.0 * (0.4 + 0.6 * n40) / (mass * b * l + 200.0);
            let bb = b_from_a(vb.a);
            let lim = bb.powf(f1 * vb.damping - 1.0);
            checks.push(CheckResult {
                reference: "EC5 7.3.3(2) · (7.4), (7.6), (7.7), Figura 7.2".into(),
                title: "Viteza de răspuns la impuls unitar: v ≤ b^(f₁ζ−1)".into(),
                utilization: vel / lim,
                values: vec![
                    v("n₄₀", n40, ""),
                    v("b (din a)", bb, ""),
                    v("ζ", vb.damping, ""),
                    v("v", vel * 1000.0, "mm/(Ns²)"),
                    v("v_lim", lim * 1000.0, "mm/(Ns²)"),
                ],
            });
            vv = Some(vel);
            v_lim = Some(lim);
        }
        VibrationResult {
            mass,
            ei_l,
            f1,
            f1_plate: plate.as_ref().map(|p| p.f11),
            n40_plate: plate.as_ref().map(|p| p.n40),
            w,
            k_dist,
            v: vv,
            v_lim,
            checks,
        }
    });
    if vibration.is_some() {
        notes.push(
            "Vibrații (EC5 7.3.3): masa doar din acțiunile permanente; săgeata sub 1 kN pe un \
             interax, cu repartiția transversală a plăcii k_dist = max(0,38 − 0,08·ln(14·(EI)_b/s⁴); \
             0,30) (relația din anexa națională britanică, EC5 nu dă una)."
                .into(),
        );
    }

    let max_utilization = groups
        .iter()
        .map(|g| g.analysis.max_utilization)
        .chain(
            vibration
                .iter()
                .flat_map(|vb| vb.checks.iter().map(|c| c.utilization)),
        )
        .fold(0.0, f64::max);
    Ok(FloorAnalysis {
        groups,
        reactions,
        vibration,
        deck: deck_model,
        notes,
        ok: max_utilization <= 1.0,
        max_utilization,
    })
}

/// Reacțiunile planșeului pe un reazem, ca încărcare liniară [kN/m] pe acțiuni.
pub fn floor_reaction(inp: &FloorInput, right: bool) -> Result<Vec<(Action, f64)>, AnalysisError> {
    let r = analyze_floor(inp)?;
    Ok(r.reactions
        .into_iter()
        .map(|x| (x.action, if right { x.right } else { x.left }))
        .collect())
}

/// Reacțiunea pe reazemul `index` (0 = stânga, apoi reazemele intermediare, ultimul = dreapta).
pub fn floor_support_reaction(
    inp: &FloorInput,
    index: usize,
) -> Result<Vec<(Action, f64)>, AnalysisError> {
    let r = analyze_floor(inp)?;
    Ok(r.reactions
        .into_iter()
        .map(|x| {
            let v = x.supports.get(index).copied().unwrap_or(0.0);
            (x.action, v)
        })
        .collect())
}
