//! Căpriorul șarpantei: încărcările lui, cazurile de vânt și de zăpadă și calculul, fie ca un
//! singur căprior rezemat pe pane, fie ca pereche de căpriori articulați la coamă, cu clești.

use wc_actions::lookup::{kind_or_add, position_named};
use wc_actions::{Action, ActionKind};
use wc_common::units::m;
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::MemberDesign;
use wc_loads::wind::WindRoof;
use wc_statics::{BeamModel, LoadDirection};

use crate::beam_analysis::{
    analyze_beam, BeamAnalysis, BeamAnalysisInput, BeamElement, ElementLoad, ElementWind, LoadSpec,
    SlsOptions,
};
use crate::panel::PanelGirder;
use crate::roof::pair::{analyze_pair, PairOutput};

use super::*;

/// Rezultatul căpriorului și tot ce duce el mai departe, spre pane, cosoroabe și îmbinări.
pub(super) struct Rafters {
    /// Căpriorul (cel din stânga, la perechea de căpriori).
    pub rafter: BeamAnalysis,
    /// Căpriorul din dreapta; există doar la perechea de căpriori.
    pub right: Option<BeamAnalysis>,
    /// Piesa căpriorului așa cum intră în calcul: lățită la panou, cu lungimile de flambaj puse.
    pub member: MemberDesign,
    pub wind: Vec<RafterWindCase>,
    pub wind_e: Option<WindStripWidths>,
    pub collar: Option<AxialMember>,
    pub collar2: Option<AxialMember>,
    /// Forța din articulația de la coamă, pe acțiuni (doar la perechea de căpriori).
    pub ridge_force: Option<Vec<[f64; 2]>>,
    pub thrust: Option<Thrust>,
}

/// Ce au în comun cele două feluri de calcul: datele, schema statică și piesa căpriorului.
struct Setup<'a> {
    inp: &'a PurlinRoofInput,
    beam: &'a BeamModel,
    member: MemberDesign,
    panel_girder: Option<&'a PanelGirder>,
    /// Vântul se pune pe toate zonele acoperișului (înfășurătoare), nu doar pe zona aleasă.
    envelope: bool,
}

impl Setup<'_> {
    /// Căpriorul ca element de calcul; `auto` = zăpada și vântul le pune singur calculul grinzii.
    fn element(&self, name: &str, loads: Vec<ElementLoad>, auto: bool) -> BeamElement {
        let Setup { inp, envelope, .. } = *self;
        BeamElement {
            wall_wind: None,
            snow_drift: inp
                .snow_drift
                .filter(|_| inp.auto_snow && inp.snow.is_some()),
            fire: inp.fire,
            name: format!("{} · {name}", inp.name),
            member: self.member.clone(),
            beam: self.beam.clone(),
            tributary_width: Some(m(inp.geometry.rafter_spacing)),
            self_weight: true,
            auto_snow: auto && inp.auto_snow,
            auto_wind: inp
                .wind_zone
                .filter(|_| auto && !envelope)
                .map(|zone| ElementWind {
                    theta90: false,
                    roof: WindRoof::Duopitch,
                    zone,
                    area: None,
                }),
            auto_seismic: inp.seismic.is_some(),
            loads,
            sls: SlsOptions {
                category: DeflectionCategory::RaftersAndPurlins,
                provisional: false,
                precamber: m(0.0),
            },
            panel: self.panel_girder.cloned(),
            deck: None,
        }
    }

    fn input(&self, element: BeamElement, actions: &[Action]) -> BeamAnalysisInput {
        BeamAnalysisInput {
            element,
            actions: actions.to_vec(),
            snow: self.inp.snow,
            wind: self.inp.wind,
            seismic: self.inp.seismic,
        }
    }
}

