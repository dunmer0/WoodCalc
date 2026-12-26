//! Pereți timberframe (structură ușoară din montanți, tălpi și plăci colaborante).
//!
//! Model simplificat, element cu element (NP 005-2022 5.3.1, SR EN 1995-1-1):
//! - **montanții** sunt articulați la ambele capete (pe tălpi): compresiune din încărcările de pe
//!   talpa superioară (șarpantă, ferme, planșee) și din greutatea peretelui, încovoiere din vântul
//!   perpendicular pe perete (CR 1-1-4 zonele A–E) și din excentricitatea încărcării; flambajul
//!   după axa tare pe toată înălțimea, după axa slabă blocat de placare (NP 005 5.3.1.4(76))
//!   sau, fără placare, între rigidizări (EC5 6.3.2);
//! - **talpa superioară**: grindă culcată între montanți, încărcată de căpriori / ferme (forță
//!   concentrată la mijloc dacă sunt rari, altfel uniform), plus strivirea sub / peste montant;
//! - **talpa inferioară**: compresiune perpendiculară pe fibre sub montanți (EC5 6.1.5,
//!   NP 005 5.3.1.4(77));
//! - **golurile**: buiandrug simplu rezemat pe montanții scurți (jack), cu strivirea pe reazem și
//!   săgeata; montanții scurți comprimați; montanții de lângă gol (king) preiau vântul de pe
//!   jumătate din gol;
//! - **diafragma** (șaiba peretelui) după EC5 9.2.4.2 metoda A: panourile pline dintre goluri,
//!   plăcile de lățime ≥ h/4, Fi,v,Rd = Ff,Rd · bi · ci / s, Ff,Rd majorat cu 1,2 pe marginile
//!   plăcii (9.2.4.2(5)), suma pe fețe (9.2.4.2(7)); forța de ancorare la capete Ft = Fv · h / b
//!   (9.23), compresiunea în montantul de capăt și ancorele tălpii inferioare (lunecare).
//!
//! Încărcările de pe talpa superioară se pot lua direct din calculul unei șarpante pe scaune
//! (reacțiunea căpriorilor pe cosoroabă) sau al unei ferme (reacțiunea pe reazem), pe acțiuni.
//! Vântul de pe acoperiș nu are aceleași direcții ca vântul pe pereți, așa că pentru montanți se
//! adaugă fiecărei ipoteze de vânt pe perete apăsarea maximă din vântul pe acoperiș (acoperitor),
//! iar pentru ancorarea la răsturnare ridicarea maximă.
pub mod base;
pub mod links;
pub mod vierendeel;

mod actions;
mod anchorage;
mod bracing;
mod context;
mod ledger;
mod openings;
mod racking;
mod rules;
mod source;
mod studs;
#[cfg(test)]
mod tests;
mod types;

pub use crate::roof::PostLine;
pub(crate) use source::roof_eaves;
pub use source::{base_loads, self_weight_line};
pub use studs::effective_spacing;
pub(crate) use studs::envelope;
pub use types::*;

use actions::{wall_actions, WallActions};
use base::{base_reactions, BaseCtx, BaseRacking};
use context::{geo, WallCtx, WallParts};

/// Calculul unui perete: acțiunile, apoi verificările pe rând (montanți, tălpi, goluri, planșeul
/// prins la față, forțele orizontale din planul peretelui, regulile de alcătuire).
pub fn analyze_wall(inp: &WallInput) -> Result<WallAnalysis, WallError> {
    let (h, s) = (inp.height, effective_spacing(inp));
    validate(inp, h, s)?;
    let mut out = WallParts::default();
    let acts = wall_actions(inp, h, s, &mut out.notes)?;
    let cx = WallCtx::new(inp, h, s, &acts, &mut out.notes)?;

    studs::current_stud(&cx, &mut out)?;
    studs::plates(&cx, &mut out);
    studs::point_loads(&cx, &mut out);
    openings::openings(&cx, &mut out)?;
    ledger::floor_ledger(&cx, &acts, &mut out);
    // forțele orizontale din planul peretelui: diagonale sau diafragmă din plăci
    let has_h = acts.loads.iter().any(|l| l.h.abs() > 1e-12);
    if inp.racking.enabled && has_h {
        match &inp.racking.bracing {
            Some(br) => bracing::diagonal_bracing(&cx, br, &mut out)?,
            None => racking::sheathing_racking(&cx, &mut out)?,
        }
    }
    rules::detailing_rules(&cx, &mut out);
    Ok(finish(inp, acts, out))
}

