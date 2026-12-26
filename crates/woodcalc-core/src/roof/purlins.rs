//! Penele șarpantei și ce le ține: fiecare pană primește reacțiunile căpriorilor, apoi se
//! verifică popii și contrafișele de sub ea.

use wc_actions::lookup::position_named;
use wc_actions::Action;
use wc_common::units::{in_kn, in_kn_per_m, m};
use wc_ec5::sls::DeflectionCategory;
use wc_statics::{BeamModel, LoadDirection, SupportKind};

use crate::beam_analysis::{
    analyze_beam, self_weight_of, BeamAnalysis, BeamAnalysisInput, BeamElement, ElementLoad,
    LoadSpec, SlsOptions,
};
use crate::joints::sill::check_post_on_sill;
use crate::roof::purlin_lateral::{apply_lateral, PurlinLateral};

use super::*;

/// O pană de calculat: de la ce căprior primește reacțiunile și unde stă.
struct PurlinLine<'a> {
    name: String,
    /// Căpriorul de la care vin reacțiunile.
    src: &'a BeamAnalysis,
    /// Al câtelea reazem al căpriorului este pana (0 = cosoroaba).
    idx: usize,
    /// Câte ape descarcă în pană: 1 la pana intermediară, 2 la pana de coamă.
    count: f64,
    /// Poziția în deschidere, de la cosoroabă [m].
    x: f64,
    /// Înălțimea popului, dacă e dată de utilizator [m].
    post_h: Option<f64>,
}

/// Ce au în comun toate penele unei șarpante.
struct PurlinCtx<'a> {
    inp: &'a PurlinRoofInput,
    layout: &'a RoofLayout,
    /// Reazemele penei: (poziția în lungul ei, pop sau vârf de contrafișă).
    sup: &'a [(f64, PurlinSupport)],
    purlin_model: &'a BeamModel,
    purlin_idx: Option<usize>,
    ridge_idx: Option<usize>,
    /// Acțiunile căpriorului, în ordinea reacțiunilor lui.
    ra: &'a [Action],
}

/// Calculează toate penele (cu popii și contrafișele lor) și întoarce și așezarea în plan.
pub(super) fn analyze_purlins(
    inp: &PurlinRoofInput,
    rafter: &BeamAnalysis,
    rafter_right: Option<&BeamAnalysis>,
    purlin_idx: Option<usize>,
    ridge_idx: Option<usize>,
) -> Result<(RoofLayout, Vec<PurlinResult>), RoofError> {
    let g = &inp.geometry;
    if g.brace_offset.is_some_and(|b| b <= 0.0) {
        return Err(geo_err(
            "vârful contrafișei trebuie să fie la o distanță pozitivă de pop",
        ));
    }
    let layout = roof_layout(g)?;
    let sup = purlin_supports(&layout)?;
    let purlin_model = purlin_beam(&layout, &sup);
    let lines = purlin_lines(g, rafter, rafter_right, purlin_idx, ridge_idx);
    if g.ridge_post_on_collar && (g.purlin_x.is_none() || !g.ridge_purlin) {
        return Err(geo_err(
            "popul de coamă pe clești cere pană intermediară și pană de coamă",
        ));
    }
    let cx = PurlinCtx {
        inp,
        layout: &layout,
        sup: &sup,
        purlin_model: &purlin_model,
        purlin_idx,
        ridge_idx,
        ra: &rafter.actions,
    };
    let purlins = lines
        .into_iter()
        .map(|line| analyze_purlin(&cx, line))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((layout, purlins))
}

/// Schema statică a penei: grindă continuă pe popi și pe vârfurile contrafișelor.
fn purlin_beam(layout: &RoofLayout, sup: &[(f64, PurlinSupport)]) -> BeamModel {
    let sx: Vec<f64> = sup.iter().map(|s| s.0).collect();
    let spans: Vec<_> = sx.windows(2).map(|w| m(w[1] - w[0])).collect();
    let mut supports = vec![SupportKind::Pinned];
    supports.extend(std::iter::repeat_n(SupportKind::Roller, sx.len() - 1));
    let x0 = sx[0];
    let x_end = sx[sx.len() - 1];
    BeamModel {
        spans,
        supports,
        cantilever_left: (x0 > 1e-9).then(|| m(x0)),
        cantilever_right: (layout.purlin_length - x_end > 1e-9)
            .then(|| m(layout.purlin_length - x_end)),
        slope_deg: 0.0,
        hinges: vec![],
    }
}

