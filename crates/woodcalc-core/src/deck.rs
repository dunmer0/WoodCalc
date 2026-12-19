//! Grindă de lemn cu placă OSB prinsă cu tije deasupra, lucrând compus ca secțiune T
//! (SR EN 1995-1-1 Anexa B, metoda γ; lățimea activă a plăcii după 9.1.2).
//!
//! - placa intră cu lățimea activă b_ef (0,15·ℓ și 25·h_f peste inimă, cel mult interaxul);
//! - la SLU se folosește K_u = 2/3·K_ser și se verifică atât starea inițială, cât și cea finală
//!   (E/(1+ψ₂·k_def) pe fiecare material, ψ₂ al acțiunii predominante; 1,0 când combinația are
//!   doar acțiuni permanente), pentru că distribuția eforturilor depinde de rigidități
//!   (EC5 2.3.2.2(2));
//! - verificări: placa (tensiunea medie din placă ≤ f_c,d / f_t,d, 9.1.2), dulapul (6.17 /
//!   6.19 cu σ₂ și σ_m,2), forfecarea în dulap (B.9 cu k_cr), forța pe o tijă (B.10 ≤ F_v,Rd);
//! - săgețile: săgeata dulapului singur × EI_dulap / (EI)_ef, cu fluajul pe fiecare material;
//! - placa ține talpa comprimată: fără flambaj lateral cu torsiune.
//!
//! K_ser al tijei se ia cu ρ_m al lemnului (acoperitor față de √(ρ_m,lemn·ρ_m,OSB)).
//! Capacitatea tijei include efectul de frânghie (EC5 8.2.2(2)), cu smulgerea / trecerea capului
//! luate cu ρk al lemnului.

use serde::{Deserialize, Serialize};
use wc_actions::{Action, Combination};
use wc_common::units::{in_kg_m3, in_kn, in_knm, in_mm, in_n_mm2};
use wc_common::{v, CheckResult};
use wc_connections::fastener::Fastener;
use wc_connections::panel::{
    panel_fastener_capacity_rope, panel_fastener_design, panel_fastener_rules,
    PanelFastenerCapacity, PanelKind, Sheathing,
};
use wc_connections::slip::k_ser;
use wc_ec5::jointed::{osb_effective_width, GammaProps, JointedBeam, Layer, Link, SlipState};
use wc_ec5::uls::{design_strengths, DesignStrengths};
use wc_ec5::MemberDesign;
use wc_materials::coefficients::{k_cr, k_def};
use wc_materials::panels::{k_def_osb3, k_mod_osb3, osb3, OsbProps, GAMMA_M_OSB};

/// Placa OSB/3 de deasupra grinzii și prinderea ei.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DeckComposite {
    /// Grosimea plăcii [mm]
    pub t: f64,
    pub fastener: Fastener,
    /// Pasul tijelor în lungul grinzii [mm]; cu `spacing_max`, pasul de la reazeme (s_min)
    pub spacing: f64,
    /// Pasul la mijlocul deschiderii, unde V e mic (s_max ≤ 4·s_min, EC5 B.1.2); pasul variază
    /// după forța tăietoare, iar γ se calculează cu s_ef = 0,75·s_min + 0,25·s_max (9.1.3(3))
    #[serde(default)]
    pub spacing_max: Option<f64>,
    /// Rânduri de tije pe grindă (pasul efectiv = pasul / rânduri)
    #[serde(default = "one")]
    pub rows: usize,
    /// Grindă de margine (placă doar pe o parte, EC5 9.13)
    #[serde(default)]
    pub edge: bool,
}

fn one() -> usize {
    1
}

impl DeckComposite {
    /// s_max folosit (cel puțin s_min, cel mult 4·s_min)
    pub fn s_max(&self) -> f64 {
        self.spacing_max
            .unwrap_or(self.spacing)
            .clamp(self.spacing, 4.0 * self.spacing)
    }
    /// Pasul efectiv pentru γ: 0,75·s_min + 0,25·s_max (EC5 9.1.3(3))
    pub fn s_ef(&self) -> f64 {
        if self.spacing_max.is_some() {
            0.75 * self.spacing + 0.25 * self.s_max()
        } else {
            self.spacing
        }
    }
    /// Pasul în secțiunea cu forța tăietoare |V| din |V|max: s_min la |V|max, s_max la V = 0
    pub fn s_at(&self, v: f64, v_max: f64) -> f64 {
        if v_max <= 0.0 {
            return self.s_max();
        }
        let r = (v.abs() / v_max).clamp(0.0, 1.0);
        self.spacing + (self.s_max() - self.spacing) * (1.0 - r)
    }
}

