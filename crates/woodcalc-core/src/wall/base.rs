//! Reacțiunile la baza peretelui, pentru proiectarea fundației (în altă aplicație).
//!
//! Tot ce coboară prin perete ajunge pe fundație: încărcările de pe talpa superioară, planșeul
//! prins la fața peretelui, greutatea proprie, forțele concentrate din reazemele grinzilor,
//! forța orizontală din planul peretelui (cu momentul de răsturnare și perechile de forțe de la
//! ancoraje) și reacțiunea din vântul perpendicular pe perete. Valorile sunt caracteristice, pe
//! acțiuni, plus înfășurătorile pe tipuri de grupări (CR 0).

use serde::{Deserialize, Serialize};
use wc_actions::combinations::{self, CombinationKind};
use wc_actions::{Action, Combination};

use crate::wall::{RackingSegment, WallActionLoad, WallInput};

/// Reacțiunea la bază pe o acțiune (caracteristică).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BaseActionReaction {
    pub action: usize,
    /// Încărcarea verticală uniformă pe lungimea peretelui [kN/m, pozitiv în jos]
    pub n: f64,
    /// Ca `n`, cu ridicarea din vântul pe acoperiș (diferă doar la acțiunile de vânt) [kN/m]
    pub n_uplift: f64,
    /// Forța orizontală în planul peretelui, la nivelul tălpii inferioare [kN]
    pub v: f64,
    /// Momentul de răsturnare în planul peretelui, la nivelul tălpii inferioare [kNm]
    pub m: f64,
    /// Forța orizontală perpendiculară pe perete, din vântul pe perete [kN/m, pozitiv = presiune]
    pub w: f64,
}

/// O forță concentrată care coboară prin montanți până la fundație.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BasePointLoad {
    pub name: String,
    /// Poziția de la capătul din stânga al peretelui [m]
    pub x: f64,
    /// Forța pe acțiuni [kN, pozitiv în jos]
    pub values: Vec<f64>,
}

/// Perechea de forțe verticale de la capetele unui panou care preia forța orizontală
/// (răsturnarea): întindere la un capăt, compresiune la celălalt, după sensul forței.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BaseAnchorPair {
    pub label: String,
    /// Capetele panoului [m]; `None` când poziția panoului nu e cunoscută
    pub x1: Option<f64>,
    pub x2: Option<f64>,
    /// Câte panouri identice au această pereche
    pub count: usize,
    /// ±T pe acțiuni [kN]: valoarea de la un capăt (cu semn schimbat la celălalt)
    pub t: Vec<f64>,
    /// Forța orizontală preluată de panou, pe acțiuni [kN]
    pub v: Vec<f64>,
}

/// Un rând de înfășurătoare: gruparea care dă extremul și eforturile ei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BaseEnvelopeRow {
    /// „SLU fundamentală”, „SLU seismică”, „SLS caracteristică”, „SLS cvasipermanentă”
    pub group: String,
    /// „N max”, „N min”, „V max”
    pub extreme: String,
    pub combination: String,
    /// [kN/m]
    pub n: f64,
    /// [kN]
    pub v: f64,
    /// [kNm]
    pub m: f64,
    /// [kN/m]
    pub w: f64,
    /// Forțele concentrate în aceeași grupare [kN], în ordinea din `points`
    pub points: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct WallBaseReactions {
    pub length: f64,
    pub height: f64,
    pub actions: Vec<BaseActionReaction>,
    pub points: Vec<BasePointLoad>,
    pub anchors: Vec<BaseAnchorPair>,
    pub envelopes: Vec<BaseEnvelopeRow>,
    pub notes: Vec<String>,
}

/// Cum preia peretele forța orizontală (pentru perechile de la ancoraje).
pub(crate) enum BaseRacking<'a> {
    None,
    Diaphragm(&'a [RackingSegment]),
    Bracing {
        panels: usize,
        width: f64,
        whole: bool,
    },
}