/// Penele șarpantei, în ordinea din rezultat: intermediare (stânga, dreapta), apoi de coamă.
fn purlin_lines<'a>(
    g: &RoofGeometry,
    rafter: &'a BeamAnalysis,
    rafter_right: Option<&'a BeamAnalysis>,
    purlin_idx: Option<usize>,
    ridge_idx: Option<usize>,
) -> Vec<PurlinLine<'a>> {
    let mut lines = Vec::new();
    if let (Some(idx), Some(x)) = (purlin_idx, g.purlin_x) {
        let mut intermediate = |name: &str, src| {
            lines.push(PurlinLine {
                name: name.into(),
                src,
                idx,
                count: 1.0,
                x,
                post_h: g.post_height_purlin,
            })
        };
        match rafter_right {
            Some(right) => {
                intermediate("Pană intermediară stânga", rafter);
                intermediate("Pană intermediară dreapta", right);
            }
            None => intermediate("Pană intermediară", rafter),
        }
    }
    if let Some(idx) = ridge_idx {
        lines.push(PurlinLine {
            name: "Pană de coamă".into(),
            src: rafter,
            idx,
            count: 2.0,
            x: g.half(),
            post_h: g.post_height_ridge,
        });
    }
    lines
}

/// Reacțiunea verticală a căpriorului pe reazemul `idx`, pe fiecare acțiune [kN]
/// (0 = cosoroaba, apoi penele, în ordinea din `rafter_model`).
fn support_of(src: &BeamAnalysis, idx: usize) -> Vec<f64> {
    src.action_reactions
        .iter()
        .map(|r| in_kn(r[idx].fz))
        .collect()
}

/// O pană: încărcările din căpriori, calculul grinzii, apoi popii și contrafișele ei.
fn analyze_purlin(cx: &PurlinCtx, line: PurlinLine) -> Result<PurlinResult, RoofError> {
    let PurlinCtx {
        inp,
        layout,
        purlin_model,
        ra,
        ..
    } = *cx;
    let PurlinLine {
        name,
        src,
        idx,
        count,
        x,
        post_h,
    } = line;
    // fiecare căprior descarcă în pană, pe fiecare acțiune: R_căprior · nr. căpriori (1 sau 2 ape)
    let r = support_of(src, idx);
    let loads: Vec<ElementLoad> = r
        .iter()
        .enumerate()
        .filter(|(_, v)| v.abs() > 1e-12)
        .flat_map(|(a, v)| {
            layout.rafters.iter().map(move |&xr| ElementLoad {
                action: a,
                load: LoadSpec::Point {
                    value: v * count,
                    x: xr,
                    direction: LoadDirection::GravityLength,
                },
            })
        })
        .collect();
    let el = BeamElement {
        wall_wind: None,
        snow_drift: None,
        // pana are și fața de sus liberă între căpriori
        fire: crate::roof::fire_all_around(inp),
        name: format!("{} · {}", inp.name, name.to_lowercase()),
        member: inp.members.purlin.clone(),
        beam: purlin_model.clone(),
        tributary_width: None,
        self_weight: true,
        auto_snow: false,
        auto_wind: None,
        auto_seismic: false,
        loads,
        sls: SlsOptions {
            category: DeflectionCategory::RaftersAndPurlins,
            provisional: false,
            precamber: m(0.0),
        },
        panel: None,
        deck: None,
    };
    let mut analysis = analyze_beam(&BeamAnalysisInput {
        element: el,
        actions: ra.to_vec(),
        snow: None,
        wind: None,
        seismic: None,
    })?;
    let lateral = purlin_lateral(cx, &mut analysis, src, idx, count);
    let (posts, braces) = posts_and_braces(cx, &analysis, &name, idx, x, post_h);
    Ok(PurlinResult {
        name,
        analysis,
        x,
        rafters: count,
        posts,
        braces,
        lateral,
    })
}

