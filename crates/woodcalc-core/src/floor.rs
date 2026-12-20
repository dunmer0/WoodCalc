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

use serde::{Deserialize, Serialize};
use wc_actions::Action;
use wc_common::units::{in_kn, in_m, m};
use wc_common::{v, CheckResult};
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::MemberDesign;
use wc_materials::RectSection;
use wc_statics::{BeamModel, LoadDirection, SupportKind};

use crate::beam_analysis::{
    analyze_beam, AnalysisError, BeamAnalysis, BeamAnalysisInput, BeamElement, ElementLoad,
    LoadSpec, SlsOptions,
};

const GRAVITY: f64 = 9.81;

/// Alcătuirea planșeului.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FloorKind {
    /// Dulapi simpli, câte unul la fiecare interax
    Joists,
    /// Panou cu cadru dublu: `joist` = o piesă a feței de jos, `top` = o piesă a feței de sus,
    /// `per_face` piese pe fiecare față la îmbinarea modulelor
    Panel {
        top: MemberDesign,
        #[serde(default = "two")]
        per_face: usize,
        /// Fețele lucrează împreună ca grindă Vierendeel pe grosime (traversele = montanți);
        /// `None` = fețe fără conlucrare, încărcarea împărțită după EI
        #[serde(default)]
        girder: Option<Box<crate::panel::PanelGirder>>,
    },
}

fn two() -> usize {
    2
}

/// O încărcare pe suprafață [kN/m²] pe o acțiune.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FloorLoad {
    pub action: usize,
    pub value: f64,
}

/// Modurile unei plăci ortotrope dreptunghiulare simplu rezemate pe contur (Navier).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlateModes {
    pub f11: f64,
    /// Numărul modurilor cu f_mn < f_lim
    pub n40: usize,
}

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

/// Datele pentru verificarea la vibrații (EC5 7.3.3).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FloorVibration {
    /// Lățimea planșeului, perpendicular pe grinzi [m]
    pub width: f64,
    /// Rigiditatea plăcii de deasupra perpendicular pe grinzi, (EI)_b [Nm²/m]
    pub deck_ei: f64,
    /// Limita săgeții sub 1 kN, a [mm/kN] (NB: 1,0 … 1,6)
    #[serde(default = "a_default")]
    pub a: f64,
    /// Fracțiunea din amortizarea critică ζ (EC5 7.3.1(3): 0,01)
    #[serde(default = "zeta_default")]
    pub damping: f64,
}

fn a_default() -> f64 {
    1.5
}
fn zeta_default() -> f64 {
    0.01
}

/// Un perete (de la etaj) care stă pe planșeu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorWallLoad {
    pub wall: Box<crate::wall::WallInput>,
    /// Peretele e paralel cu grinzile (stă pe o singură grindă, între `x1` și `x2`); altfel e
    /// perpendicular și trece peste toate grinzile la `x`
    #[serde(default)]
    pub along: bool,
    /// Poziția peretelui perpendicular, de la primul reazem [m]
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub x1: f64,
    #[serde(default)]
    pub x2: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorInput {
    pub name: String,
    #[serde(flatten)]
    pub kind: FloorKind,
    /// O piesă a grinzii (la panou: a feței de jos)
    pub joist: MemberDesign,
    /// Deschiderile [m] (simplu rezemat: una)
    pub spans: Vec<f64>,
    /// Interaxul grinzilor / lățimea modulului [m]
    pub spacing: f64,
    /// Încărcări pe suprafață [kN/m²], pe acțiuni (greutatea grinzilor se adaugă automat)
    #[serde(default)]
    pub loads: Vec<FloorLoad>,
    pub sls: DeflectionCategory,
    #[serde(default)]
    pub vibration: Option<FloorVibration>,
    /// Placă OSB prinsă cu tije de dulapi, lucrând compus (EC5 Anexa B); doar la dulapi simpli
    #[serde(default)]
    pub deck: Option<crate::deck::DeckComposite>,
    /// Pereți de la etaj care stau direct pe planșeu
    #[serde(default)]
    pub walls: Vec<FloorWallLoad>,
    pub actions: Vec<Action>,
    /// Încărcări liniare perpendiculare pe grinzi (pereți, tălpi de popi) [kN/m], la abscisa x
    #[serde(default)]
    pub line_loads: Vec<FloorLineLoad>,
    /// Popii unei șarpante pe scaune care stau pe planșeu (pe o talpă, perpendicular pe grinzi)
    #[serde(default)]
    pub posts: Option<FloorPosts>,
}

