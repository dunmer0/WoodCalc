//! Plăci OSB / placaj pe suprafețele structurii 3D, care o contravântuiesc.
//!
//! - în calculul static placa e un câmp de forfecare (`wc_frame3d::ShearPanel`), legat în nodurile
//!   conturului: barele de pe margini duc compresiunile și întinderile;
//! - rigiditatea: placa (G·t) în serie cu lunecarea tijelor de pe conturul fiecărei foi b × h,
//!   din energia de deformație: 1/(Gt)ef = 1/(G·t) + 2·(b + h)·s/(K·b·h), K = Kser la SLS și
//!   2/3·Kser la SLU (EC5 7.1, 2.2.2), înmulțită cu numărul de fețe;
//! - verificările, pentru fluxul de forfecare v [kN/m] din combinații: tijele de pe margini,
//!   v ≤ 1,2·Ff,Rd/s (EC5 9.2.3.1(3), 9.2.4.2(5)), la pereți redus cu ci = b/(h/2) (9.2.4.2(3));
//!   placa, v/t ≤ kmod·fv,k/γM; voalarea, bnet/t ≤ 100 (9.2.3.2(5), 9.2.4.2(11)); distanța dintre
//!   tije ≤ 150 mm la cuie și 200 mm la șuruburi (10.8).
//!
//! Foile se consideră prinse pe tot conturul lor. O suprafață verticală cu goluri nu
//! contravântuiește: peretele se împarte în suprafețe pline, câte una între goluri. La acoperiș
//! golurile micșorează lățimea care lucrează.

use crate::structure3d::{bars_in_surface, plane_of, Structure3dInput};
use serde::{Deserialize, Serialize};
use wc_actions::Combination;
use wc_common::geom::{dot3, norm3, scale3, sub3, V3};
use wc_common::{v, CheckResult, LoadDuration, ServiceClass};
use wc_connections::fastener::FastenerKind;
use wc_connections::panel::{
    panel_fastener_capacity, panel_fastener_design, panel_fastener_rules, PanelKind, Sheathing,
};
use wc_connections::slip::{k_ser, k_u};
use wc_frame3d::ShearPanel;
use wc_materials::panels::{osb3, GAMMA_M_OSB};

/// Placa care contravântuiește o suprafață.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PanelBracing {
    pub panel: Sheathing,
    /// Fețe placate: 1 sau 2
    #[serde(default = "wc_common::defaults::one_usize")]
    pub sides: usize,
    /// Distanța dintre tije pe marginile foilor [mm]
    pub spacing: f64,
    /// Dimensiunile unei foi [m]
    pub sheet_b: f64,
    pub sheet_h: f64,
    /// Distanța dintre barele de care e prinsă foaia (interaxul căpriorilor / montanților) [m]
    pub rib_spacing: f64,
}

/// Rezultatul unei suprafețe placate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelResult {
    pub surface: usize,
    /// De ce nu contravântuiește (atunci restul e zero)
    pub idle: Option<String>,
    /// Rigiditatea la forfecare de serviciu (Gt)ef [kN/m]
    pub gt: f64,
    /// Fluxul de forfecare de calcul maxim și capacitatea tijelor [kN/m]
    pub v_ed: f64,
    pub v_rd: f64,
    pub combo: usize,
    /// Fluxul pe acțiuni [kN/m]
    pub per_action: Vec<f64>,
    pub checks: Vec<CheckResult>,
    pub utilization: f64,
}

/// O suprafață placată, pregătită pentru calcul.
#[derive(Debug, Clone)]
pub(crate) struct Prepared {
    pub surface: usize,
    pub idle: Option<String>,
    pub shear: ShearPanel,
    /// (Gt)ef la SLU
    gt_u: f64,
    /// partea din lățime care lucrează (goluri)
    net: f64,
    /// ci la pereți
    c: f64,
    timber: wc_materials::StrengthClass,
    sc: ServiceClass,
}

/// G mediu [N/mm²]: OSB/3 din SR EN 12369-1; placaj de rășinoase, valoare mică orientativă.
fn g_mean(k: PanelKind) -> f64 {
    match k {
        PanelKind::Osb3 => 1080.0,
        PanelKind::Plywood => 350.0,
    }
}

/// fv,k pe grosime [N/mm²] (placaj: valoare mică orientativă, rășinoase)
fn f_v_k(p: &Sheathing) -> f64 {
    match p.kind {
        PanelKind::Osb3 => osb3(p.t).f_v_k,
        PanelKind::Plywood => 3.5,
    }
}

/// Lungimea acoperită de intervale
fn covered(mut iv: Vec<(f64, f64)>) -> f64 {
    iv.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut sum, mut end) = (0.0, f64::MIN);
    for (a, b) in iv {
        if b > end {
            sum += b - a.max(end);
            end = b;
        }
    }
    sum
}