/// Căpriorii fixați pe pana intermediară îi dau și forță orizontală: pana se verifică la
/// încovoiere pe ambele direcții.
fn purlin_lateral(
    cx: &PurlinCtx,
    analysis: &mut BeamAnalysis,
    src: &BeamAnalysis,
    idx: usize,
    count: f64,
) -> Option<PurlinLateral> {
    let PurlinCtx { inp, layout, .. } = *cx;
    let g = &inp.geometry;
    if !(g.rafters_fixed_on_purlins && Some(idx) == cx.purlin_idx) {
        return None;
    }
    let h: Vec<f64> = analysis
        .actions
        .iter()
        .map(|a| {
            position_named(&src.actions, &a.name)
                .map(|k| in_kn(src.action_reactions[k][idx].fx) * count)
                .unwrap_or(0.0)
        })
        .collect();
    let posts_x: Vec<f64> = layout.posts.iter().map(|p| p.x).collect();
    apply_lateral(
        analysis,
        &inp.members.purlin,
        layout.purlin_length,
        &posts_x,
        &layout.rafters,
        h,
    )
}

/// Popii și contrafișele unei pene, ca bare axiale (popii pot avea și verificarea tălpii).
fn posts_and_braces(
    cx: &PurlinCtx,
    analysis: &BeamAnalysis,
    name: &str,
    idx: usize,
    x: f64,
    post_h: Option<f64>,
) -> (Vec<AxialMember>, Vec<AxialMember>) {
    let PurlinCtx {
        inp,
        layout,
        sup,
        ridge_idx,
        ..
    } = *cx;
    let g = &inp.geometry;
    let pa = &analysis.actions;
    let on_collar = g.ridge_post_on_collar && Some(idx) == ridge_idx;
    let height = if on_collar {
        // de la clește (la cota penei intermediare) până sub pana de coamă
        g.rise_at(x) - g.rise_at(g.purlin_x.unwrap_or(0.0)) - ridge_collar_offset(inp).max(0.02)
    } else {
        post_h.unwrap_or_else(|| g.rise_at(x))
    }
    .max(0.1);
    let beta = g.brace_angle_deg.to_radians();
    let brace_len = g.brace_offset.map(|b| b / beta.cos());
    let mut posts = Vec::new();
    let mut braces = Vec::new();
    let post_sw = in_kn_per_m(self_weight_of(&inp.members.post)) * height;
    let perm = first_permanent(pa);
    let react = |k: usize| -> Vec<f64> {
        analysis
            .action_reactions
            .iter()
            .map(|rr| in_kn(rr[k].fz))
            .collect()
    };
    for (pi, post) in layout.posts.iter().enumerate() {
        // reacțiunea penei pe pop + componentele verticale ale contrafișelor lui
        let mut n = vec![0.0; pa.len()];
        for (k, s) in sup.iter().enumerate() {
            let mine = match s.1 {
                PurlinSupport::Post(i) => i == pi,
                PurlinSupport::Brace { post } => post == pi,
            };
            if mine {
                for (a, r) in react(k).into_iter().enumerate() {
                    n[a] -= r;
                }
            }
        }
        if let Some(p) = perm {
            n[p] -= post_sw;
        }
        let mut am = axial_member(
            format!("Pop {} ({})", pi + 1, name.to_lowercase()),
            &inp.members.post,
            height,
            pa,
            n,
            crate::roof::fire_all_around(inp),
        );
        am.x = post.x;
        if g.post_sills && !on_collar {
            let at_end = post.x <= 1e-6 || post.x >= layout.purlin_length - 1e-6;
            am.sill = Some(check_post_on_sill(
                &inp.members.sill,
                inp.members.post.section,
                pa,
                &am.n_per_action,
                at_end,
            ));
        }
        posts.push(am);
    }
    if let Some(bl) = brace_len {
        for (k, s) in sup.iter().enumerate() {
            if let PurlinSupport::Brace { post } = s.1 {
                let n: Vec<f64> = react(k).into_iter().map(|r| -r / beta.sin()).collect();
                let side = if s.0 < layout.posts[post].x {
                    "stânga"
                } else {
                    "dreapta"
                };
                let mut am = axial_member(
                    format!(
                        "Contrafișă pop {} {} ({})",
                        post + 1,
                        side,
                        name.to_lowercase()
                    ),
                    &inp.members.brace,
                    bl,
                    pa,
                    n,
                    crate::roof::fire_all_around(inp),
                );
                am.x = s.0;
                am.post = Some(post);
                braces.push(am);
            }
        }
    }
    (posts, braces)
}