/// Încărcare liniară perpendiculară pe grinzi [kN/m], la x [m] de la reazemul din stânga.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FloorLineLoad {
    pub action: usize,
    pub x: f64,
    pub value: f64,
}

/// Linia de popi a unei șarpante care reazemă pe planșeu prin talpa popilor, la x [m] de la
/// reazemul din stânga: forța popului / distanța dintre popi, ca încărcare liniară (talpa o
/// repartizează pe grinzi).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorPosts {
    pub roof: Box<crate::roof::PurlinRoofInput>,
    #[serde(default)]
    pub purlin: crate::roof::PostLine,
    pub x: f64,
}

/// Rezultatul pe un grup de grinzi (o față).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorGroup {
    pub name: String,
    /// Piese în grup și partea din încărcare preluată
    pub pieces: usize,
    pub share: f64,
    pub analysis: BeamAnalysis,
}

/// Reacțiunea planșeului pe reazem, pe acțiuni [kN/m de reazem] (caracteristic).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorReaction {
    pub action: Action,
    pub left: f64,
    pub right: f64,
    /// Suma reacțiunilor de pe toate reazemele (greutatea pe metru de lățime a planșeului)
    #[serde(default)]
    pub total: f64,
    /// Reacțiunile pe fiecare reazem, de la stânga la dreapta (inclusiv cele intermediare)
    #[serde(default)]
    pub supports: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VibrationResult {
    pub mass: f64,
    pub ei_l: f64,
    pub f1: f64,
    /// f₁ din modelul de placă ortotropă rezemată pe contur [Hz]
    #[serde(default)]
    pub f1_plate: Option<f64>,
    /// Numărul modurilor plăcii sub 40 Hz (de comparat cu n₄₀ din (7.7))
    #[serde(default)]
    pub n40_plate: Option<usize>,
    pub w: f64,
    pub k_dist: f64,
    pub v: Option<f64>,
    pub v_lim: Option<f64>,
    pub checks: Vec<CheckResult>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorAnalysis {
    pub groups: Vec<FloorGroup>,
    pub reactions: Vec<FloorReaction>,
    pub vibration: Option<VibrationResult>,
    /// Modelul grinzii compuse dulap + OSB (dacă e dată placa)
    #[serde(default)]
    pub deck: Option<crate::deck::DeckModel>,
    pub notes: Vec<String>,
    pub max_utilization: f64,
    pub ok: bool,
}

fn multiplied(member: &MemberDesign, n: usize) -> MemberDesign {
    let mut m2 = member.clone();
    m2.section = RectSection::new(member.section.b * n.max(1) as f64, member.section.h);
    m2
}

/// Greutatea proprie a unei piese [kN/m].
fn weight_per_m(md: &MemberDesign) -> f64 {
    in_m(md.section.b)
        * in_m(md.section.h)
        * wc_common::units::in_kg_m3(md.material.props().rho_mean)
        * GRAVITY
        / 1000.0
}

/// EI [Nm²] al unei grinzi (E0,mean).
fn ei(md: &MemberDesign) -> f64 {
    let e = wc_common::units::in_n_mm2(md.material.props().e0_mean) * 1e6;
    let (b, h) = (in_m(md.section.b), in_m(md.section.h));
    e * b * h * h * h / 12.0
}

/// b din a (EC5 Figura 7.2, dreapta recomandată prin punctele (0,5;150) (1;120) (2;80) (4;50)).
pub fn b_from_a(a: f64) -> f64 {
    let pts = [(0.5, 150.0), (1.0, 120.0), (2.0, 80.0), (4.0, 50.0)];
    if a <= pts[0].0 {
        return pts[0].1;
    }
    for w in pts.windows(2) {
        let ((a0, b0), (a1, b1)) = (w[0], w[1]);
        if a <= a1 {
            return b0 + (b1 - b0) * (a - a0) / (a1 - a0);
        }
    }
    pts[3].1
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
            let dm = crate::deck::DeckModel::new(d, &inp.joist, s * 1000.0, &spans)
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
            member: multiplied(top, n),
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
            .map(|(_, md, n)| weight_per_m(md) * *n as f64)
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
                member: multiplied(md, *n),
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
                    member: multiplied(md, *n),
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

#[cfg(test)]
mod tests {
    use super::*;
    use wc_actions::ActionKind;
    use wc_common::ServiceClass;
    use wc_ec5::Stability;
    use wc_materials::StrengthClass;

    fn md(b: f64, h: f64) -> MemberDesign {
        MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(b, h),
            service_class: ServiceClass::SC1,
            k_sys: 1.0,
            stability: Stability::default(),
            bearing: None,
        }
    }

    #[test]
    fn roof_posts_on_the_floor() {
        use crate::roof::tests::{geom, input};
        let mut g = geom();
        g.frame_bays = 2;
        let roof = input(g);
        let pl = crate::roof::post_line_loads(&roof, crate::roof::PostLine::Ridge, 1.0).unwrap();
        let q = pl.p[0] / pl.spacing;
        let mut f = floor(FloorKind::Joists, md(50.0, 200.0));
        f.spans = vec![5.0];
        f.vibration = None;
        let base = analyze_floor(&f).unwrap();
        f.posts = Some(FloorPosts {
            roof: Box::new(roof),
            purlin: crate::roof::PostLine::Ridge,
            x: 3.5,
        });
        let r = analyze_floor(&f).unwrap();
        let g0 = |a: &FloorAnalysis| {
            a.reactions
                .iter()
                .find(|x| x.action.name == "G")
                .unwrap()
                .clone()
        };
        // talpa popilor la 3,5 m din 5 m: 70% pe reazemul din dreapta
        assert!((g0(&r).right - g0(&base).right - 0.7 * q).abs() < 1e-6);
        assert!((g0(&r).left - g0(&base).left - 0.3 * q).abs() < 1e-6);
        assert!(r.notes.iter().any(|n| n.contains("popii")));
        // popii în afara deschiderii
        if let Some(p) = &mut f.posts {
            p.x = 6.0;
        }
        assert!(analyze_floor(&f).is_err());
    }

    fn floor(kind: FloorKind, joist: MemberDesign) -> FloorInput {
        FloorInput {
            name: "PL1".into(),
            kind,
            joist,
            spans: vec![4.0],
            spacing: 0.6,
            loads: vec![
                FloorLoad {
                    action: 0,
                    value: 1.0,
                },
                FloorLoad {
                    action: 1,
                    value: 1.5,
                },
            ],
            line_loads: vec![],
            posts: None,
            sls: DeflectionCategory::FloorTimberFinish,
            vibration: Some(FloorVibration {
                width: 5.0,
                deck_ei: 4300.0,
                a: 1.5,
                damping: 0.01,
            }),
            deck: None,
            walls: vec![],
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("Q", ActionKind::ImposedResidential),
            ],
        }
    }

    #[test]
    fn joists_reactions_and_vibration() {
        let r = analyze_floor(&floor(FloorKind::Joists, md(50.0, 250.0))).unwrap();
        assert_eq!(r.groups.len(), 1);
        let q = r.reactions.iter().find(|x| x.action.name == "Q").unwrap();
        assert!((q.left - 1.5 * 4.0 / 2.0).abs() < 1e-6, "{}", q.left);
        let vb = r.vibration.unwrap();
        // f1 = π/(2ℓ²)·√(EI_l/m)
        let ei = 11000e6 * 0.05 * 0.25f64.powi(3) / 12.0 / 0.6;
        let sw = 0.05 * 0.25 * 350.0 * 9.81 / 1000.0 / 0.6;
        let mass = (1.0 + sw) * 1000.0 / 9.81;
        let f1 = std::f64::consts::PI / 32.0 * (ei / mass).sqrt();
        assert!((vb.f1 - f1).abs() / f1 < 0.02, "{} {f1}", vb.f1);
        assert!(vb.checks.len() == 3);
    }

    #[test]
    fn joists_with_osb_deck_work_composite() {
        use wc_connections::fastener::{Fastener, FastenerKind};
        let plain = analyze_floor(&floor(FloorKind::Joists, md(50.0, 200.0))).unwrap();
        let mut inp = floor(FloorKind::Joists, md(50.0, 200.0));
        inp.deck = Some(crate::deck::DeckComposite {
            t: 18.0,
            fastener: Fastener::new(FastenerKind::NailRing, 2.8, 60.0, 600.0),
            spacing: 150.0,
            spacing_max: None,
            rows: 1,
            edge: false,
        });
        let r = analyze_floor(&inp).unwrap();
        let dm = r.deck.as_ref().expect("model compus");
        // b_ef = 50 + min(0,15·4000; 25·18; 600 − 50) = 500 mm
        assert!((dm.b_ef - 500.0).abs() < 1e-9);
        assert!(dm.sls_inst.gamma[0] > 0.05 && dm.sls_inst.gamma[0] < 1.0);
        let ratio = dm.ei_joist / dm.sls_inst.ei_ef;
        assert!(ratio < 0.9, "{ratio}");
        // săgeata instantanee scade exact cu raportul rigidităților
        let w = |a: &FloorAnalysis| {
            a.groups[0].analysis.sls[0].checks[0]
                .values
                .iter()
                .find(|v| v.symbol == "w_inst")
                .unwrap()
                .value
        };
        assert!(
            (w(&r) / w(&plain) - ratio).abs() < 1e-6,
            "{} {}",
            w(&r) / w(&plain),
            ratio
        );
        // SLU: verificările din Anexa B, fără încovoierea dulapului singur
        let rep = &r.groups[0].analysis.combos[r.groups[0].analysis.governing.unwrap()].report;
        assert!(rep.checks.iter().any(|c| c.reference.contains("(B.10)")));
        assert!(!rep
            .checks
            .iter()
            .any(|c| c.reference.starts_with("EC5 6.1.6")));
        assert!(rep.max_utilization.is_finite());
        // vibrații: frecvența crește cu √(EI_ef/EI)
        let f_ratio = r.vibration.as_ref().unwrap().f1 / plain.vibration.as_ref().unwrap().f1;
        assert!((f_ratio - (1.0 / ratio).sqrt()).abs() < 1e-6);

        // pas variabil 50 / 200: γ cu s_ef = 87,5 mm, tija de la reazem cu pasul de 50 mm
        {
            let d = inp.deck.as_mut().unwrap();
            d.spacing = 50.0;
            d.spacing_max = Some(200.0);
        }
        assert!((inp.deck.unwrap().s_ef() - 87.5).abs() < 1e-12);
        let var = analyze_floor(&inp).unwrap();
        {
            let d = inp.deck.as_mut().unwrap();
            d.spacing = 87.5;
            d.spacing_max = None;
        }
        let uni = analyze_floor(&inp).unwrap();
        let ei = |a: &FloorAnalysis| a.deck.as_ref().unwrap().sls_inst.ei_ef;
        assert!((ei(&var) / ei(&uni) - 1.0).abs() < 1e-12);
        let tie = |a: &FloorAnalysis| {
            let ga = &a.groups[0].analysis;
            let dm = a.deck.as_ref().unwrap();
            ga.combos
                .iter()
                .map(|c| {
                    let vm = c
                        .diagrams
                        .iter()
                        .flatten()
                        .map(|p| in_kn(p.v).abs())
                        .fold(0.0, f64::max);
                    let (_, ch) =
                        dm.check_section(&inp_joist(), 0.0, vm, vm, &c.combination, &ga.actions);
                    ch.iter()
                        .find(|x| x.reference.contains("(B.10)"))
                        .unwrap()
                        .utilization
                })
                .fold(0.0, f64::max)
        };
        // la reazem: forța scade în raportul pașilor 50 / 87,5
        assert!((tie(&var) / tie(&uni) - 50.0 / 87.5).abs() < 1e-9);
    }

    fn inp_joist() -> MemberDesign {
        md(50.0, 200.0)
    }

    #[test]
    fn panel_splits_by_stiffness() {
        let r = analyze_floor(&floor(
            FloorKind::Panel {
                top: md(50.0, 100.0),
                per_face: 2,
                girder: None,
            },
            md(50.0, 200.0),
        ))
        .unwrap();
        assert_eq!(r.groups.len(), 2);
        // EI ∝ h³: 200³ / (200³ + 100³) = 8/9
        assert!((r.groups[0].share - 8.0 / 9.0).abs() < 1e-9);
        let q = r.reactions.iter().find(|x| x.action.name == "Q").unwrap();
        assert!((q.left - 3.0).abs() < 1e-6);
    }

    #[test]
    fn vierendeel_panel_floor() {
        let gd = crate::panel::tests::girder(400.0);
        let mut f = floor(
            FloorKind::Panel {
                top: md(50.0, 100.0),
                per_face: 2,
                girder: Some(Box::new(gd)),
            },
            md(50.0, 200.0),
        );
        let r = analyze_floor(&f).unwrap();
        assert_eq!(r.groups.len(), 1);
        let p = r.groups[0].analysis.panel.as_ref().unwrap();
        assert!(p.model.ei_eff > 0.95 * p.model.ei_separate);
        assert!(p.model.ei_eff < p.model.ei_full);
        // reacțiunea Q nu se schimbă; paiele măresc G
        let q = r.reactions.iter().find(|x| x.action.name == "Q").unwrap();
        assert!((q.left - 3.0).abs() < 1e-6);
        let g0 = r
            .reactions
            .iter()
            .find(|x| x.action.name == "G")
            .unwrap()
            .left;
        if let FloorKind::Panel {
            girder: Some(g), ..
        } = &mut f.kind
        {
            g.straw_density = 110.0;
        }
        let r2 = analyze_floor(&f).unwrap();
        let g1 = r2
            .reactions
            .iter()
            .find(|x| x.action.name == "G")
            .unwrap()
            .left;
        // miez 400 − 100 − 200 = 100 mm → 110·9,81·0,1 = 0,108 kN/m² · 4 m / 2
        assert!((g1 - g0 - 0.10791 * 2.0).abs() < 1e-3, "{g0} {g1}");
    }

    #[test]
    fn b_curve() {
        assert!((b_from_a(1.5) - 100.0).abs() < 1e-9);
        assert!((b_from_a(1.0) - 120.0).abs() < 1e-9);
    }

    #[test]
    fn plate_modes_match_beam_and_n40() {
        // (EI)_b → 0: f₁₁ = formula de grindă (7.5); numărul modurilor ~ (7.7)
        let (l, b, ei, mu) = (4.0, 6.0, 1.2e6, 40.0);
        let p0 = plate_modes(l, b, ei, 1e-9, mu, 40.0);
        let f_beam = std::f64::consts::PI / (2.0 * l * l) * (ei / mu).sqrt();
        assert!((p0.f11 - f_beam).abs() < 1e-9);
        let eib = 2.0e4;
        let p = plate_modes(l, b, ei, eib, mu, 40.0);
        assert!(p.f11 > f_beam);
        // (7.7): n₄₀ = {((40/f₁)² − 1)·(B/ℓ)⁴·(EI)_l/(EI)_b}^0,25, cu modurile m = 1
        let n40 = (((40.0 / f_beam).powi(2) - 1.0) * (b / l).powi(4) * ei / eib).powf(0.25);
        let m1 = (1..500)
            .take_while(|n| {
                std::f64::consts::FRAC_PI_2
                    * ((ei / l.powi(4) + eib * (*n as f64 / b).powi(4)) / mu).sqrt()
                    < 40.0
            })
            .count() as f64;
        assert!((m1 - n40).abs() <= 1.0, "{m1} vs {n40}");
        assert!(p.n40 as f64 >= m1);
    }
}