pub(crate) struct BaseCtx<'a> {
    pub inp: &'a WallInput,
    pub actions: &'a [Action],
    pub loads: &'a [WallActionLoad],
    pub g_idx: usize,
    /// Greutatea proprie a peretelui [kN/m de lungime]
    pub g_self: f64,
    pub point_values: &'a [Vec<f64>],
    pub racking: BaseRacking<'a>,
}

fn group_name(k: CombinationKind) -> &'static str {
    match k {
        CombinationKind::UlsFundamental => "SLU fundamentală",
        CombinationKind::UlsSeismic => "SLU seismică",
        CombinationKind::Fire => "incendiu",
        CombinationKind::SlsCharacteristic => "SLS caracteristică",
        CombinationKind::SlsFrequent => "SLS frecventă",
        CombinationKind::SlsQuasiPermanent => "SLS cvasipermanentă",
    }
}

pub(crate) fn base_reactions(c: &BaseCtx) -> WallBaseReactions {
    let inp = c.inp;
    let h = inp.height;
    let na = c.actions.len();
    let actions: Vec<BaseActionReaction> = (0..na)
        .map(|a| {
            let l = &c.loads[a];
            let g = if a == c.g_idx { c.g_self } else { 0.0 };
            let hor = l.h.abs() + l.h_ot.abs();
            BaseActionReaction {
                action: a,
                n: l.q_top + l.q_face + g,
                n_uplift: l.q_top_uplift + l.q_face + g,
                v: l.h,
                m: hor * h * l.h.signum(),
                // montantul articulat la capete: jumătate din vânt la talpa inferioară
                w: l.w * h / 2.0,
            }
        })
        .collect();
    let points: Vec<BasePointLoad> = inp
        .point_loads
        .iter()
        .zip(c.point_values)
        .map(|(p, v)| BasePointLoad {
            name: p.name.clone(),
            x: p.x,
            values: v.clone(),
        })
        .collect();

    // perechile de la capetele panourilor care preiau forța orizontală
    let hor: Vec<f64> = c
        .loads
        .iter()
        .map(|l| (l.h.abs() + l.h_ot.abs()) * h)
        .collect();
    let v_abs: Vec<f64> = c.loads.iter().map(|l| l.h.abs()).collect();
    let mut anchors = Vec::new();
    let has_h = v_abs.iter().any(|v| *v > 1e-9);
    match (&c.racking, has_h) {
        (BaseRacking::Diaphragm(segs), true) => {
            for (k, g) in segs.iter().enumerate() {
                let b = (g.x2 - g.x1).max(1e-6);
                if g.share <= 1e-9 {
                    continue;
                }
                anchors.push(BaseAnchorPair {
                    label: format!("Panoul {} ({:.2}–{:.2} m)", k + 1, g.x1, g.x2),
                    x1: Some(g.x1),
                    x2: Some(g.x2),
                    count: 1,
                    t: hor.iter().map(|m| m * g.share / b).collect(),
                    v: v_abs.iter().map(|v| v * g.share).collect(),
                });
            }
        }
        (
            BaseRacking::Bracing {
                panels,
                width,
                whole,
            },
            true,
        ) => {
            let n = (*panels).max(1);
            if *whole {
                anchors.push(BaseAnchorPair {
                    label: "Capetele peretelui (module legate)".into(),
                    x1: Some(0.0),
                    x2: Some(inp.length),
                    count: 1,
                    t: hor.iter().map(|m| m / inp.length).collect(),
                    v: v_abs.clone(),
                });
            } else {
                anchors.push(BaseAnchorPair {
                    label: format!("Fiecare panou contravântuit (b = {width:.2} m)"),
                    x1: None,
                    x2: None,
                    count: n,
                    t: hor.iter().map(|m| m / (width * n as f64)).collect(),
                    v: v_abs.iter().map(|v| v / n as f64).collect(),
                });
            }
        }
        _ => {}
    }

    // înfășurătorile pe tipuri de grupări
    let mut combos: Vec<Combination> = combinations::uls(c.actions);
    // CR 0 nu scrie gruparea fără variabile cu γG,inf (nu dimensionează nimic la elemente), dar
    // la fundație ea dă compresiunea minimă (ridicare, lunecare)
    combos.push(Combination {
        name: c
            .actions
            .iter()
            .filter(|a| a.kind.is_permanent())
            .map(|a| format!("1·{}", a.name))
            .collect::<Vec<_>>()
            .join(" + "),
        kind: CombinationKind::UlsFundamental,
        factors: c
            .actions
            .iter()
            .map(|a| if a.kind.is_permanent() { 1.0 } else { 0.0 })
            .collect(),
        leading: None,
        duration: wc_common::LoadDuration::Permanent,
    });
    combos.extend(combinations::sls(
        c.actions,
        CombinationKind::SlsCharacteristic,
    ));
    combos.extend(combinations::sls(
        c.actions,
        CombinationKind::SlsQuasiPermanent,
    ));
    let mut envelopes = Vec::new();
    for kind in [
        CombinationKind::UlsFundamental,
        CombinationKind::UlsSeismic,
        CombinationKind::SlsCharacteristic,
        CombinationKind::SlsQuasiPermanent,
    ] {
        let of_kind: Vec<&Combination> = combos.iter().filter(|x| x.kind == kind).collect();
        if of_kind.is_empty() {
            continue;
        }
        let row = |cb: &Combination, extreme: &str, uplift: bool| {
            let f = &cb.factors;
            let sum = |g: &dyn Fn(&BaseActionReaction) -> f64| -> f64 {
                actions.iter().zip(f).map(|(r, k)| k * g(r)).sum()
            };
            BaseEnvelopeRow {
                group: group_name(kind).into(),
                extreme: extreme.into(),
                combination: cb.name.clone(),
                n: sum(&|r| if uplift { r.n_uplift } else { r.n }),
                v: sum(&|r| r.v.abs()),
                m: sum(&|r| r.m.abs()),
                w: sum(&|r| r.w),
                points: points
                    .iter()
                    .map(|p| p.values.iter().zip(f).map(|(v, k)| v * k).sum())
                    .collect(),
            }
        };
        let pick = |extreme: &str, uplift: bool, key: &dyn Fn(&BaseEnvelopeRow) -> f64| {
            of_kind
                .iter()
                .map(|cb| row(cb, extreme, uplift))
                .max_by(|a, b| key(a).total_cmp(&key(b)))
        };
        if let Some(r) = pick("N max", false, &|r| r.n) {
            envelopes.push(r);
        }
        if let Some(r) = pick("N min", true, &|r| -r.n) {
            envelopes.push(r);
        }
        if has_h {
            if let Some(r) = pick("V max", true, &|r| r.v) {
                envelopes.push(r);
            }
        }
    }

    let mut notes = vec![
        "Valori la nivelul tălpii inferioare, fără greutatea fundației. Încărcarea verticală e \
         uniformizată pe lungime (golurile o duc la montanții de lângă ele, dar pentru o \
         fundație continuă diferența e mică); forțele concentrate din grinzi sunt separat."
            .into(),
    ];
    if has_h {
        notes.push(
            "Forța orizontală din plan poate lucra în ambele sensuri: la ancoraje, ±T înseamnă \
             întindere la un capăt al panoului și compresiune la celălalt. În înfășurători V și M \
             sunt în valoare absolută."
                .into(),
        );
    }
    if actions.iter().any(|r| r.w.abs() > 1e-9) {
        notes.push(
            "w = jumătate din vântul pe perete (montant articulat la capete), perpendicular pe \
             perete; cealaltă jumătate merge la planșeu / centură."
                .into(),
        );
    }
    if actions.iter().any(|r| (r.n - r.n_uplift).abs() > 1e-9) {
        notes.push(
            "La vânt, N ↑ e cazul cu ridicarea acoperișului; N min din înfășurători folosește \
             acest caz."
                .into(),
        );
    }
    WallBaseReactions {
        length: inp.length,
        height: h,
        actions,
        points,
        anchors,
        envelopes,
        notes,
    }
}