pub(crate) fn prepare(inp: &Structure3dInput) -> Vec<Prepared> {
    let mut out = Vec::new();
    for (si, s) in inp.surfaces.iter().enumerate() {
        let Some(br) = &s.bracing else { continue };
        // suprafețele greșite dau eroare la împărțirea încărcărilor
        if s.nodes.len() < 3 || s.nodes.iter().any(|&n| n >= inp.nodes.len()) {
            continue;
        }
        let pts: Vec<V3> = s.nodes.iter().map(|&n| inp.nodes[n].v()).collect();
        let Some((pl, area)) = plane_of(&pts) else {
            continue;
        };
        let (mut u, mut w) = (pl.u, pl.v);
        if pl.n[2].abs() > 0.9999 {
            // la orizontală, axele după latura cea mai lungă
            let side = |k: usize| sub3(pts[(k + 1) % pts.len()], pts[k]);
            let k = (0..pts.len())
                .max_by(|&a, &b| norm3(side(a)).total_cmp(&norm3(side(b))))
                .unwrap_or(0);
            u = scale3(side(k), 1.0 / norm3(side(k)).max(1e-9));
            w = wc_common::geom::cross3(pl.n, u);
        }
        let extent = |d: V3| {
            let t = pts.iter().map(|&p| dot3(p, d));
            t.clone().fold(f64::MIN, f64::max) - t.fold(f64::MAX, f64::min)
        };
        let (wide, high) = (extent(u), extent(w));
        let wall = pl.n[2].abs() < 0.17;
        let b = br.sheet_b.max(0.05).min(wide);
        let h = br.sheet_h.max(0.05).min(high);
        let poly: Vec<[f64; 2]> = pts.iter().map(|&p| pl.to2(p)).collect();
        let sect = bars_in_surface(inp, &pl, &poly)
            .first()
            .map_or(0, |&k| inp.bars[k].section);
        let (timber, sc) = inp
            .sections
            .get(sect)
            .map_or((wc_materials::StrengthClass::C24, ServiceClass::SC2), |g| {
                (g.member.material, g.member.service_class)
            });
        let net = if s.openings.is_empty() {
            1.0
        } else {
            let x = covered(
                s.openings
                    .iter()
                    .map(|o| (o.rect.x, o.rect.x + o.rect.w))
                    .collect(),
            );
            let y = covered(
                s.openings
                    .iter()
                    .map(|o| (o.rect.y, o.rect.y + o.rect.h))
                    .collect(),
            );
            (1.0 - x / wide).min(1.0 - y / high).max(0.0)
        };
        let idle = if wall && !s.openings.is_empty() {
            Some(
                "are goluri: împarte peretele în suprafețe pline, câte una între goluri"
                    .to_string(),
            )
        } else if wall && b < high / 4.0 - 1e-9 {
            Some("foile sunt mai înguste decât h/4 (EC5 9.2.4.2(2))".to_string())
        } else if net < 0.3 {
            Some("golurile lasă prea puțină placă".to_string())
        } else if br.panel.kind.k_mod(sc, LoadDuration::ShortTerm).is_none() {
            Some("OSB/3 nu se poate folosi în clasa de exploatare 3 (EC5 Tabel 3.1)".to_string())
        } else {
            None
        };
        let rho = wc_common::units::in_kg_m3(timber.props().rho_mean);
        // ρm al lemnului și pentru placă, ca la planșeele compuse
        let ks = k_ser(&br.panel.fastener, rho, Some(rho));
        let gt = |k: f64| {
            let sheet = 1.0 / (g_mean(br.panel.kind) * br.panel.t);
            let slip = 2.0 * (b + h) * br.spacing / (k * b * h * 1e3);
            // N/mm = kN/m
            br.sides.clamp(1, 2) as f64 * net / (sheet + slip)
        };
        out.push(Prepared {
            surface: si,
            idle,
            shear: ShearPanel {
                nodes: s.nodes.clone(),
                u,
                v: w,
                area,
                gt: gt(ks),
            },
            gt_u: gt(k_u(ks)),
            net,
            c: if wall {
                (b / (high / 2.0)).min(1.0)
            } else {
                1.0
            },
            timber,
            sc,
        });
    }
    out
}

/// Plăcile pentru modelul static; `uls` = cu lunecarea Ku.
pub(crate) fn shear_panels(p: &[Prepared], uls: bool) -> Vec<ShearPanel> {
    p.iter()
        .filter(|x| x.idle.is_none())
        .map(|x| ShearPanel {
            gt: if uls { x.gt_u } else { x.shear.gt },
            ..x.shear.clone()
        })
        .collect()
}

