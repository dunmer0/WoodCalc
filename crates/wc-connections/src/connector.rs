//! Conectori metalici gata făcuți: colțare, papuci de grindă, ancore de căprior, plăci perforate.
//!
//! Capacitatea lor se ia din agrementul tehnic european (ETA) al producătorului, pe direcții
//! (F1 ridicare, F2/F3 lateral, F4/F5 în planul grinzii …). Valorile caracteristice R_k se dau
//! separat pentru cedarea în lemn / tije (cu kmod și γM) și, dacă ETA o dă, pentru cedarea oțelului:
//!
//! R_d = min(kmod · R_k / γM ; R_k,oțel / γM0), γM = 1,3 (îmbinări), γM0 = 1,0.
//!
//! Interacțiunea direcțiilor se face liniar, Σ F_d,i / R_d,i ≤ 1 (forma uzuală din ETA pentru
//! colțare și papuci), sau pătratic, Σ (F_d,i / R_d,i)² ≤ 1, dacă ETA o permite.
//!
//! Dacă pentru o direcție nu există valoarea ETA, se poate face o **estimare** din tijele care
//! lucrează la forfecare pe direcția respectivă: R_k ≈ n · Fv,Rk (oțel-lemn, placă subțire, EC5 8.9),
//! cu nef = n (găurile din tablă respectă distanțele producătorului). Estimarea nu acoperă
//! încovoierea tablei, smulgerea din pârghie sau ruperea în bloc: valorile ETA au prioritate.

use serde::{Deserialize, Serialize};

use wc_common::{v, CheckResult, LoadDuration, ServiceClass, Value};
use wc_materials::coefficients::{k_mod, GAMMA_M_CONNECTIONS};

use crate::fastener::Fastener;
use crate::joint::{check_joint, JointCase, JointMember, JointSpec, JointType};

/// Utilizarea afișată când pe o direcție încărcată lipsește capacitatea
pub const UNDEFINED_UTILIZATION: f64 = 9.99;

/// γM0 pentru oțel (SR EN 1993-1-1 6.1, NA România)
pub use wc_materials::steel::GAMMA_M0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorKind {
    /// Colțar (ex. 90×90×65×2,5)
    #[default]
    AngleBracket,
    /// Papuc de grindă (secundară pe principală)
    JoistHanger,
    /// Ancoră de căprior / bandă în Z
    RafterTie,
    /// Placă perforată
    Plate,
    /// Alt conector
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interaction {
    #[default]
    Linear,
    Quadratic,
}

/// O latură a conectorului (aripă, flanșă) cu tijele ei și piesa de lemn în care intră.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorFlange {
    pub name: String,
    pub fastener: Fastener,
    /// Numărul de tije pe latură
    pub count: usize,
    pub member: JointMember,
}

/// Capacitatea pe o direcție.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclaredCapacity {
    /// Ex. "F1 ridicare", "F2 lateral"
    pub direction: String,
    /// R_k din ETA, cedare în lemn / tije [kN]; `None` = estimare din tije
    #[serde(default)]
    pub r_k: Option<f64>,
    /// R_k din ETA, cedarea oțelului [kN] (fără kmod)
    #[serde(default)]
    pub r_k_steel: Option<f64>,
    /// Laturile ale căror tije lucrează la forfecare pe direcția aceasta (pentru estimare);
    /// capacitatea estimată e minimul dintre laturi (forța trece prin toate)
    #[serde(default)]
    pub shear_flanges: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorSpec {
    #[serde(default)]
    pub kind: ConnectorKind,
    pub model: String,
    /// Grosimea tablei [mm]
    pub plate_t: f64,
    /// Numărul de conectori care lucrează împreună (ex. 2 colțare, câte unul pe fiecare față)
    #[serde(default = "wc_common::defaults::one_usize")]
    pub count: usize,
    pub flanges: Vec<ConnectorFlange>,
    pub capacities: Vec<DeclaredCapacity>,
    #[serde(default)]
    pub interaction: Interaction,
    pub service_class: ServiceClass,
    /// Referința agrementului (ex. "ETA-22/0631")
    #[serde(default)]
    pub eta: String,
}