/// Calculează căpriorul: strânge încărcările, alege felul de calcul (căprior pe pane sau pereche
/// articulată la coamă) și leagă la loc cazurile de vânt de acțiunile rămase în rezultat.
pub(super) fn analyze_rafters(
    inp: &PurlinRoofInput,
    beam: &BeamModel,
    panel_girder: Option<&PanelGirder>,
    collar_member: &MemberDesign,
) -> Result<Rafters, RoofError> {
    let g = &inp.geometry;
    let mut actions = inp.actions.clone();
    let g_idx = match first_permanent(&actions) {
        Some(i) => i,
        None => {
            actions.push(Action::new("G", ActionKind::Permanent));
            actions.len() - 1
        }
    };
    let mut loads = inp.rafter_loads.clone();
    if inp.dead_load != 0.0 {
        loads.push(ElementLoad {
            action: g_idx,
            load: LoadSpec::Area {
                value: inp.dead_load,
                direction: LoadDirection::GravityLength,
            },
        });
    }
    let has_manual_wind = loads
        .iter()
        .any(|l| actions.get(l.action).map(|a| a.kind) == Some(ActionKind::Wind));
    let pair = !g.ridge_purlin && g.ridge_hinge;
    let envelope = (inp.wind_all_zones || pair && inp.wind_zone.is_some()) && !has_manual_wind;
    let mut rafter_member = inp.members.rafter.clone();
    if let Some(gd) = panel_girder {
        rafter_member.section = rafter_member.section.widened(gd.lines as f64);
    }
    rafter_member.stability = rafter_stability(g, beam, rafter_member.stability);
    let su = Setup {
        inp,
        beam,
        member: rafter_member,
        panel_girder,
        envelope,
    };
    let mut out = if pair {
        pair_rafters(&su, collar_member, &mut actions, loads)?
    } else {
        single_rafter(&su, &mut actions, loads)?
    };
    // analyze_beam păstrează doar acțiunile care încarcă efectiv căpriorul: indexurile se refac
    // după nume
    let Rafters { rafter, wind, .. } = &mut out;
    for c in wind {
        let remap = |i: usize| position_named(&rafter.actions, &actions[i].name);
        c.action_pressure = c.action_pressure.and_then(remap);
        c.action_suction = c.action_suction.and_then(remap);
        c.actions_mixed = c.actions_mixed.iter().filter_map(|&i| remap(i)).collect();
    }
    Ok(out)
}

/// Perechea de căpriori articulați la coamă, fără pană de coamă: cele două ape se calculează
/// împreună, legate prin clești. De aici vin și forța de la coamă și împingerea pe cosoroabe.
fn pair_rafters(
    su: &Setup,
    collar_member: &MemberDesign,
    actions: &mut Vec<Action>,
    mut loads: Vec<ElementLoad>,
) -> Result<Rafters, RoofError> {
    let Setup { inp, envelope, .. } = *su;
    let g = &inp.geometry;
    let mut loads_r = loads.clone();
    let (cases, e) = if envelope {
        pair_wind_cases(
            inp.wind,
            inp.hipped_wind,
            g.rafter_spacing,
            g.overhang,
            su.beam,
            actions,
            &mut loads,
            &mut loads_r,
        )?
    } else {
        (vec![], None)
    };
    // zăpada: (i) μ1 pe ambele ape; (ii) 0,5·μ1 pe apa din stânga și μ1 pe cea din dreapta
    if inp.auto_snow
        && !loads
            .iter()
            .any(|l| matches!(l.load, LoadSpec::Snow { .. }))
    {
        let (si, sii) = pair_snow(actions, &mut loads, &mut loads_r);
        // zăpada atârnată, din s-ul fiecărei ape (0,5·μ1 pe stânga la cazul (ii))
        if let (Some(full), Some(half)) = (eave_snow_load(inp, 1.0), eave_snow_load(inp, 0.5)) {
            loads.push(eave_point(si, full));
            loads.push(eave_point(sii, half));
            loads_r.push(eave_point(si, full));
            loads_r.push(eave_point(sii, full));
        }
    }
    let out = analyze_pair(
        su.input(su.element("căprior stânga", loads.clone(), false), actions),
        su.input(su.element("căprior dreapta", loads_r, false), actions),
        &g.collar_x()
            .iter()
            .chain(g.collar2_x().iter())
            .map(|xc| (collar_member, g.overhang.max(0.0) + xc))
            .collect::<Vec<_>>(),
    )?;
    let (collar, collar2) = collar_members(inp, collar_member, &out);
    let thrust = design_thrust(&out.left.actions, out.plate_h, g.rafter_spacing);
    Ok(Rafters {
        rafter: out.left,
        right: Some(out.right),
        member: su.member.clone(),
        wind: cases,
        wind_e: e,
        collar,
        collar2,
        ridge_force: Some(out.ridge),
        thrust: Some(thrust),
    })
}

