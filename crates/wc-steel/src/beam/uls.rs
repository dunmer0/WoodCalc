//! Starea limită ultimă a grinzii metalice: pe fiecare combinație, înfășurătoarea și verificările
//! în secțiuni, ale inimii, la flambaj prin încovoiere-răsucire și la torsiune (profile U).

use super::*;

/// Grinda, cu tot ce nu depinde de combinație.
pub(super) struct Beam<'a> {
    sec: &'a ISection,
    res: &'a SectionResistance,
    l: f64,
    xs: &'a [f64],
    /// Tronsoanele dintre legăturile laterale [m]
    segs: Vec<(f64, f64)>,
    /// Poziția încărcării față de centrul secțiunii, la moment pozitiv [mm]
    zg0: f64,
    /// Inima la reazem și sub o forță din câmp
    pub web_end: Option<WebBearing>,
    pub web_in: Option<WebBearing>,
    /// Brațul sarcinii față de centrul de tăiere, la profilele U care se pot răsuci [mm]
    torsion_e: Option<f64>,
}

/// Verificările cele mai defavorabile, adunate peste combinații.
pub(super) struct Governing {
    pub c_m: Option<SteelCheck>,
    pub c_v: Option<SteelCheck>,
    pub c_mv: Option<SteelCheck>,
    pub c_ltb: Option<SteelCheck>,
    /// Utilizarea cea mai mare la flambaj și tronsoanele combinației ei
    pub ltb_best: (f64, Vec<LtbResult>),
    pub env: Vec<EnvelopePoint>,
    pub c_web: Option<SteelCheck>,
    pub c_web_in: Option<SteelCheck>,
    pub c_web_mv: Option<SteelCheck>,
    pub c_tor: Option<SteelCheck>,
    pub c_tor_v: Option<SteelCheck>,
    pub c_tor_tau: Option<SteelCheck>,
    pub tor_best: Option<ChannelTorsion>,
}

/// Diagramele unei combinații, cu stațiile în care |M| și |V| sunt maxime.
struct Diagrams<'a> {
    c: &'a Combination,
    m: Vec<f64>,
    v: Vec<f64>,
    im: usize,
    iv: usize,
}

impl Governing {
    pub fn new(xs: &[f64]) -> Self {
        Governing {
            c_m: None,
            c_v: None,
            c_mv: None,
            c_ltb: None,
            ltb_best: (-1.0, Vec::new()),
            env: xs
                .iter()
                .map(|&x| EnvelopePoint {
                    x,
                    m_max: 0.0,
                    m_min: 0.0,
                    v_max: 0.0,
                    v_min: 0.0,
                })
                .collect(),
            c_web: None,
            c_web_in: None,
            c_web_mv: None,
            c_tor: None,
            c_tor_v: None,
            c_tor_tau: None,
            tor_best: None,
        }
    }
}

impl<'a> Beam<'a> {
    pub fn new(
        b: &SteelBeam,
        sec: &'a ISection,
        res: &'a SectionResistance,
        xs: &'a [f64],
    ) -> Self {
        let l = b.span;
        let segs: Vec<(f64, f64)> = match b.restraint {
            _ if sec.shape == crate::profiles::Shape::Chs => Vec::new(),
            LateralRestraint::Continuous => Vec::new(),
            LateralRestraint::Ends => vec![(0.0, l)],
            LateralRestraint::Spacing { spacing } => {
                let n = ((l / spacing.max(0.05)).ceil() as usize).max(1);
                (0..n)
                    .map(|i| (l * i as f64 / n as f64, l * (i + 1) as f64 / n as f64))
                    .collect()
            }
        };
        let zg0 = match b.load_position {
            LoadPosition::Top => sec.dims.h / 2.0,
            LoadPosition::Center => 0.0,
            LoadPosition::Bottom => -sec.dims.h / 2.0,
        };
        let web_end = web_bearing(sec, res.fy, b.bearing, true);
        let web_in = web_bearing(sec, res.fy, b.bearing, false);
        let torsion_e = (sec.shape == crate::profiles::Shape::Channel && !b.torsion_restrained)
            .then_some(sec.dims.b / 2.0 - sec.shear_centre);
        Beam {
            sec,
            res,
            l,
            xs,
            segs,
            zg0,
            web_end,
            web_in,
            torsion_e,
        }
    }

