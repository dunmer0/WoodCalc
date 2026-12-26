//! Grinzile planșeului: grupurile de grinzi de pe un interax (dulapi, fețele panoului sau
//! panoul Vierendeel), grinzile de sub pereții paraleli cu ele și reacțiunile pe reazeme.

use wc_common::units::{in_kn, in_m, m};
use wc_ec5::MemberDesign;
use wc_statics::{BeamModel, LoadDirection};

use crate::beam_analysis::{
    analyze_beam, AnalysisError, BeamAnalysisInput, BeamElement, ElementLoad, LoadSpec, SlsOptions,
};
use crate::floor::deck::DeckModel;
use crate::floor::loads::{FloorLoads, WallLoad};
use crate::panel::PanelGirder;

use super::*;

/// Ce au în comun toate grinzile planșeului.
pub(super) struct FloorCtx<'a> {
    pub inp: &'a FloorInput,
    /// Interaxul grinzilor [m].
    pub s: f64,
    pub beam: &'a BeamModel,
    pub loads: &'a FloorLoads,
    pub sls_opt: SlsOptions,
}

/// Grupurile de grinzi de pe un interax și ce rezultă din ele pentru restul calculului.
pub(super) struct MainGroups {
    pub groups: Vec<FloorGroup>,
    /// Rigiditatea la încovoiere a unui interax [Nm²].
    pub ei_sum: f64,
    /// Greutatea proprie a grinzilor de pe un interax [kN/m].
    pub sw_total: f64,
    /// Grinda de sub un perete paralel cu grinzile: tot interaxul pe o singură linie de grinzi.
    pub along_template: Option<BeamElement>,
}

/// EI [Nm²] al unei grinzi (E0,mean).
fn ei(md: &MemberDesign) -> f64 {
    let e = wc_common::units::in_n_mm2(md.material.props().e0_mean) * 1e6;
    let (b, h) = (in_m(md.section.b), in_m(md.section.h));
    e * b * h * h * h / 12.0
}

/// Panoul cu cadru dublu lucrând ca grindă Vierendeel pe grosime: un singur grup.
pub(super) fn vierendeel_panel(
    cx: &FloorCtx,
    top: &MemberDesign,
    per_face: usize,
    gd: &PanelGirder,
    notes: &mut Vec<String>,
) -> Result<MainGroups, AnalysisError> {
    let FloorCtx {
        inp,
        s,
        beam,
        loads,
        ..
    } = *cx;
    let n = per_face.max(1);
    let mut gd = gd.clone();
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
        wall_wind: None,
        snow_drift: None,
        fire: None,
        name: format!("Panou ({n} piese pe fiecare față la îmbinare)"),
        member: top.widened(n),
        beam: beam.clone(),
        tributary_width: Some(m(s)),
        self_weight: true,
        auto_snow: false,
        auto_wind: None,
        auto_seismic: false,
        loads: [
            loads.area.clone(),
            loads.cross_loads(s, 1.0),
            loads.point_loads(s),
        ]
        .concat(),
        sls: cx.sls_opt.clone(),
        panel: Some(gd),
        deck: None,
    };
    let analysis = analyze_beam(&BeamAnalysisInput {
        element: el.clone(),
        actions: loads.actions.clone(),
        snow: None,
        wind: None,
        seismic: None,
    })?;
    let pm = analysis.panel.as_ref().map(|p| p.model.clone());
    let ei_eff = pm.as_ref().map_or(0.0, |p| p.ei_eff * 1000.0);
    let sw = pm
        .as_ref()
        .map_or(0.0, |p| p.timber_weight + p.straw_weight);
    Ok(MainGroups {
        groups: vec![FloorGroup {
            name: "Panou Vierendeel".into(),
            pieces: n,
            share: 1.0,
            analysis,
        }],
        ei_sum: ei_eff,
        sw_total: sw,
        along_template: Some(el),
    })
}

/// Dulapii simpli sau cele două fețe ale panoului fără conlucrare: încărcarea se împarte între
/// grupuri după rigiditatea la încovoiere, ca fețele să aibă aceeași săgeată.
pub(super) fn joist_groups(
    cx: &FloorCtx,
    groups_spec: &[(String, MemberDesign, usize)],
    deck_model: Option<&DeckModel>,
) -> Result<MainGroups, AnalysisError> {
    let FloorCtx {
        inp,
        s,
        beam,
        loads,
        ..
    } = *cx;
    let g_action = loads.g_action;
    let mut along_template: Option<BeamElement> = None;
    let eis: Vec<f64> = groups_spec
        .iter()
        .map(|(_, md, n)| match deck_model {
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
        let mut loads = cx.loads.area.clone();
        loads.extend(cx.loads.cross_loads(s, share));
        loads.extend(cx.loads.point_loads(s * share));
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
            wall_wind: None,
            snow_drift: None,
            fire: None,
            name: name.clone(),
            member: md.widened(*n),
            beam: beam.clone(),
            tributary_width: Some(m(s * share)),
            self_weight: g_action.is_none(),
            auto_snow: false,
            auto_wind: None,
            auto_seismic: false,
            loads,
            sls: cx.sls_opt.clone(),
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
                wall_wind: None,
                snow_drift: None,
                fire: None,
                tributary_width: Some(m(s)),
                member: md.widened(*n),
                ..el.clone()
            });
        }
        let analysis = analyze_beam(&BeamAnalysisInput {
            element: el,
            actions: cx.loads.actions.clone(),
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
    Ok(MainGroups {
        groups,
        ei_sum,
        sw_total,
        along_template,
    })
}

/// Grinzile de sub pereții paraleli cu ele: fiecare duce singură tot peretele.
pub(super) fn beams_under_walls(
    cx: &FloorCtx,
    tpl: &BeamElement,
    groups: &mut Vec<FloorGroup>,
) -> Result<(), AnalysisError> {
    for WallLoad {
        name, x1, x2, per, ..
    } in cx.loads.walls.iter().filter(|w| w.along)
    {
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
            actions: cx.loads.actions.clone(),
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
    Ok(())
}

/// Reacțiunile pe acțiuni, însumate pe grupuri, pe metru de reazem.
pub(super) fn line_reactions(groups: &[FloorGroup], s: f64) -> Vec<FloorReaction> {
    let mut reactions: Vec<FloorReaction> = Vec::new();
    for g in groups {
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
    reactions
}
