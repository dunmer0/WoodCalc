//! Modelul de bare pentru `wc-frame3d`: secțiunile, legăturile de la capete, piesele compuse.

use crate::structure3d::elements::{elements, Element};
use wc_common::units::m;
use wc_ec5::{MemberDesign, Stability};
use wc_frame3d::{EndSprings, Model};

use super::*;

/// `ly`, `lz`, `lt`: distanța dintre reazemele laterale ale elementului pe fiecare direcție [m].
pub(super) fn member_of(
    inp: &Structure3dInput,
    b: usize,
    ly: f64,
    lz: f64,
    lt: f64,
    held: bool,
) -> MemberDesign {
    let bar = &inp.bars[b];
    let mut md = inp.sections[bar.section].design();
    md.stability = Stability {
        l_ef_y: Some(m(bar.beta_y.max(0.01) * ly)),
        l_ef_z: Some(m(bar
            .restraint_z
            .or(held.then_some(0.0))
            .map_or(f64::INFINITY, |x| x.max(0.01))
            .min(bar.beta_z.max(0.01) * lz))),
        l_ef_ltb: if bar.ltb_braced { None } else { Some(m(lt)) },
        beta_y: None,
        beta_z: None,
        ltb_case: None,
    };
    md.bearing = None;
    md
}

pub(super) fn has_springs(e: &EndSprings) -> bool {
    [e.ux, e.uy, e.uz, e.rx, e.ry, e.rz]
        .iter()
        .any(|k| k.is_some_and(|k| k > 0.0))
}

/// Modelul pentru SLU: arcurile îmbinărilor cu Ku = 2/3·Kser (EC5 2.2.2); rigid și eliberat
/// rămân la fel.
pub(super) fn uls_model(m: &Model, plates: &[panels::Prepared]) -> Model {
    let ku = |e: EndSprings| {
        let f = |k: Option<f64>| k.map(|k| k * 2.0 / 3.0);
        EndSprings {
            ux: f(e.ux),
            uy: f(e.uy),
            uz: f(e.uz),
            rx: f(e.rx),
            ry: f(e.ry),
            rz: f(e.rz),
        }
    };
    let mut o = m.clone();
    o.panels = panels::shear_panels(plates, true);
    for b in o.bars.iter_mut() {
        b.end_i = ku(b.end_i);
        b.end_j = ku(b.end_j);
    }
    o
}

/// Modelul pentru calculul de ordinul 2: rigiditățile de calcul, E_d = E_mean / γM și
/// G_d = G_mean / γM (EC5 2.2.2(3) și 2.4.1(2)), iar la îmbinări și la plăcile prinse cu tije
/// K_u / γM. Reazemele elastice rămân cum au fost date.
pub(super) fn design_model(inp: &Structure3dInput, uls: &Model) -> Model {
    let gc = wc_materials::coefficients::GAMMA_M_CONNECTIONS;
    let kd = |e: EndSprings| {
        let f = |k: Option<f64>| k.map(|k| k / gc);
        EndSprings {
            ux: f(e.ux),
            uy: f(e.uy),
            uz: f(e.uz),
            rx: f(e.rx),
            ry: f(e.ry),
            rz: f(e.rz),
        }
    };
    let mut o = uls.clone();
    for (b, sb) in o.bars.iter_mut().zip(&inp.bars) {
        // oțelul intră cu E nominal (SR EN 1993-1-1 5.2.1, γM1 = 1,0)
        let gm = inp.sections.get(sb.section).map_or(gc, |g| {
            if g.steel.is_some() {
                1.0
            } else {
                wc_materials::coefficients::gamma_m(g.member.material.kind())
            }
        });
        b.e /= gm;
        b.g /= gm;
        b.shear_y /= gc;
        b.end_i = kd(b.end_i);
        b.end_j = kd(b.end_j);
    }
    for p in o.panels.iter_mut() {
        p.gt /= gc;
    }
    o
}