    /// O combinație: înfășurătoarea și verificările ei, păstrate dacă sunt mai defavorabile.
    pub fn combination(&self, c: &Combination, eff: &[ActionEffects], gov: &mut Governing) {
        let m = combine(c, eff, |e| &e.m);
        let v = combine(c, eff, |e| &e.v);
        for (i, p) in gov.env.iter_mut().enumerate() {
            p.m_max = p.m_max.max(m[i]);
            p.m_min = p.m_min.min(m[i]);
            p.v_max = p.v_max.max(v[i]);
            p.v_min = p.v_min.min(v[i]);
        }
        let (im, _) = abs_max(&m);
        let (iv, _) = abs_max(&v);
        let d = Diagrams { c, m, v, im, iv };
        self.section(&d, gov);
        self.web(&d, gov);
        self.moment_with_shear(&d, gov);
        let (worst, seg_res) = self.ltb(&d, gov);
        self.torsion(&d, &seg_res, gov);
        if worst > gov.ltb_best.0 {
            gov.ltb_best = (worst, seg_res);
        }
    }

    /// Încovoierea și forfecarea în secțiunile lor cele mai solicitate.
    fn section(&self, d: &Diagrams, gov: &mut Governing) {
        let Beam { res, xs, .. } = *self;
        let Diagrams {
            c,
            ref m,
            ref v,
            im,
            iv,
        } = *d;
        keep_worse(
            &mut gov.c_m,
            check(
                "Încovoiere My",
                "SR EN 1993-1-1 6.2.5",
                m[im].abs(),
                res.mc_rd,
                "kNm",
                &c.name,
                xs[im],
            ),
        );
        keep_worse(
            &mut gov.c_v,
            check(
                "Forfecare Vz",
                "6.2.6",
                v[iv].abs(),
                res.vpl_rd,
                "kN",
                &c.name,
                xs[iv],
            ),
        );
    }

    /// Inima la reazeme (tipul c) și sub forțele din câmp (tipul a).
    fn web(&self, d: &Diagrams, gov: &mut Governing) {
        let Beam { res, l, xs, .. } = *self;
        let Diagrams {
            c, ref m, ref v, ..
        } = *d;
        if let Some(w) = &self.web_end {
            let r_ed = v[0].abs().max(v[v.len() - 1].abs());
            let x = if v[0].abs() >= v[v.len() - 1].abs() {
                0.0
            } else {
                l
            };
            keep_worse(
                &mut gov.c_web,
                check(
                    "Inima la reazem (forță transversală)",
                    "SR EN 1993-1-5 6.2–6.5 (tip c)",
                    r_ed,
                    w.f_rd,
                    "kN",
                    &c.name,
                    x,
                ),
            );
        }
        if let Some(w) = &self.web_in {
            for k in 1..xs.len() {
                if xs[k] - xs[k - 1] < 1e-5 && xs[k] > 1e-3 && xs[k] < l - 1e-3 {
                    let f = (v[k - 1] - v[k]).abs();
                    if f > 1e-6 {
                        keep_worse(
                            &mut gov.c_web_in,
                            check(
                                "Inima sub forța concentrată",
                                "SR EN 1993-1-5 6.2–6.5 (tip a)",
                                f,
                                w.f_rd,
                                "kN",
                                &c.name,
                                xs[k],
                            ),
                        );
                        // EN 1993-1-5 7.2: F/FR + 0,8·M/MR ≤ 1,4
                        let eta = f / w.f_rd + 0.8 * m[k].abs() / res.mc_rd;
                        let mut ch = check(
                            "Forță concentrată + încovoiere",
                            "SR EN 1993-1-5 7.2: η2 + 0,8·η1 ≤ 1,4",
                            eta,
                            1.4,
                            "",
                            &c.name,
                            xs[k],
                        );
                        ch.utilization = eta / 1.4;
                        keep_worse(&mut gov.c_web_mv, ch);
                    }
                }
            }
        }
    }

    /// Încovoierea cu forfecare mare, în toate stațiile.
    fn moment_with_shear(&self, d: &Diagrams, gov: &mut Governing) {
        let Beam { sec, res, xs, .. } = *self;
        let Diagrams {
            c, ref m, ref v, ..
        } = *d;
        for i in 0..xs.len() {
            let (mv, rho) = moment_with_shear(sec, res, v[i]);
            if rho > 0.0 {
                keep_worse(
                    &mut gov.c_mv,
                    check(
                        "Încovoiere cu forfecare",
                        "6.2.8",
                        m[i].abs(),
                        mv,
                        "kNm",
                        &c.name,
                        xs[i],
                    ),
                );
            }
        }
    }

