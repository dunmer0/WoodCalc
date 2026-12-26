//! Stări limită de exploatare: săgeți (EC5 2.3.2.2, 7.2 și NB Tabel 7.2/7.3 RO).

use serde::{Deserialize, Serialize};

use wc_actions::Action;
use wc_common::units::{in_mm, serde_m, serde_mm, Length, LineLoad, Pressure};
use wc_common::{v, CheckResult, ServiceClass};
use wc_materials::coefficients as coef;
use wc_materials::{RectSection, StrengthClass};

/// Tipul elementului pentru limita săgeții finale nete (NB Tabel 7.3 RO).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeflectionCategory {
    FloorTimberFinish,
    FloorPlasterFinish,
    RoofBattens,
    RaftersAndPurlins,
    ValleyPurlins,
    WallRailsTimberFinish,
    WallRailsPlasterFinish,
    WindowMullions,
    TrussDowelJoints,
    TrussOtherJoints,
    GluedBeam,
}

impl DeflectionCategory {
    pub const ALL: &'static [DeflectionCategory] = &[
        Self::FloorTimberFinish,
        Self::FloorPlasterFinish,
        Self::RoofBattens,
        Self::RaftersAndPurlins,
        Self::ValleyPurlins,
        Self::WallRailsTimberFinish,
        Self::WallRailsPlasterFinish,
        Self::WindowMullions,
        Self::TrussDowelJoints,
        Self::TrussOtherJoints,
        Self::GluedBeam,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::FloorTimberFinish => "Grinzi planșeu, finisaj din lemn",
            Self::FloorPlasterFinish => "Grinzi planșeu, finisaj din tencuială",
            Self::RoofBattens => "Șarpantă: astereală și șipci",
            Self::RaftersAndPurlins => "Șarpantă: pane și căpriori",
            Self::ValleyPurlins => "Șarpantă: pane la dolii",
            Self::WallRailsTimberFinish => "Rigle și stâlpi pereți, finisaj din lemn",
            Self::WallRailsPlasterFinish => "Rigle și stâlpi pereți, finisaj din tencuială",
            Self::WindowMullions => "Șprosurile ferestrelor",
            Self::TrussDowelJoints => "Ferme / grinzi cu inimă plină, îmbinări cu tije",
            Self::TrussOtherJoints => "Ferme / grinzi cu inimă plină, alte îmbinări",
            Self::GluedBeam => "Grinzi realizate prin încleiere",
        }
    }

    /// Raportul l / w_net,fin admis: (construcție definitivă, provizorie).
    pub fn limits(self) -> (f64, f64) {
        match self {
            Self::FloorTimberFinish => (250.0, 200.0),
            Self::FloorPlasterFinish => (300.0, 250.0),
            Self::RoofBattens => (150.0, 150.0),
            Self::RaftersAndPurlins => (200.0, 150.0),
            Self::ValleyPurlins => (400.0, 300.0),
            Self::WallRailsTimberFinish => (250.0, 200.0),
            Self::WallRailsPlasterFinish => (300.0, 250.0),
            Self::WindowMullions => (200.0, 200.0),
            Self::TrussDowelJoints => (400.0, 350.0),
            Self::TrussOtherJoints => (500.0, 400.0),
            Self::GluedBeam => (500.0, 500.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeamScheme {
    SimplySupported,
    Cantilever,
}

/// Săgeata instantanee sub încărcare uniform distribuită, cu deformația din forfecare.
/// Folosește E0,mean și Gmean (EC5 2.2.3(2)).
pub fn udl_deflection(
    scheme: BeamScheme,
    q: LineLoad,
    span: Length,
    e: Pressure,
    g: Pressure,
    s: &RectSection,
) -> Length {
    let l = span;
    let ei = e * s.i_y();
    let ga = g * s.area();
    match scheme {
        BeamScheme::SimplySupported => {
            q * l * l * l * l / ei * (5.0 / 384.0) + q * l * l / ga * (1.2 / 8.0)
        }
        BeamScheme::Cantilever => q * l * l * l * l / ei / 8.0 + q * l * l / ga * (1.2 / 2.0),
    }
}

/// Date pentru verificarea săgeții.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeflectionInput {
    pub material: StrengthClass,
    pub service_class: ServiceClass,
    pub section: RectSection,
    pub scheme: BeamScheme,
    /// Deschiderea de calcul [m în JSON]
    #[serde(with = "serde_m")]
    pub span: Length,
    pub category: DeflectionCategory,
    #[serde(default)]
    pub provisional: bool,
    /// Contrasăgeata w_c [mm în JSON]
    #[serde(with = "serde_mm", default = "wc_common::defaults::zero_length")]
    pub precamber: Length,
    /// Limita l / w_inst pentru combinația caracteristică (NB Tabel 7.2 RO, implicit 300 / 150 consolă)
    #[serde(default)]
    pub inst_limit: Option<f64>,
}

/// Verifică săgețile pentru acțiunile date și săgețile instantanee produse de fiecare
/// (aceeași ordine ca `actions`). Se ia pe rând fiecare acțiune variabilă ca predominantă.
pub fn check_deflection(
    inp: &DeflectionInput,
    actions: &[Action],
    w_inst: &[Length],
) -> Vec<CheckResult> {
    check_deflection_with_slip(inp, actions, w_inst, &[], 1.0)
}

/// Ca [`check_deflection`], cu o parte din săgeată provenită din lunecarea îmbinărilor
/// (`w_slip`, pe acțiuni). Pentru partea din lunecare deformația în timp folosește
/// `slip_kdef_factor`·kdef: 2,0 la îmbinări lemn-lemn (EC5 2.3.2.2(3)), 1,0 la oțel-lemn.
pub fn check_deflection_with_slip(
    inp: &DeflectionInput,
    actions: &[Action],
    w_inst: &[Length],
    w_slip: &[Length],
    slip_kdef_factor: f64,
) -> Vec<CheckResult> {
    let slip: Vec<f64> = (0..w_inst.len())
        .map(|i| w_slip.get(i).map(|w| in_mm(*w)).unwrap_or(0.0))
        .collect();
    let w_inst: Vec<f64> = w_inst
        .iter()
        .zip(&slip)
        .map(|(w, s)| in_mm(*w) + s)
        .collect();
    let kdef = coef::k_def(inp.material.kind(), inp.service_class);
    let kdef_s = kdef * slip_kdef_factor;
    let creep = |i: usize, psi: f64| (w_inst[i] - slip[i]) * psi * kdef + slip[i] * psi * kdef_s;
    check_deflection_general(inp, actions, &w_inst, kdef, &creep)
}

/// Sub această valoare [mm] o săgeată este zgomot numeric, nu ridicare.
const NEGLIGIBLE_MM: f64 = 1e-9;

/// Verificarea săgeților cu fluajul dat pe fiecare acțiune: `w_inst` [mm] pe acțiuni și
/// `creep(i, ψ)` = partea de fluaj [mm] a acțiunii `i` (ψ = 1 la permanente, ψ₂ la variabile).
/// La un element dintr-un singur material creep = ψ·k_def·w_inst; la o grindă compusă
/// creep = w(E/(1+ψ·k_def) pe fiecare material) − w_inst (EC5 2.3.2.2).
pub fn check_deflection_general(
    inp: &DeflectionInput,
    actions: &[Action],
    w_inst: &[f64],
    kdef: f64,
    creep: &dyn Fn(usize, f64) -> f64,
) -> Vec<CheckResult> {
    let l = in_mm(inp.span);
    // O acțiune variabilă care ridică elementul (săgeată negativă) este favorabilă: lipsește
    // din combinație. De aceea se verifică și situația doar cu permanentele (ultima din listă).
    let favourable = |i: usize| !actions[i].kind.is_permanent() && w_inst[i] < -NEGLIGIBLE_MM;
    let leaders: Vec<Option<usize>> = (0..actions.len())
        .filter(|&i| !actions[i].kind.is_permanent() && !favourable(i))
        .map(Some)
        .chain([None])
        .collect();

    let mut best_inst: Option<(f64, Option<usize>)> = None;
    let mut best_fin: Option<(f64, Option<usize>)> = None;
    for lead in leaders {
        let mut inst = 0.0;
        let mut fin = 0.0;
        for (i, a) in actions.iter().enumerate() {
            let w = w_inst[i];
            let psi = a.kind.psi();
            // Grupurile exclusive: în afară de predominantă, se reține doar o acțiune pe grup (cea mai defavorabilă).
            if a.kind.is_permanent() {
                inst += w;
                fin += w + creep(i, 1.0);
            } else if favourable(i) {
                continue;
            } else if Some(i) == lead {
                inst += w;
                fin += w + creep(i, psi.psi2);
            } else if a.exclusive_group.is_none() || !excluded(actions, w_inst, i, lead) {
                inst += psi.psi0 * w;
                fin += psi.psi0 * w + creep(i, psi.psi2);
            }
        }
        if best_inst.is_none_or(|(b, _)| inst > b) {
            best_inst = Some((inst, lead));
        }
        if best_fin.is_none_or(|(b, _)| fin > b) {
            best_fin = Some((fin, lead));
        }
    }
    let (inst, lead_i) = best_inst.unwrap_or((0.0, None));
    let (fin, lead_f) = best_fin.unwrap_or((0.0, None));
    let net = fin - in_mm(inp.precamber);

    let inst_ratio = inp.inst_limit.unwrap_or(match inp.scheme {
        BeamScheme::SimplySupported => 300.0,
        BeamScheme::Cantilever => 150.0,
    });
    let (def, prov) = inp.category.limits();
    let mut fin_ratio = if inp.provisional { prov } else { def };
    // Consolele: limita se aplică la 2·l (practica uzuală)
    let l_ref = match inp.scheme {
        BeamScheme::SimplySupported => l,
        BeamScheme::Cantilever => 2.0 * l,
    };
    if fin_ratio <= 0.0 {
        fin_ratio = 200.0;
    }
    let name = |lead: Option<usize>| {
        lead.map(|i| actions[i].name.clone())
            .unwrap_or_else(|| "—".into())
    };

    vec![
        CheckResult {
            reference: "EC5 7.2, NB Tabel 7.2 (RO)".into(),
            title: format!("Săgeată instantanee (predominantă: {})", name(lead_i)),
            utilization: inst / (l_ref / inst_ratio),
            values: vec![
                v("w_inst", inst, "mm"),
                v("w_lim", l_ref / inst_ratio, "mm"),
                v("kdef", kdef, "-"),
            ],
        },
        CheckResult {
            reference: "EC5 2.3.2.2, NB Tabel 7.3 (RO)".into(),
            title: format!("Săgeată finală netă (predominantă: {})", name(lead_f)),
            utilization: net.max(0.0) / (l_ref / fin_ratio),
            values: vec![
                v("w_fin", fin, "mm"),
                v("w_c", in_mm(inp.precamber), "mm"),
                v("w_net,fin", net, "mm"),
                v("w_lim", l_ref / fin_ratio, "mm"),
            ],
        },
    ]
}

/// Adevărat dacă acțiunea `i` trebuie omisă pentru că alt membru al grupului ei
/// este predominant sau dă o săgeată mai mare.
fn excluded(actions: &[Action], w: &[f64], i: usize, lead: Option<usize>) -> bool {
    let g = actions[i].exclusive_group.as_deref();
    if let Some(l) = lead {
        if actions[l].exclusive_group.as_deref() == g {
            return true;
        }
    }
    actions.iter().enumerate().any(|(j, a)| {
        j != i && a.exclusive_group.as_deref() == g && (w[j] > w[i] || (w[j] == w[i] && j < i))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_actions::ActionKind;
    use wc_common::units::{kn_per_m, m, mm, n_mm2};

    #[test]
    fn ss_udl_bending_part() {
        let s = RectSection::mm(100.0, 200.0);
        let w = udl_deflection(
            BeamScheme::SimplySupported,
            kn_per_m(2.0),
            m(4.0),
            n_mm2(11000.0),
            n_mm2(f64::INFINITY),
            &s,
        );
        // 5·2·4000⁴/(384·11000·6.667e7) = 9.091 mm
        assert!((in_mm(w) - 9.0909).abs() < 1e-3, "{w:?}");
    }

    #[test]
    fn final_deflection_formula() {
        let inp = DeflectionInput {
            material: StrengthClass::C24,
            service_class: ServiceClass::SC1,
            section: RectSection::mm(100.0, 200.0),
            scheme: BeamScheme::SimplySupported,
            span: m(4.0),
            category: DeflectionCategory::RaftersAndPurlins,
            provisional: false,
            precamber: mm(0.0),
            inst_limit: None,
        };
        let actions = vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("S", ActionKind::Snow),
        ];
        let r = check_deflection(&inp, &actions, &[mm(4.0), mm(6.0)]);
        // w_fin = 4·1.6 + 6·(1 + 0.4·0.6) = 6.4 + 7.44 = 13.84; limita 4000/200 = 20
        assert!((r[1].utilization - 13.84 / 20.0).abs() < 1e-9);
        assert!((r[0].utilization - 10.0 / (4000.0 / 300.0)).abs() < 1e-9);
        // 1 mm din lunecare la G, îmbinări lemn-lemn: (1 + 2·0,6) în loc de (1 + 0,6)
        let r2 = check_deflection_with_slip(&inp, &actions, &[mm(3.0), mm(6.0)], &[mm(1.0)], 2.0);
        assert!((r2[1].utilization - (13.84 + 0.6) / 20.0).abs() < 1e-9);
        assert!((r2[0].utilization - r[0].utilization).abs() < 1e-9);
    }

    /// O acțiune variabilă care ridică elementul nu micșorează săgeata verificată: poate lipsi.
    #[test]
    fn a_favourable_variable_action_is_left_out() {
        let inp = DeflectionInput {
            material: StrengthClass::C24,
            service_class: ServiceClass::SC1,
            section: RectSection::mm(100.0, 200.0),
            scheme: BeamScheme::SimplySupported,
            span: m(4.0),
            category: DeflectionCategory::RaftersAndPurlins,
            provisional: false,
            precamber: mm(0.0),
            inst_limit: None,
        };
        let limit = 4000.0 / 300.0;
        // doar vânt de sucțiune: rămâne săgeata din permanente
        let lift = vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("V−", ActionKind::Wind),
        ];
        let r = check_deflection(&inp, &lift, &[mm(4.0), mm(-3.0)]);
        assert!((r[0].utilization - 4.0 / limit).abs() < 1e-9);
        assert!(r[0].title.contains("predominantă: —"));
        assert!((r[1].utilization - 4.0 * 1.6 / 20.0).abs() < 1e-9);
        // zăpadă + sucțiune: sucțiunea nu scade nimic din G + S
        let both = vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("S", ActionKind::Snow),
            Action::new("V−", ActionKind::Wind),
        ];
        let r = check_deflection(&inp, &both, &[mm(4.0), mm(6.0), mm(-3.0)]);
        assert!((r[0].utilization - 10.0 / limit).abs() < 1e-9);
        assert!(r[0].title.contains("predominantă: S"));
        assert!((r[1].utilization - 13.84 / 20.0).abs() < 1e-9);
    }
}