/// Modelul FE (fără încărcări) pentru structura dată, cu rigiditățile de serviciu (Kser).
pub fn frame_model(inp: &Structure3dInput) -> Result<Model, Structure3dError> {
    let mut bars = Vec::with_capacity(inp.bars.len());
    for (k, b) in inp.bars.iter().enumerate() {
        if b.i >= inp.nodes.len() || b.j >= inp.nodes.len() {
            let e = wc_frame3d::FrameError::BadNode { bar: k };
            return Err(Structure3dError::Frame(e.to_string()));
        }
        let g = inp
            .sections
            .get(b.section)
            .ok_or(Structure3dError::BadSection { bar: k })?;
        let s = g.design().section;
        let piece = g.member.section;
        let p = g.member.material.props();
        if let Some(st) = &g.steel {
            if g.steel_profile().is_none() {
                return Err(Structure3dError::UnknownProfile {
                    section: g.name.clone(),
                    profile: st.profile.clone(),
                });
            }
        }
        // (E, G, A, Iy, Iz, It, κ)
        let stiff = match g.steel_profile() {
            Some((pr, _)) => [
                wc_materials::steel::E_STEEL,
                wc_materials::steel::G_STEEL,
                pr.a,
                pr.iy,
                pr.iz,
                pr.it,
                (pr.av_z / pr.a).clamp(0.05, 1.0),
            ],
            None => [
                wc_common::units::in_n_mm2(p.e0_mean),
                wc_common::units::in_n_mm2(p.g_mean),
                wc_common::units::in_mm2(s.area()),
                wc_common::units::in_mm4(s.i_y()),
                wc_common::units::in_mm4(s.i_z()),
                // piesele alăturate se răsucesc fiecare în parte
                wc_common::units::in_mm4(piece.i_tor()) * g.pieces.max(1) as f64,
                5.0 / 6.0,
            ],
        };
        bars.push(wc_frame3d::Bar {
            i: b.i,
            j: b.j,
            e: stiff[0],
            g: stiff[1],
            area: stiff[2],
            iy: stiff[3],
            iz: stiff[4],
            it: stiff[5],
            kappa: stiff[6],
            shear_y: 0.0,
            hinge_i: b.hinge_i,
            hinge_j: b.hinge_j,
            roll_deg: b.roll_deg,
            end_i: b.end_i,
            end_j: b.end_j,
            tension_only: b.tension_only,
            compression_only: b.compression_only,
            ecc_i: None,
            ecc_j: None,
        });
        if let Some(e) = b.ecc.filter(|e| e.calc && (e.y != 0.0 || e.z != 0.0)) {
            let (Some(ni), Some(nj)) = (inp.nodes.get(b.i), inp.nodes.get(b.j)) else {
                continue;
            };
            let r = wc_frame3d::axes(ni.v(), nj.v(), b.roll_deg);
            let off: [f64; 3] = std::array::from_fn(|q| (e.y * r[1][q] + e.z * r[2][q]) / 1000.0);
            let last = bars.last_mut().unwrap();
            last.ecc_i = Some(off);
            last.ecc_j = Some(off);
        }
    }
    let mut model = Model {
        nodes: inp.nodes.clone(),
        bars,
        supports: inp.supports.clone(),
        segments: inp.segments.unwrap_or(8).clamp(2, 40),
        panels: panels::shear_panels(&panels::prepare(inp), false),
    };
    set_built_up(inp, &mut model, false);
    Ok(model)
}

/// Pune rigiditatea barelor din mai multe piese pe direcția în care se înșiră ele.
pub(super) fn set_built_up(inp: &Structure3dInput, model: &mut Model, ultimate: bool) {
    let n = inp.nodes.len();
    if inp
        .sections
        .iter()
        .all(|g| spaced::column(g, 1e3).is_none())
        || inp.bars.iter().any(|b| b.i >= n || b.j >= n)
    {
        return;
    }
    for (b, c) in spaced::columns(inp, &elements_of(inp, model))
        .into_iter()
        .enumerate()
    {
        if let Some((c, l)) = c {
            spaced::set_stiffness(&mut model.bars[b], &c, l, ultimate);
        }
    }
}

pub(super) fn elements_of(inp: &Structure3dInput, model: &Model) -> Vec<Element> {
    let sections: Vec<usize> = inp.bars.iter().map(|b| b.section).collect();
    elements(model, &sections)
}
