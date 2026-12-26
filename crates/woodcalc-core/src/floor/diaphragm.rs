//! Planșeul ca diafragmă orizontală (șaibă), EC5 9.2.3.2, analiza simplificată: diafragma
//! simplu rezemată pe pereții de la capete, încărcată uniform în planul ei (vânt, seism).
//!
//! - domeniul metodei: 2·b ≤ ℓ ≤ 6·b (9.2.3.2(1)), plăcile prinse pe tot conturul;
//! - grinzile de margine (centurile) preiau momentul: N = M_max / b = q·ℓ² / (8·b);
//! - forța tăietoare se consideră uniformă pe lățime: v = q·ℓ / (2·b) [kN/m], preluată de tijele
//!   de pe marginile foilor, cu capacitatea mărită cu 1,2 (9.2.3.1), și de placă;
//! - cu foile decalate, pasul tijelor pe marginile întrerupte poate fi de 1,5 ori mai mare, cel
//!   mult 150 mm (9.2.3.2(4)).

use serde::{Deserialize, Serialize};
use wc_actions::combinations::uls;
use wc_common::units::kn;
use wc_common::{v, CheckResult, LoadDuration};
use wc_connections::panel::{
    max_edge_spacing, panel_fastener_capacity, panel_fastener_design, panel_fastener_rules,
    Sheathing, EDGE_FASTENER_FACTOR,
};
use wc_ec5::{check_member, DesignForces, MemberDesign, Stability};

use super::{FloorInput, FloorLoad};

/// Datele diafragmei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorDiaphragm {
    /// Deschiderea diafragmei, între pereții care o reazemă [m]
    pub length: f64,
    /// Lățimea ei, în lungul forței [m]
    pub width: f64,
    /// Încărcarea orizontală pe metru de deschidere, pe acțiuni [kN/m]
    pub loads: Vec<FloorLoad>,
    /// Placa și tijele de pe marginile foilor
    pub panel: Sheathing,
    /// Pasul tijelor pe marginile foilor [mm]
    pub spacing: f64,
    /// Foile sunt așezate decalat
    #[serde(default)]
    pub staggered: bool,
    /// Grinda de margine (centura); `None` = grinda planșeului
    #[serde(default)]
    pub chord: Option<MemberDesign>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiaphragmResult {
    /// Încărcarea de calcul [kN/m] și combinația determinantă
    pub q_ed: f64,
    pub combination: String,
    /// Fluxul de forfecare la reazeme [kN/m] și capacitatea tijelor [kN/m]
    pub v_ed: f64,
    pub v_rd: f64,
    /// Forța din grinzile de margine [kN] și reacțiunea pe fiecare perete de capăt [kN]
    pub chord_n: f64,
    pub reaction: f64,
    /// Pasul admis pe marginile întrerupte ale foilor decalate [mm]
    pub spacing_inner: Option<f64>,
    pub checks: Vec<CheckResult>,
    pub notes: Vec<String>,
    pub max_utilization: f64,
}