/// Modelul compus, calculat o dată pe element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeckModel {
    pub deck: DeckComposite,
    pub osb: OsbProps,
    /// Lățimea activă a plăcii [mm]
    pub b_ef: f64,
    /// Deschiderea de calcul ℓ pentru γ [mm]
    pub span: f64,
    /// K_ser pe tijă [N/mm]
    pub k_ser: f64,
    pub beam: JointedBeam,
    /// Proprietățile la SLS, instantaneu și final (ψ = 1)
    pub sls_inst: GammaProps,
    pub sls_fin: GammaProps,
    /// EI al dulapului singur [N·mm²] (E0,mean)
    pub ei_joist: f64,
    pub fastener_capacity: PanelFastenerCapacity,
    pub rules: Vec<CheckResult>,
}

impl DeckModel {
    /// `tributary` = interaxul grinzilor [mm], `spans` = deschiderile [mm].
    pub fn new(
        deck: &DeckComposite,
        member: &MemberDesign,
        tributary: f64,
        spans: &[f64],
    ) -> Result<Self, String> {
        let sc = member.service_class;
        let kdef_osb = k_def_osb3(sc)
            .ok_or("OSB/3 nu se poate folosi în clasa de exploatare 3 (EC5 Tabel 3.1)")?;
        let p = member.material.props();
        let kdef_t = k_def(member.material.kind(), sc);
        let (b, h) = (in_mm(member.section.b), in_mm(member.section.h));
        let lmax = spans.iter().copied().fold(0.0, f64::max);
        let span = if spans.len() > 1 {
            0.8 * spans.iter().copied().fold(f64::INFINITY, f64::min)
        } else {
            lmax
        };
        if span <= 0.0 || deck.spacing <= 0.0 || deck.t <= 0.0 {
            return Err("placa compusă: grosimea, pasul tijelor și deschiderea trebuie > 0".into());
        }
        let osb = osb3(deck.t);
        let b_ef = osb_effective_width(b, tributary.max(b), lmax, deck.t, true, deck.edge);
        let rho_m = in_kg_m3(p.rho_mean);
        let ks = k_ser(&deck.fastener, rho_m, Some(rho_m));
        let rows = deck.rows.max(1) as f64;
        let s_ef = deck.s_ef();
        let beam = JointedBeam {
            top: Some((
                Layer::rect(b_ef, deck.t, osb.e_mean, kdef_osb),
                Link {
                    s: s_ef / rows,
                    k_ser: ks,
                    kdef: JointedBeam::link_kdef(kdef_t, kdef_osb),
                },
            )),
            web: Layer::rect(b, h, in_n_mm2(p.e0_mean), kdef_t),
            bottom: None,
            span,
        };
        let sheathing = Sheathing {
            kind: PanelKind::Osb3,
            t: deck.t,
            rho_k: osb.rho_k,
            fastener: deck.fastener,
        };
        let cap = panel_fastener_capacity_rope(&sheathing, member.material, true);
        let mut rules = panel_fastener_rules(&sheathing, &cap);
        // pasul minim în lungul fibrelor: a1 din Tabel 8.2 (α = 0°), × 0,85 la placă–lemn
        // (EC5 8.3.1.3(1)); se aplică și șuruburilor cu reguli de cuie (8.7.1(4))
        let ms =
            wc_connections::spacing::min_spacing(&deck.fastener, in_kg_m3(p.rho_k), 0.0, false);
        let factor = if deck.fastener.nail_rules() {
            0.85
        } else {
            1.0
        };
        let a1_min = factor * ms.a1;
        rules.push(CheckResult {
            reference: format!("EC5 8.3.1.3, {}", ms.table),
            title: "Pasul minim al tijelor în lungul dulapului".into(),
            utilization: a1_min / deck.spacing.max(1e-9),
            values: vec![v("s_min", deck.spacing, "mm"), v("a1,min", a1_min, "mm")],
        });
        Ok(Self {
            deck: *deck,
            osb,
            b_ef,
            span,
            k_ser: ks,
            sls_inst: beam.props(SlipState::Service, 0.0),
            sls_fin: beam.props(SlipState::Service, 1.0),
            ei_joist: in_n_mm2(p.e0_mean) * b * h * h * h / 12.0,
            beam,
            fastener_capacity: cap,
            rules,
        })
    }