fn validate(inp: &WallInput, h: f64, s: f64) -> Result<(), WallError> {
    let len = inp.length;
    if [h, len, s].iter().any(|x| x.is_nan() || *x <= 0.0) {
        return geo("înălțimea, lungimea și distanța dintre montanți trebuie să fie pozitive");
    }
    for (k, o) in inp.openings.iter().enumerate() {
        if o.width <= 0.0 || o.height <= 0.0 || o.x < 0.0 || o.x + o.width > len + 1e-9 {
            return Err(WallError::Geometry(format!(
                "golul {} iese din perete sau are dimensiuni nule",
                k + 1
            )));
        }
        if o.height >= h {
            return Err(WallError::Geometry(format!(
                "golul {} e mai înalt decât montanții",
                k + 1
            )));
        }
        if o.sill.is_nan() || o.sill < 0.0 || o.sill >= o.height - 0.05 {
            return Err(WallError::Geometry(format!(
                "parapetul golului {} trebuie să fie între 0 și înălțimea golului",
                k + 1
            )));
        }
    }
    Ok(())
}

/// Strânge rezultatele: gradul maxim de utilizare și reacțiunile de la bază.
fn finish(inp: &WallInput, acts: WallActions, out: WallParts) -> WallAnalysis {
    let WallActions {
        actions,
        loads,
        combos,
        g_idx,
        source,
        wind_cases,
        load_spacing,
        point_values,
        ..
    } = acts;
    let WallParts {
        mut members,
        bearings,
        lintels,
        vierendeels,
        mut joints,
        rules,
        notes,
        linked_studs,
        link_member,
        link_joint,
        racking,
        bracing,
    } = out;
    members.extend(link_member);
    joints.extend(link_joint);
    let max_utilization = members
        .iter()
        .map(|m| m.max_utilization)
        .chain(bearings.iter().map(|b| b.result.max_utilization))
        .chain(lintels.iter().map(|l| l.max_utilization))
        .chain(vierendeels.iter().map(|l| l.result.joint.max_utilization))
        .chain(racking.iter().map(|r| r.max_utilization))
        .chain(bracing.iter().map(|r| r.max_utilization))
        .chain(joints.iter().map(|j| j.report.max_utilization))
        .chain(rules.iter().map(|r| r.utilization))
        .fold(0.0, f64::max);
    let ok = max_utilization <= 1.0 + 1e-9;
    let base_racking = match (&racking, &inp.racking.bracing) {
        (Some(r), _) => BaseRacking::Diaphragm(&r.segments),
        (None, Some(br)) if bracing.is_some() => BaseRacking::Bracing {
            panels: br.panels,
            width: br.panel_width,
            whole: br.whole_wall && inp.length > br.panel_width,
        },
        _ => BaseRacking::None,
    };
    let base = base_reactions(&BaseCtx {
        inp,
        actions: &actions,
        loads: &loads,
        g_idx,
        g_self: self_weight_line(inp),
        point_values: &point_values,
        racking: base_racking,
    });
    WallAnalysis {
        actions,
        combinations: combos,
        loads,
        source,
        wind: wind_cases,
        load_spacing,
        members,
        linked_studs,
        bearings,
        lintels,
        vierendeels,
        racking,
        bracing,
        joints,
        rules,
        base,
        notes,
        max_utilization,
        ok,
    }
}
