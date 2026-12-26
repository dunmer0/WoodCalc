//! Încărcările structurii pe acțiunile proiectului: greutatea proprie a barelor, suprafețele
//! care își împart încărcarea pe bare și încărcările date direct pe bare și în noduri.

use wc_frame3d::{BarLoad, BarPoint, Dir, LoadCase, Model, NodeLoad};

use super::*;

/// Încărcările pe acțiunile proiectului, înainte de cazurile generate (vânt pe zone, seism…).
pub(super) struct Loads {
    /// Cazul de încărcare al fiecărei acțiuni.
    pub cases: Vec<LoadCase>,
    /// Încărcările de desenat, pe acțiuni.
    pub drawn: Vec<Vec<DrawnLoad>>,
    /// Greutatea proprie a structurii [kN].
    pub self_weight: f64,
    pub surfaces: Vec<SurfaceInfo>,
    /// Împărțirea fiecărei suprafețe pe barele ei: (suprafața, ariile aferente).
    pub trs: Vec<(usize, Tributary)>,
}

pub(super) fn project_loads(
    inp: &Structure3dInput,
    model: &Model,
    lengths: &[f64],
    warnings: &mut Vec<String>,
) -> Result<Loads, Structure3dError> {
    let na = inp.actions.len();
    let mut cases: Vec<LoadCase> = vec![LoadCase::default(); na];
    let mut drawn: Vec<Vec<DrawnLoad>> = vec![Vec::new(); na];
    let self_weight = add_self_weight(inp, model, lengths, &mut cases, &mut drawn, warnings);
    let (surfaces, trs) = add_surfaces(inp, &mut cases, &mut drawn, warnings)?;
    add_direct_loads(inp, &mut cases)?;
    Ok(Loads {
        cases,
        drawn,
        self_weight,
        surfaces,
        trs,
    })
}

/// Greutatea proprie a barelor (la piesele distanțate, cu fururile), pe prima acțiune
/// permanentă. Întoarce totalul [kN].
fn add_self_weight(
    inp: &Structure3dInput,
    model: &Model,
    lengths: &[f64],
    cases: &mut [LoadCase],
    drawn: &mut [Vec<DrawnLoad>],
    warnings: &mut Vec<String>,
) -> f64 {
    let mut self_weight = 0.0;
    if inp.self_weight {
        let mut packs = vec![0.0; inp.bars.len()];
        for e in elements_of(inp, model) {
            let l = e.length() * 1e3;
            if let Some(c) = spaced::spaced_column(&inp.sections[inp.bars[e.bars[0]].section], l) {
                for &b in &e.bars {
                    packs[b] = spaced::pack_weight(&c, l);
                }
            }
        }
        match inp.actions.iter().position(|a| a.kind.is_permanent()) {
            Some(g) => {
                for (b, bar) in inp.bars.iter().enumerate() {
                    let w = inp.sections[bar.section].design().weight_per_m() * (1.0 + packs[b]);
                    self_weight += w * lengths[b];
                    cases[g].bar_loads.push(BarLoad {
                        bar: b,
                        q1: -w,
                        q2: -w,
                        a: 0.0,
                        b: None,
                        dir: Dir::Z,
                        projected: false,
                    });
                    drawn[g].push(DrawnLoad {
                        bar: b,
                        a: 0.0,
                        b: lengths[b],
                        q: [0.0, 0.0, -w],
                    });
                }
            }
            None => warnings.push(
                "Nu există nicio acțiune permanentă: greutatea proprie nu s-a adăugat.".into(),
            ),
        }
    }
    self_weight
}

/// Suprafețele structurii și împărțirea fiecăreia pe bare.
type Surfaces = (Vec<SurfaceInfo>, Vec<(usize, Tributary)>);

/// Încărcările suprafețelor, împărțite pe barele din planul lor.
fn add_surfaces(
    inp: &Structure3dInput,
    cases: &mut [LoadCase],
    drawn: &mut [Vec<DrawnLoad>],
    warnings: &mut Vec<String>,
) -> Result<Surfaces, Structure3dError> {
    let mut surfaces = Vec::new();
    let mut trs = Vec::new();
    for si in 0..inp.surfaces.len() {
        let (info, tr) = surface_loads(inp, si, cases, drawn)?;
        if info.lost {
            warnings.push(format!(
                "Suprafața „{}” nu are bare purtătoare în planul ei: încărcarea ei nu s-a aplicat.",
                inp.surfaces[si].name
            ));
        }
        surfaces.push(info);
        trs.push((si, tr));
    }
    if inp.surfaces.iter().any(|s| {
        s.loads
            .iter()
            .any(|l| matches!(l.load, SurfaceLoad::Snow { .. }))
    }) && inp.snow.is_none()
    {
        warnings.push(
            "Lipsesc datele de zăpadă ale proiectului: zăpada de pe suprafețe nu s-a aplicat."
                .into(),
        );
    }
    if inp.surfaces.iter().any(|s| {
        s.loads
            .iter()
            .any(|l| matches!(l.load, SurfaceLoad::Wind { .. }))
    }) && inp.wind.is_none()
    {
        warnings.push(
            "Lipsesc datele de vânt ale proiectului: vântul de pe suprafețe nu s-a aplicat.".into(),
        );
    }
    Ok((surfaces, trs))
}

/// Încărcările date direct: liniare și concentrate pe bare, forțe în noduri.
fn add_direct_loads(
    inp: &Structure3dInput,
    cases: &mut [LoadCase],
) -> Result<(), Structure3dError> {
    let na = inp.actions.len();
    for l in &inp.bar_loads {
        if l.action >= na {
            return Err(Structure3dError::BadAction {
                what: format!("o încărcare pe bara {}", l.bar + 1),
            });
        }
        cases[l.action].bar_loads.push(BarLoad {
            bar: l.bar,
            q1: l.q1,
            q2: l.q2.unwrap_or(l.q1),
            a: l.a,
            b: l.b,
            dir: l.dir,
            projected: l.projected,
        });
    }
    for l in &inp.point_loads {
        if l.action >= na {
            return Err(Structure3dError::BadAction {
                what: format!("o forță pe bara {}", l.bar + 1),
            });
        }
        cases[l.action].bar_points.push(BarPoint {
            bar: l.bar,
            f: l.f,
            at: l.at,
            dir: l.dir,
        });
    }
    for l in &inp.node_loads {
        if l.action >= na {
            return Err(Structure3dError::BadAction {
                what: format!("o forță în nodul {}", l.node + 1),
            });
        }
        cases[l.action].node_loads.push(NodeLoad {
            node: l.node,
            f: l.f,
        });
    }
    Ok(())
}