    /// Flambajul prin încovoiere-răsucire pe tronsoane: utilizarea cea mai mare și rezultatele.
    fn ltb(&self, d: &Diagrams, gov: &mut Governing) -> (f64, Vec<LtbResult>) {
        let Beam {
            sec, res, xs, zg0, ..
        } = *self;
        let Diagrams { c, ref m, .. } = *d;
        let mut seg_res = Vec::new();
        let mut worst = 0.0f64;
        for &(a, bb) in &self.segs {
            let at = |f: f64| wc_common::math::interp_xy(xs, m, a + f * (bb - a));
            let in_seg: Vec<f64> = xs
                .iter()
                .zip(m)
                .filter(|(x, _)| **x >= a - 1e-9 && **x <= bb + 1e-9)
                .map(|(_, &mm)| mm)
                .collect();
            let m_ed = in_seg
                .iter()
                .fold(0.0f64, |acc, &x| if x.abs() > acc.abs() { x } else { acc });
            if m_ed.abs() < 1e-9 {
                continue;
            }
            let c1 = crate::ec3::c1_of(m_ed.abs(), at(0.25).abs(), at(0.5).abs(), at(0.75).abs());
            // încărcarea în sus (moment negativ) face talpa de jos comprimată: poziția se inversează
            let zg = if m_ed < 0.0 { -zg0 } else { zg0 };
            let r = ltb(sec, res, bb - a, c1, 0.454, zg, m_ed);
            let u = m_ed.abs() / r.mb_rd;
            if !r.skipped {
                let xm = xs
                    .iter()
                    .zip(m)
                    .filter(|(x, _)| **x >= a - 1e-9 && **x <= bb + 1e-9)
                    .find(|(_, &mm)| (mm - m_ed).abs() < 1e-12)
                    .map_or(a, |(x, _)| *x);
                keep_worse(
                    &mut gov.c_ltb,
                    check(
                        "Flambaj prin încovoiere-răsucire",
                        if sec.shape == crate::profiles::Shape::Channel {
                            "6.3.2.2 (curba d)"
                        } else {
                            "6.3.2.3 (NA: curbe Tab. 6.5, f cu kc)"
                        },
                        m_ed.abs(),
                        r.mb_rd,
                        "kNm",
                        &c.name,
                        xm,
                    ),
                );
            }
            worst = worst.max(u);
            seg_res.push(r);
        }
        (worst, seg_res)
    }

    /// Torsiunea la U: sarcina pe mijlocul tălpii, m = q_echiv · e.
    fn torsion(&self, d: &Diagrams, seg_res: &[LtbResult], gov: &mut Governing) {
        let Beam {
            sec, res, l, xs, ..
        } = *self;
        let Diagrams {
            c,
            ref m,
            ref v,
            im,
            iv,
        } = *d;
        if let Some(e) = self.torsion_e {
            let m_ed = m[im].abs();
            let q_eq = 8.0 * m_ed / (l * l);
            let t = channel_torsion(sec, res, e, q_eq * e / 1000.0, l);
            let m_ref = seg_res
                .iter()
                .filter(|r| !r.skipped)
                .map(|r| r.mb_rd)
                .fold(res.mc_rd, f64::min);
            let u = m_ed / m_ref + t.m_flange / t.m_flange_rd;
            if gov
                .c_tor
                .as_ref()
                .is_none_or(|x: &SteelCheck| u > x.utilization)
            {
                let mut ch = check(
                    "Încovoiere + torsiune (U)",
                    "6.2.1(7) liniar; bimoment cu capete furcă",
                    u,
                    1.0,
                    "",
                    &c.name,
                    xs[im],
                );
                ch.utilization = u;
                gov.c_tor = Some(ch);
                gov.tor_best = Some(t);
            }
            keep_worse(
                &mut gov.c_tor_tau,
                check(
                    "Tensiunea din torsiunea liberă τt (U)",
                    "6.2.7(9): τt,Ed ≤ 1,25·fy/(√3·γM0)",
                    t.tau_t,
                    1.25 * res.fy / 3f64.sqrt() / crate::ec3::GAMMA_M0,
                    "N/mm²",
                    &c.name,
                    0.0,
                ),
            );
            // Vpl,T,Rd = 0 înseamnă că τt depășește singur limita (verificarea de mai sus)
            if t.vpl_t_rd > 0.0 {
                keep_worse(
                    &mut gov.c_tor_v,
                    check(
                        "Forfecare cu torsiune (U)",
                        "6.2.7(9)",
                        v[iv].abs(),
                        t.vpl_t_rd,
                        "kN",
                        &c.name,
                        xs[iv],
                    ),
                );
            }
        }
    }
}