    /// Raportul săgeții grinzii compuse față de dulapul singur, cu fluajul ψ.
    pub fn deflection_ratio(&self, psi: f64) -> f64 {
        self.ei_joist / self.beam.props(SlipState::Service, psi).ei_ef
    }

    /// Verificările SLU într-o secțiune: M [kNm] (pozitiv = fibra de jos întinsă), V [kN].
    pub fn check_section(
        &self,
        member: &MemberDesign,
        m_knm: f64,
        v_kn: f64,
        v_max_kn: f64,
        combination: &Combination,
        actions: &[Action],
    ) -> (DesignStrengths, Vec<CheckResult>) {
        let dur = combination.duration;
        let sc = member.service_class;
        let d = design_strengths(member, dur);
        let psi2 = combination
            .leading
            .and_then(|i| actions.get(i))
            .map_or(1.0, |a| a.kind.psi().psi2);
        let (m, vv) = (m_knm * 1e6, v_kn * 1e3);
        // pasul în secțiune / pasul folosit în γ (forța pe tijă e proporțională cu pasul local)
        let rows = self.deck.rows.max(1) as f64;
        let s_loc = self.deck.s_at(v_kn, v_max_kn) / rows;
        let s_ratio = s_loc * rows / self.deck.s_ef();
        let states = [
            ("t = 0", self.beam.props(SlipState::Ultimate, 0.0)),
            ("t = ∞", self.beam.props(SlipState::Ultimate, psi2)),
        ];
        let kmod_osb = k_mod_osb3(sc, dur).unwrap_or(0.0);
        let f_c_osb = kmod_osb * self.osb.f_c_k / GAMMA_M_OSB;
        let f_t_osb = kmod_osb * self.osb.f_t_k / GAMMA_M_OSB;
        let (ft, fc, fm, fv) = (
            in_n_mm2(d.f_t0_d),
            in_n_mm2(d.f_c0_d),
            in_n_mm2(d.f_m_y_d),
            in_n_mm2(d.f_v_d),
        );
        let kcr = k_cr(member.material.kind());
        let fv_rd =
            panel_fastener_design(&self.fastener_capacity, PanelKind::Osb3, sc, dur).unwrap_or(0.0);
        // pe fiecare verificare: starea cea mai defavorabilă
        let mut best: [(f64, Vec<wc_common::Value>); 4] = Default::default();
        for (name, g) in &states {
            let st = g.stresses(m, vv);
            let s1 = st.sigma[0];
            let (u1, f1) = if s1 <= 0.0 {
                (-s1 / f_c_osb, f_c_osb)
            } else {
                (s1 / f_t_osb, f_t_osb)
            };
            let cand = [
                (
                    u1,
                    vec![
                        v("ψ₂ (fluaj)", if *name == "t = 0" { 0.0 } else { psi2 }, ""),
                        v("γ₁", g.gamma[0], ""),
                        v("σ₁", s1, "N/mm²"),
                        v("f_d (OSB)", f1, "N/mm²"),
                    ],
                ),
                {
                    let (s2, sm) = (st.sigma[1], st.sigma_m[1]);
                    let u = if s2 >= 0.0 {
                        s2 / ft + sm / fm
                    } else {
                        (s2 / fc).powi(2) + sm / fm
                    };
                    (
                        u,
                        vec![
                            v("ψ₂ (fluaj)", if *name == "t = 0" { 0.0 } else { psi2 }, ""),
                            v("σ₂", s2, "N/mm²"),
                            v("σ_m,2", sm, "N/mm²"),
                            v(
                                if s2 >= 0.0 { "f_t,0,d" } else { "f_c,0,d" },
                                if s2 >= 0.0 { ft } else { fc },
                                "N/mm²",
                            ),
                            v("f_m,d", fm, "N/mm²"),
                        ],
                    )
                },
                (
                    st.tau_web / (kcr * fv),
                    vec![
                        v("τ₂,max", st.tau_web, "N/mm²"),
                        v("k_cr", kcr, ""),
                        v("f_v,d", fv, "N/mm²"),
                    ],
                ),
                (
                    if fv_rd > 0.0 {
                        st.f_top * s_ratio / fv_rd
                    } else {
                        f64::INFINITY
                    },
                    vec![
                        v("F₁", st.f_top * s_ratio / 1e3, "kN"),
                        v("s₁ (local)", s_loc, "mm"),
                        v("s_ef (γ)", g.s[0], "mm"),
                        v("F_v,Rd", fv_rd / 1e3, "kN"),
                    ],
                ),
            ];
            for (slot, c) in best.iter_mut().zip(cand) {
                if c.0 >= slot.0 {
                    *slot = c;
                }
            }
        }
        let refs = [
            ("EC5 Anexa B (B.7), 9.1.2", "Placa OSB: tensiunea din placă"),
            (
                "EC5 Anexa B (B.7)/(B.8), 6.2.3/6.2.4",
                "Dulapul: întindere/compresiune + încovoiere",
            ),
            ("EC5 Anexa B (B.9), 6.1.7", "Dulapul: forfecare"),
            ("EC5 Anexa B (B.10), 8.2", "O tijă placă–dulap"),
        ];
        let mut checks: Vec<CheckResult> = refs
            .iter()
            .zip(best)
            .map(|((r, t), (u, mut vals))| {
                vals.push(v("M", m_knm, "kNm"));
                vals.push(v("V", v_kn, "kN"));
                CheckResult {
                    reference: (*r).into(),
                    title: (*t).into(),
                    utilization: u,
                    values: vals,
                }
            })
            .collect();
        checks.extend(self.rules.iter().cloned());
        (d, checks)
    }