/// Barele ținute de placă pe direcția lui b (axa y locală e în planul plăcii).
pub(crate) fn held_bars(inp: &Structure3dInput, p: &[Prepared]) -> Vec<bool> {
    let mut held = vec![false; inp.bars.len()];
    for x in p.iter().filter(|x| x.idle.is_none()) {
        let pts: Vec<V3> = x.shear.nodes.iter().map(|&n| inp.nodes[n].v()).collect();
        let Some((pl, _)) = plane_of(&pts) else {
            continue;
        };
        let poly: Vec<[f64; 2]> = pts.iter().map(|&q| pl.to2(q)).collect();
        for k in bars_in_surface(inp, &pl, &poly) {
            let b = &inp.bars[k];
            let ax = wc_frame3d::axes(inp.nodes[b.i].v(), inp.nodes[b.j].v(), b.roll_deg);
            if dot3(ax[1], pl.n).abs() < 0.1 {
                held[k] = true;
            }
        }
    }
    held
}

/// Verificările. `flow(placă activă, combinație)` = fluxul de calcul [kN/m].
pub(crate) fn check(
    inp: &Structure3dInput,
    prepared: &[Prepared],
    combos: &[Combination],
    flow: impl Fn(usize, usize) -> f64,
    per_action: impl Fn(usize) -> Vec<f64>,
) -> Vec<PanelResult> {
    let mut active = 0;
    prepared
        .iter()
        .map(|p| {
            let mut r = PanelResult {
                surface: p.surface,
                idle: p.idle.clone(),
                gt: 0.0,
                v_ed: 0.0,
                v_rd: 0.0,
                combo: 0,
                per_action: Vec::new(),
                checks: Vec::new(),
                utilization: 0.0,
            };
            let Some(br) = inp.surfaces[p.surface].bracing.filter(|_| p.idle.is_none()) else {
                return r;
            };
            let q = active;
            active += 1;
            r.gt = p.shear.gt;
            r.per_action = per_action(q);
            let sides = br.sides.clamp(1, 2) as f64;
            let cap = panel_fastener_capacity(&br.panel, p.timber);
            let rd = |d: LoadDuration| {
                let ff = panel_fastener_design(&cap, br.panel.kind, p.sc, d).unwrap_or(0.0);
                // N/mm = kN/m
                1.2 * ff / br.spacing.max(1.0) * p.c * sides
            };
            let mut best = -1.0;
            for (ci, c) in combos.iter().enumerate() {
                let ed = flow(q, ci).abs() / p.net;
                let u = ed / rd(c.duration).max(1e-9);
                if u > best {
                    best = u;
                    (r.v_ed, r.v_rd, r.combo) = (ed, rd(c.duration), ci);
                }
            }
            r.checks.push(CheckResult {
                reference: "EC5 9.2.4.2".into(),
                title: "Tijele de pe marginile foilor".into(),
                utilization: best.max(0.0),
                values: vec![
                    v("vEd", r.v_ed, "kN/m"),
                    v("vRd", r.v_rd, "kN/m"),
                    v("Fv,Rk", cap.f_v_rk / 1000.0, "kN"),
                    v("ci", p.c, ""),
                ],
            });
            // forfecarea plăcii, cu aceeași regulă pe combinații
            let f_rd = |d: LoadDuration| {
                br.panel.kind.k_mod(p.sc, d).unwrap_or(0.0) * f_v_k(&br.panel) / GAMMA_M_OSB
            };
            let (tau, frd) = combos
                .iter()
                .enumerate()
                .map(|(ci, c)| {
                    (
                        flow(q, ci).abs() / p.net / (sides * br.panel.t),
                        f_rd(c.duration),
                    )
                })
                .max_by(|a, b| (a.0 / a.1.max(1e-9)).total_cmp(&(b.0 / b.1.max(1e-9))))
                .unwrap_or((0.0, 1.0));
            r.checks.push(CheckResult {
                reference: "EC5 6.1.7".into(),
                title: "Forfecarea plăcii în planul ei".into(),
                utilization: tau / frd.max(1e-9),
                values: vec![v("τ", tau, "N/mm²"), v("fv,d", frd, "N/mm²")],
            });
            r.checks.push(CheckResult {
                reference: "EC5 9.2.4.2(11)".into(),
                title: "Voalarea plăcii".into(),
                utilization: br.rib_spacing * 1e3 / br.panel.t.max(0.1) / 100.0,
                values: vec![
                    v("b/t", br.rib_spacing * 1e3 / br.panel.t.max(0.1), ""),
                    v("max", 100.0, ""),
                ],
            });
            let s_max = if br.panel.fastener.kind == FastenerKind::Screw {
                200.0
            } else {
                150.0
            };
            r.checks.push(CheckResult {
                reference: "EC5 10.8".into(),
                title: "Distanța dintre tije pe margini".into(),
                utilization: br.spacing / s_max,
                values: vec![v("s", br.spacing, "mm"), v("s,max", s_max, "mm")],
            });
            r.checks.extend(panel_fastener_rules(&br.panel, &cap));
            // regulile constructive (voalare, distanțe, pătrundere) contează doar când nu sunt respectate
            r.utilization = r
                .checks
                .iter()
                .enumerate()
                .filter(|(k, c)| *k < 2 || c.utilization > 1.0 + 1e-9)
                .map(|(_, c)| c.utilization)
                .fold(0.0, f64::max);
            r
        })
        .collect()
}