/// O ipoteză: forțele de calcul pe fiecare direcție, pentru tot grupul de conectori [kN].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorCase {
    pub name: String,
    pub duration: LoadDuration,
    pub forces: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlangeEstimate {
    pub name: String,
    pub count: usize,
    /// Fv,Rk pe tijă (oțel-lemn, o tăietură) [kN]
    pub f_v_rk: f64,
    /// n · Fv,Rk [kN]
    pub r_k: f64,
    /// Modul de cedare determinant
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DirectionResult {
    pub direction: String,
    /// R_k folosit, pe conector [kN]
    pub r_k: f64,
    pub r_k_steel: Option<f64>,
    /// true = din ETA; false = estimare din tije
    pub declared: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorCaseResult {
    pub name: String,
    pub duration: LoadDuration,
    pub k_mod: f64,
    pub checks: Vec<CheckResult>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorReport {
    pub title: String,
    pub flanges: Vec<FlangeEstimate>,
    pub directions: Vec<DirectionResult>,
    pub cases: Vec<ConnectorCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
}

/// Estimarea pe latură: n tije oțel-lemn, placă subțire / groasă după tₛ, o tăietură.
pub fn flange_estimate(f: &ConnectorFlange, plate_t: f64, sc: ServiceClass) -> FlangeEstimate {
    let spec = JointSpec {
        joint: JointType::SteelSingle { plate_t },
        fastener: f.fastener,
        member1: f.member,
        member2: None,
        angle_deg: 0.0,
        both_faces: false,
        rows: 1,
        per_row: f.count.max(1),
        a1: 14.0 * f.fastener.d,
        a2: 0.0,
        a3: 20.0 * f.fastener.d,
        service_class: sc,
        seismic: false,
        member2_end: false,
        skip_spacing: true,
        strap: None,
        end_tearing: false,
    };
    // forța ⊥ fibre (cazul defavorabil pentru fh,k la tije mari; la cuie fh nu depinde de unghi)
    let r = check_joint(
        &spec,
        &[JointCase {
            name: "estimare".into(),
            duration: LoadDuration::Instantaneous,
            n: 0.0,
            v: 1.0,
            m: 0.0,
            f_ax: 0.0,
            seismic: false,
        }],
    );
    let mode = r
        .modes
        .iter()
        .min_by(|a, b| a.value.total_cmp(&b.value))
        .map(|m| m.name.clone())
        .unwrap_or_default();
    FlangeEstimate {
        name: f.name.clone(),
        count: f.count,
        f_v_rk: r.f_v_rk,
        r_k: f.count as f64 * r.f_v_rk,
        mode,
    }
}

pub fn check_connector(s: &ConnectorSpec, cases: &[ConnectorCase]) -> ConnectorReport {
    let flanges: Vec<FlangeEstimate> = s
        .flanges
        .iter()
        .map(|f| flange_estimate(f, s.plate_t, s.service_class))
        .collect();
    let mut notes = Vec::new();
    let directions: Vec<DirectionResult> = s
        .capacities
        .iter()
        .map(|c| {
            let est = c
                .shear_flanges
                .iter()
                .filter_map(|&i| flanges.get(i))
                .map(|f| f.r_k)
                .fold(f64::INFINITY, f64::min);
            let declared = c.r_k.is_some();
            DirectionResult {
                direction: c.direction.clone(),
                r_k: c.r_k.unwrap_or(if est.is_finite() { est } else { 0.0 }),
                r_k_steel: c.r_k_steel,
                declared,
            }
        })
        .collect();
    let missing: Vec<&str> = directions
        .iter()
        .filter(|d| !d.declared && d.r_k <= 0.0)
        .map(|d| d.direction.as_str())
        .collect();
    if !missing.is_empty() {
        notes.push(format!(
            "Lipsește R_k din ETA pentru: {}. Pe aceste direcții capacitatea e nulă până se completează valoarea producătorului.",
            missing.join(", ")
        ));
    }
    if directions.iter().any(|d| !d.declared && d.r_k > 0.0) {
        notes.push(
            "Direcțiile fără valoare ETA sunt estimate din tijele la forfecare (n·Fv,Rk, EC5 8.9, nef = n); estimarea nu cuprinde încovoierea tablei, pârghia sau ruperea în bloc. Valorile din ETA au prioritate."
                .into(),
        );
    }
    if s.interaction == Interaction::Linear {
        notes.push("Interacțiunea direcțiilor: Σ F_d,i / R_d,i ≤ 1 (liniar, ca în ETA pentru colțare și papuci).".into());
    }
    let material = s
        .flanges
        .first()
        .map(|f| f.member.material.kind())
        .unwrap_or(wc_materials::MaterialKind::Solid);
    let n = s.count.max(1) as f64;
    let mut out = Vec::with_capacity(cases.len());
    let mut gov: Option<(usize, f64)> = None;
    for (ci, c) in cases.iter().enumerate() {
        let kmod = k_mod(material, s.service_class, c.duration);
        let mut checks = Vec::new();
        let mut sum = 0.0;
        for (di, d) in directions.iter().enumerate() {
            let f = c.forces.get(di).copied().unwrap_or(0.0).max(0.0);
            let r_t = kmod * d.r_k / GAMMA_M_CONNECTIONS;
            let r_s = d.r_k_steel.map(|r| r / GAMMA_M0).unwrap_or(f64::INFINITY);
            let rd = n * r_t.min(r_s);
            let u = if rd > 0.0 {
                f / rd
            } else if f > 0.0 {
                // fără capacitate (lipsește R_k): utilizare foarte mare, dar finită (JSON)
                UNDEFINED_UTILIZATION
            } else {
                0.0
            };
            sum += match s.interaction {
                Interaction::Linear => u,
                Interaction::Quadratic => u * u,
            };
            let mut vals: Vec<Value> = vec![
                v("F_d", f, "kN"),
                v("R_k", d.r_k, "kN"),
                v("kmod", kmod, ""),
                v("γM", GAMMA_M_CONNECTIONS, ""),
            ];
            if let Some(rs) = d.r_k_steel {
                vals.push(v("R_k,oțel", rs, "kN"));
            }
            vals.push(v("n conectori", n, ""));
            vals.push(v("R_d", rd, "kN"));
            checks.push(CheckResult {
                reference: if d.declared {
                    format!("ETA {}", s.eta).trim().to_string()
                } else {
                    "EC5 8.2.3 (estimare)".into()
                },
                title: format!("Direcția {}", d.direction),
                utilization: u,
                values: vals,
            });
        }
        let inter = match s.interaction {
            Interaction::Linear => sum,
            Interaction::Quadratic => sum.sqrt(),
        };
        if directions.len() > 1 {
            checks.push(CheckResult {
                reference: "ETA · interacțiune".into(),
                title: match s.interaction {
                    Interaction::Linear => "Interacțiune Σ F_d,i / R_d,i".into(),
                    Interaction::Quadratic => "Interacțiune √Σ (F_d,i / R_d,i)²".into(),
                },
                utilization: inter,
                values: vec![v("Σ", inter, "")],
            });
        }
        let utilization = checks.iter().map(|k| k.utilization).fold(0.0, f64::max);
        if gov.is_none_or(|(_, u)| utilization > u) {
            gov = Some((ci, utilization));
        }
        out.push(ConnectorCaseResult {
            name: c.name.clone(),
            duration: c.duration,
            k_mod: kmod,
            checks,
            utilization,
        });
    }
    ConnectorReport {
        title: format!(
            "{}{}",
            s.model,
            if s.count > 1 {
                format!(" × {}", s.count)
            } else {
                String::new()
            }
        ),
        flanges,
        directions,
        governing: gov.map(|g| g.0),
        max_utilization: gov.map(|g| g.1).unwrap_or(0.0),
        cases: out,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fastener::FastenerKind;
    use wc_materials::StrengthClass;

    fn bracket() -> ConnectorSpec {
        let nail = Fastener::new(FastenerKind::NailRing, 4.0, 40.0, 600.0);
        let m = JointMember {
            material: StrengthClass::C24,
            t: 100.0,
            h: 200.0,
        };
        ConnectorSpec {
            kind: ConnectorKind::AngleBracket,
            model: "Colțar 90×90×65×2,5".into(),
            plate_t: 2.5,
            count: 1,
            flanges: vec![
                ConnectorFlange {
                    name: "aripa verticală".into(),
                    fastener: nail,
                    count: 8,
                    member: m,
                },
                ConnectorFlange {
                    name: "aripa orizontală".into(),
                    fastener: nail,
                    count: 6,
                    member: m,
                },
            ],
            capacities: vec![
                DeclaredCapacity {
                    direction: "F1 ridicare".into(),
                    r_k: Some(5.0),
                    r_k_steel: None,
                    shear_flanges: vec![],
                },
                DeclaredCapacity {
                    direction: "F2 lateral".into(),
                    r_k: None,
                    r_k_steel: None,
                    shear_flanges: vec![0, 1],
                },
            ],
            interaction: Interaction::Linear,
            service_class: ServiceClass::SC2,
            eta: "ETA-xx/xxxx".into(),
        }
    }

    #[test]
    fn declared_and_estimated() {
        let s = bracket();
        let r = check_connector(
            &s,
            &[ConnectorCase {
                name: "c".into(),
                duration: LoadDuration::Instantaneous,
                forces: vec![2.0, 1.0],
            }],
        );
        // F1: Rd = 1,1 · 5 / 1,3
        let rd1 = 1.1 * 5.0 / 1.3;
        let c = &r.cases[0];
        assert!((c.checks[0].utilization - 2.0 / rd1).abs() < 1e-9);
        // F2: estimare = min(8, 6) · Fv,Rk
        assert!(!r.directions[1].declared);
        assert!((r.directions[1].r_k - 6.0 * r.flanges[0].f_v_rk).abs() < 1e-9);
        assert!(r.flanges[0].f_v_rk > 0.5 && r.flanges[0].f_v_rk < 3.0);
        let u2 = c.checks[1].utilization;
        assert!((c.checks[2].utilization - (2.0 / rd1 + u2)).abs() < 1e-9);
        assert!((r.max_utilization - c.checks[2].utilization).abs() < 1e-12);
    }

    #[test]
    fn steel_limit_and_group() {
        let mut s = bracket();
        s.capacities[0].r_k_steel = Some(3.0);
        s.count = 2;
        let r = check_connector(
            &s,
            &[ConnectorCase {
                name: "c".into(),
                duration: LoadDuration::Instantaneous,
                forces: vec![3.0, -5.0],
            }],
        );
        // Rd = 2 · min(1,1·5/1,3 ; 3/1,0) = 2 · 3 = 6 (oțelul)… 1,1·5/1,3 = 4,23 > 3
        assert!((r.cases[0].checks[0].utilization - 0.5).abs() < 1e-9);
        // forța negativă (în sens opus) nu încarcă direcția
        assert_eq!(r.cases[0].checks[1].utilization, 0.0);
    }
}