    /// Valorile modelului pentru breviar.
    pub fn summary(&self) -> Vec<wc_common::Value> {
        vec![
            v("OSB t", self.deck.t, "mm"),
            v("b_ef", self.b_ef, "mm"),
            v("ℓ (γ)", self.span, "mm"),
            v("K_ser", self.k_ser, "N/mm"),
            v("s_min", self.deck.spacing, "mm"),
            v("s_max", self.deck.s_max(), "mm"),
            v("s_ef", self.beam.top.map_or(0.0, |x| x.1.s), "mm"),
            v("γ₁ (SLS)", self.sls_inst.gamma[0], ""),
            v("(EI)_ef", self.sls_inst.ei_ef / 1e9, "kNm²"),
            v("EI dulap", self.ei_joist / 1e9, "kNm²"),
        ]
    }
}

/// Verificarea SLU completă într-o secțiune, ca raport de element: verificările compuse + cele
/// ale dulapului care rămân valabile (strivirea pe reazem, compresiune/întindere axială).
pub fn deck_member_report(
    model: &DeckModel,
    member: &MemberDesign,
    forces: &wc_ec5::DesignForces,
    v_max_kn: f64,
    combination: &Combination,
    actions: &[Action],
) -> wc_ec5::MemberReport {
    let plain = wc_ec5::check_member(member, forces, combination.duration);
    let (strengths, mut checks) = model.check_section(
        member,
        in_knm(forces.m_y),
        in_kn(forces.v_z),
        v_max_kn,
        combination,
        actions,
    );
    // reazemul rămâne verificat pe dulap
    checks.extend(
        plain
            .checks
            .into_iter()
            .filter(|c| c.reference.starts_with("EC5 6.1.5")),
    );
    let max = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
    wc_ec5::MemberReport {
        duration: combination.duration,
        strengths,
        checks,
        max_utilization: max,
        ok: max <= 1.0 + 1e-9,
    }
}