/// Cleștii perechii de căpriori (rândul de jos și, dacă există, rândul 2), ca bare axiale.
fn collar_members(
    inp: &PurlinRoofInput,
    collar_member: &MemberDesign,
    out: &PairOutput,
) -> (Option<AxialMember>, Option<AxialMember>) {
    let g = &inp.geometry;
    let ra = &out.left.actions;
    let fire = crate::roof::fire_all_around(inp);
    let mut collar = None;
    let mut collar2 = None;
    if let (Some(n), Some(xc2)) = (out.collar_n.get(1), g.collar2_x()) {
        let mut am = axial_member(
            "Clește (rândul 2)".into(),
            collar_member,
            out.collar_length[1],
            ra,
            n.clone(),
            fire,
        );
        am.x = xc2;
        collar2 = Some(am);
    }
    if let Some(n) = out.collar_n.first().cloned() {
        // cleștele prins în montanții pereților, sub talpa de sus: forța din el crește cu
        // L/(L−e) (montantul e o pârghie cu reazemul la clește)
        let n = match &inp.collar_wall {
            Some(cw) if cw.stud_height > cw.depth && cw.depth > 0.0 => {
                let f = cw.stud_height / (cw.stud_height - cw.depth);
                n.iter().map(|x| x * f).collect()
            }
            _ => n,
        };
        let mut am = axial_member(
            "Clește".into(),
            collar_member,
            out.collar_length[0],
            ra,
            n,
            fire,
        );
        am.x = g.collar_x().unwrap_or(0.0);
        collar = Some(am);
    }
    (collar, collar2)
}

/// Împingerea pe cosoroabe: valoarea de calcul maximă din combinațiile SLU.
fn design_thrust(ra: &[Action], plate_h: Vec<[f64; 2]>, rafter_spacing: f64) -> Thrust {
    let mut best = (0.0f64, String::new());
    for c in wc_actions::combinations::uls(ra) {
        for side in 0..2 {
            let h: f64 = c
                .factors
                .iter()
                .zip(&plate_h)
                .map(|(f, h)| f * h[side])
                .sum();
            if h.abs() > best.0.abs() {
                best = (h, c.name.clone());
            }
        }
    }
    Thrust {
        per_action: plate_h,
        design_max: best.0,
        design_per_m: best.0 / rafter_spacing,
        combination: best.1,
    }
}

/// Căpriorul rezemat pe pane: grindă continuă înclinată, cu vântul și zăpada puse automat.
fn single_rafter(
    su: &Setup,
    actions: &mut Vec<Action>,
    mut loads: Vec<ElementLoad>,
) -> Result<Rafters, RoofError> {
    let Setup { inp, envelope, .. } = *su;
    let (cases, e) = if envelope {
        rafter_wind_cases(inp, su.beam, actions, &mut loads)?
    } else {
        (vec![], None)
    };
    let manual_snow = loads
        .iter()
        .any(|l| matches!(l.load, LoadSpec::Snow { .. }));
    if let Some(p) = eave_snow_load(inp, 1.0).filter(|_| !manual_snow) {
        let si = kind_or_add(actions, ActionKind::Snow, "S");
        loads.push(eave_point(si, p));
    }
    let rafter = analyze_beam(&su.input(su.element("căprior", loads, true), actions))?;
    Ok(Rafters {
        rafter,
        right: None,
        member: su.member.clone(),
        wind: cases,
        wind_e: e,
        collar: None,
        collar2: None,
        ridge_force: None,
        thrust: None,
    })
}