pub fn check_diaphragm(inp: &FloorInput, d: &FloorDiaphragm) -> DiaphragmResult {
    let (l, b) = (d.length.max(0.01), d.width.max(0.01));
    let chord = d.chord.clone().unwrap_or_else(|| inp.joist.clone());
    let (sc, timber) = (chord.service_class, chord.material);
    let cap = panel_fastener_capacity(&d.panel, timber);
    let spacing = d.spacing.max(1.0);
    let mut notes = Vec::new();
    // combinația cu utilizarea cea mai mare a tijelor (kmod depinde de durată)
    let mut best: Option<(f64, f64, f64, String, LoadDuration)> = None;
    for c in uls(&inp.actions) {
        let q: f64 = d
            .loads
            .iter()
            .map(|x| c.factors.get(x.action).copied().unwrap_or(0.0) * x.value)
            .sum::<f64>()
            .abs();
        if q <= 1e-9 {
            continue;
        }
        let ff = panel_fastener_design(&cap, d.panel.kind, sc, c.duration).unwrap_or(0.0);
        // N/mm = kN/m
        let rd = EDGE_FASTENER_FACTOR * ff / spacing;
        let u = q * l / (2.0 * b) / rd.max(1e-9);
        if best.as_ref().is_none_or(|x| u > x.0) {
            best = Some((u, q, rd, c.name.clone(), c.duration));
        }
    }
    let (u, q, v_rd, combination, dur) =
        best.unwrap_or((0.0, 0.0, 0.0, String::new(), LoadDuration::ShortTerm));
    let v_ed = q * l / (2.0 * b);
    let chord_n = q * l * l / (8.0 * b);
    let mut checks = vec![CheckResult::new(
        "EC5 9.2.3.2(1)",
        "Deschiderea diafragmei, cel mult 6 × lățimea",
        l / (6.0 * b),
        vec![v("ℓ", l, "m"), v("6·b", 6.0 * b, "m")],
    )];
    if l < 2.0 * b {
        notes.push(format!(
            "Deschiderea ({l:.2} m) e sub 2 × lățimea ({:.2} m): în afara domeniului analizei simplificate din EC5 9.2.3.2, unde forța tăietoare nu mai e uniformă pe lățime. Valorile de aici sunt orientative.",
            2.0 * b
        ));
    }
    checks.push(CheckResult::new(
        "EC5 9.2.3.1, 9.2.3.2(3)",
        "Tijele de pe marginile foilor",
        u,
        vec![
            v("vEd", v_ed, "kN/m"),
            v("vRd", v_rd, "kN/m"),
            v("Fv,Rk", cap.f_v_rk / 1000.0, "kN"),
            v("s", spacing, "mm"),
        ],
    ));
    let f_vd = d.panel.kind.k_mod(sc, dur).unwrap_or(0.0) * d.panel.f_v_k()
        / wc_materials::panels::GAMMA_M_OSB;
    let tau = v_ed / d.panel.t.max(0.1);
    checks.push(CheckResult::new(
        "EC5 6.1.7",
        "Forfecarea plăcii în planul ei",
        tau / f_vd.max(1e-9),
        vec![v("τ", tau, "N/mm²"), v("fv,d", f_vd, "N/mm²")],
    ));
    // centurile: întindere și compresiune, ținute de placă (fără flambaj)
    let held = MemberDesign {
        stability: Stability::default(),
        bearing: None,
        ..chord
    };
    for (sign, what) in [(1.0, "întindere"), (-1.0, "compresiune")] {
        let rep = check_member(
            &held,
            &DesignForces {
                n: kn(sign * chord_n),
                ..Default::default()
            },
            dur,
        );
        if let Some(c) = rep
            .checks
            .into_iter()
            .max_by(|a, b| a.utilization.total_cmp(&b.utilization))
        {
            checks.push(CheckResult {
                title: format!("Grinda de margine, {what}"),
                ..c
            });
        }
    }
    let s_max = max_edge_spacing(d.panel.fastener.kind);
    checks.push(CheckResult::new(
        "EC5 10.8",
        "Distanța dintre tije pe margini",
        spacing / s_max,
        vec![v("s", spacing, "mm"), v("s,max", s_max, "mm")],
    ));
    checks.extend(panel_fastener_rules(&d.panel, &cap));
    let spacing_inner = d
        .staggered
        .then(|| (1.5 * spacing).min(150.0).max(spacing.min(150.0)));
    if let Some(s) = spacing_inner {
        notes.push(format!(
            "Foile sunt decalate: pe marginile întrerupte ale foilor pasul tijelor poate fi {s:.0} mm (EC5 9.2.3.2(4)); pe conturul diafragmei și pe marginile continue rămâne {spacing:.0} mm."
        ));
    }
    notes.push(format!(
        "Fiecare perete de capăt primește {:.2} kN în planul lui (în combinația {combination}); pereții trebuie verificați la această forță.",
        q * l / 2.0
    ));
    let max_utilization = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
    DiaphragmResult {
        q_ed: q,
        combination,
        v_ed,
        v_rd,
        chord_n,
        reaction: q * l / 2.0,
        spacing_inner,
        checks,
        notes,
        max_utilization,
    }
}
