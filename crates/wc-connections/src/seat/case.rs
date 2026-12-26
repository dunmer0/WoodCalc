//! O ipoteză a căpriorului așezat pe pană: forțele pe contact și pe șuruburi, apoi verificările.

use super::*;
use crate::spacing::MinSpacing;
use wc_materials::{MaterialKind, MaterialProps};

/// Rezemarea, cu tot ce nu depinde de ipoteză.
pub(super) struct Seat<'a> {
    s: &'a SeatSpec,
    g: &'a SeatGeometry,
    /// sin și cos ale pantei
    sa: f64,
    ca: f64,
    /// sin și cos ale înclinării șurubului
    sb: f64,
    cb: f64,
    /// Jumătatea lățimii penei
    half: f64,
    f: &'a Fastener,
    n: f64,
    /// Materialul căpriorului și al penei
    pub pr: MaterialProps,
    pub pp: MaterialProps,
    rho_r: f64,
    rho_p: f64,
    kind_r: MaterialKind,
    kind_p: MaterialKind,
    /// Șurubul ca îmbinare lemn–lemn cu un plan de forfecare
    js: JointSpec,
    pub axial: AxialCapacity,
    /// Decalarea șuruburilor la coamă, față de mijlocul căpriorului
    pub shift: f64,
    /// Distanța șurubului până la marginea căpriorului
    a4: f64,
}

/// Ipoteza: factorii ei și forțele împărțite între contact și șuruburi [kN].
struct Load<'a> {
    q: &'a SeatForces,
    kr: f64,
    kp: f64,
    k_conn: f64,
    /// Împingerea preluată de căpriorul din față, la coamă
    butt: f64,
    /// Împingerea rămasă pe șuruburi
    fh: f64,
    contact: f64,
    lat: f64,
    ax: f64,
}

/// Forța laterală pe un șurub [N], unghiurile ei cu fibrele și capacitatea șurubului.
struct Lateral {
    fx: f64,
    fy: f64,
    fr: f64,
    a1: f64,
    a2: f64,
    f_v_rd: f64,
    u_lat: f64,
}

/// De câte ori e distanța minimă mai mare decât cea existentă.
fn ratio(have: f64, min: f64) -> f64 {
    if have > 0.0 {
        min / have
    } else {
        f64::INFINITY
    }
}

impl<'a> Seat<'a> {
    pub fn new(s: &'a SeatSpec, g: &'a SeatGeometry) -> Self {
        let (sa, ca) = s.slope_deg.to_radians().sin_cos();
        let (sb, cb) = s.tilt_deg.to_radians().sin_cos();
        let half = s.purlin.b / 2.0;
        let f = &s.fastener;
        let n = s.count.max(1) as f64;
        let (pr, pp) = (s.rafter.material.props(), s.purlin.material.props());
        let (rho_r, rho_p) = (in_kg_m3(pr.rho_k), in_kg_m3(pp.rho_k));
        let (kind_r, kind_p) = (s.rafter.material.kind(), s.purlin.material.kind());
        let js = JointSpec {
            joint: JointType::TimberSingle,
            fastener: *f,
            member1: JointMember {
                material: s.rafter.material,
                t: g.l_rafter,
                h: s.rafter.b,
            },
            member2: Some(JointMember {
                material: s.purlin.material,
                t: g.l_purlin.max(1e-6),
                h: s.purlin.b,
            }),
            angle_deg: 90.0,
            both_faces: false,
            rows: s.count.max(1),
            per_row: 1,
            a1: 0.0,
            a2: s.a2,
            a3: g.a3,
            service_class: s.service_class,
            seismic: false,
            member2_end: false,
            skip_spacing: true,
            strap: None,
            end_tearing: false,
        };
        // axa șurubului e perpendiculară pe fibrele penei, oricât ar fi de înclinat
        let axial = crate::axial::axial_capacity(
            f,
            rho_p,
            rho_r,
            g.l_purlin,
            g.l_rafter,
            90.0,
            in_n_mm2(pr.f_c90_k),
        );
        // doi căpriori la coamă: șuruburile lor se încrucișează în pană, deci se decalează pe lățime
        let shift = if s.position == SeatPosition::Ridge && g.tip_u < f.d {
            1.5 * f.d
        } else {
            0.0
        };
        let a4 = (s.rafter.b - (n - 1.0) * s.a2) / 2.0 - shift;
        Seat {
            s,
            g,
            sa,
            ca,
            sb,
            cb,
            half,
            f,
            n,
            pr,
            pp,
            rho_r,
            rho_p,
            kind_r,
            kind_p,
            js,
            axial,
            shift,
            a4,
        }
    }

    pub fn case(&self, c: &SeatCase) -> SeatCaseResult {
        let s = self.s;
        let l = self.load(c);
        let mut checks = Vec::new();
        if let Some(a) = s.anchor.as_ref().filter(|_| l.q.fv < -1e-9) {
            checks.extend(anchor_checks(s, a, -l.q.fv, l.k_conn));
        }
        self.bearing(&l, &mut checks);
        let lt = self.screws(&l, &mut checks);
        self.purlin_split(&l, &mut checks);
        self.spacing(&l, &lt, &mut checks);
        self.notch(&l, &mut checks);
        // distanțele minime nu depind de forțe: intră în total, nu în utilizarea ipotezei
        let max = checks
            .iter()
            .filter(|x| x.title != SPACING)
            .map(|x| x.utilization)
            .fold(0.0, f64::max);
        SeatCaseResult {
            name: c.name.clone(),
            forces: *l.q,
            contact: l.contact,
            lateral: lt.fr / 1000.0,
            axial: l.ax / self.n,
            checks,
            max_utilization: max,
        }
    }

    /// Echilibrul fără frecare: contactul duce apăsarea, șuruburile împingerea și ridicarea.
    fn load<'c>(&self, c: &'c SeatCase) -> Load<'c> {
        let Seat {
            s,
            sb,
            cb,
            kind_r,
            kind_p,
            ..
        } = *self;
        let q = &c.forces;
        let kr = k_mod(kind_r, s.service_class, c.duration);
        let kp = k_mod(kind_p, s.service_class, c.duration);
        let k_conn = kr.min(kp) / GAMMA_M_CONNECTIONS;
        // la coamă căpriorii se împing unul în altul
        let butt = if s.position == SeatPosition::Ridge {
            (-q.fh).min(-q.fh_mate).max(0.0)
        } else {
            0.0
        };
        let fh = q.fh + butt;
        let press = q.fv - fh * sb / cb;
        let (contact, lat, ax) = if press >= 0.0 {
            (press, fh / cb, 0.0)
        } else if s.anchor.is_some() {
            // plăcuțele duc ridicarea; șurubul rămâne cu împingerea
            (0.0, fh * cb, (fh * sb).max(0.0))
        } else {
            (0.0, fh * cb + q.fv * sb, fh * sb - q.fv * cb)
        };
        Load {
            q,
            kr,
            kp,
            k_conn,
            butt,
            fh,
            contact,
            lat,
            ax,
        }
    }

    /// Compresiunea pe crestătură (pana ⊥ fibre, căpriorul oblic) și între căpriori la coamă.
    fn bearing(&self, l: &Load, checks: &mut Vec<CheckResult>) {
        let Seat {
            s,
            g,
            ca,
            pp,
            kind_r,
            kind_p,
            ..
        } = *self;
        let Load {
            kr,
            kp,
            butt,
            contact,
            ..
        } = *l;
        let sigma_n = contact * 1000.0;
        let ext = s.rafter.b.min(30.0);
        let a_ef = (s.rafter.b + 2.0 * ext) * g.seat;
        let fc90 = kp * in_n_mm2(pp.f_c90_k) / gamma_m(kind_p);
        let sp = sigma_n / a_ef;
        checks.push(CheckResult::new_or_zero(
            "EC5 6.1.5 (6.3)",
            "Compresiunea penei sub căprior, ⊥ fibre",
            sp / (s.k_c90 * fc90),
            vec![
                v("Fc", contact, "kN"),
                v("A_ef", a_ef, "mm²"),
                v("σc,90,d", sp, "N/mm²"),
                v("kc,90", s.k_c90, ""),
                v("fc,90,d", fc90, "N/mm²"),
            ],
        ));
        let ang = 90.0 - s.slope_deg;
        let fca = kr * f_c_alpha(s.rafter.material, ang) / gamma_m(kind_r);
        let sr = sigma_n / (s.rafter.b * g.seat);
        checks.push(CheckResult::new_or_zero(
            "EC5 6.2.2 (6.16)",
            "Compresiunea căpriorului pe crestătură, oblic",
            sr / fca,
            vec![
                v("s", g.seat, "mm"),
                v("σc,α,d", sr, "N/mm²"),
                v("fc,α,d", fca, "N/mm²"),
                v("α", ang, "°"),
            ],
        ));
        if butt > 0.0 {
            let fcb = kr * f_c_alpha(s.rafter.material, s.slope_deg) / gamma_m(kind_r);
            let sb = butt * 1000.0 / (s.rafter.b * g.h_ef / ca);
            checks.push(CheckResult::new_or_zero(
                "EC5 6.2.2 (6.16)",
                "Contactul dintre căpriori la coamă",
                sb / fcb,
                vec![
                    v("H", butt, "kN"),
                    v("σc,α,d", sb, "N/mm²"),
                    v("fc,α,d", fcb, "N/mm²"),
                ],
            ));
        }
    }

    /// Șuruburile: forfecare, smulgere și interacțiunea lor.
    fn screws(&self, l: &Load, checks: &mut Vec<CheckResult>) -> Lateral {
        let Seat {
            s,
            g,
            f,
            n,
            ref js,
            ref axial,
            ..
        } = *self;
        let Load {
            q, k_conn, lat, ax, ..
        } = *l;
        // șuruburile: lateral
        let fx = lat.abs() * 1000.0 / n;
        let fy = q.fl.abs() * 1000.0 / n;
        let fr = fx.hypot(fy);
        let a1 = fy.atan2(fx).to_degrees();
        let a2 = 90.0 - a1;
        let sh = fastener_shear(js, a1, a2);
        let kef = k_ef(f, s.count.max(1), s.a2, a2);
        let f_v_rd = k_conn * sh.cap.f_v_rk * kef;
        let u_lat = if fr <= 1e-9 { 0.0 } else { fr / f_v_rd };
        checks.push(CheckResult::new_or_zero(
            "EC5 8.2 (8.6)",
            "Șurubul la forfecare (împingerea căpriorului)",
            u_lat,
            vec![
                v("F_v,Ed", fr / 1000.0, "kN"),
                v("α1", a1, "°"),
                v("α2", a2, "°"),
                v("t1", g.l_rafter, "mm"),
                v("t2", g.l_purlin, "mm"),
                v("Fv,Rk", sh.cap.f_v_rk / 1000.0, "kN"),
                v("nef/n", kef, ""),
                v("Fv,Rd", f_v_rd / 1000.0, "kN"),
            ],
        ));
        // axial
        let fa = ax * 1000.0 / n;
        let u_ax = if fa > 1e-9 {
            let rd = k_conn * axial.f_ax_rk * n.powf(-0.1);
            checks.push(CheckResult::new_or_zero(
                axial.reference.as_str(),
                "Smulgerea șurubului (ridicarea din vânt)",
                fa / rd,
                vec![
                    v("F_ax,Ed", fa / 1000.0, "kN"),
                    v("Fax,Rk", axial.f_ax_rk / 1000.0, "kN"),
                    v("nef/n", n.powf(-0.1), ""),
                    v("Fax,Rd", rd / 1000.0, "kN"),
                ],
            ));
            checks.push(CheckResult::new_or_zero(
                "SR EN 1993-1-8 Tabel 3.4",
                "Ruperea șurubului la întindere",
                fa / axial.steel_rd,
                vec![
                    v("F_t,Ed", fa / 1000.0, "kN"),
                    v("F_t,Rd", axial.steel_rd / 1000.0, "kN"),
                ],
            ));
            fa / rd
        } else {
            0.0
        };
        if u_ax > 0.0 && u_lat > 0.0 {
            checks.push(CheckResult::new(
                "EC5 8.3.3 (8.29) / 8.7.3",
                "Interacțiune axial + lateral",
                u_ax * u_ax + u_lat * u_lat,
                vec![],
            ));
        }
        Lateral {
            fx,
            fy,
            fr,
            a1,
            a2,
            f_v_rd,
            u_lat,
        }
    }

    /// Despicarea penei la împingerea laterală.
    fn purlin_split(&self, l: &Load, checks: &mut Vec<CheckResult>) {
        let Seat { s, g, cb, half, .. } = *self;
        let Load {
            k_conn, fh, lat, ..
        } = *l;
        if lat.abs() > 1e-9 {
            let edge = if fh >= 0.0 {
                half - s.screw_u
            } else {
                half + s.screw_u
            };
            let he = edge.min(s.purlin.b * 0.999).max(1.0);
            let b_ef = g.tip_z.min(s.purlin.h);
            let rd = k_conn * 14.0 * b_ef * (he / (1.0 - he / s.purlin.b)).sqrt() / 1000.0;
            let ed = (lat * cb).abs() / 2.0;
            checks.push(CheckResult::new_or_zero(
                "EC5 8.1.4 (8.4)",
                "Despicarea penei (forță ⊥ fibre)",
                ed / rd,
                vec![
                    v("F_v,Ed", ed, "kN"),
                    v("he", he, "mm"),
                    v("h", s.purlin.b, "mm"),
                    v("b", b_ef, "mm"),
                    v("F90,Rd", rd, "kN"),
                ],
            ));
        }
    }

    /// Distanțele șurubului: minimele nesolicitate sunt obligatorii; spre un capăt sau o margine
    /// solicitată mai apropiate decât minimul lor, capacitatea scade proporțional.
    fn spacing(&self, l: &Load, lt: &Lateral, checks: &mut Vec<CheckResult>) {
        let Seat {
            s,
            g,
            f,
            rho_r,
            rho_p,
            a4,
            ..
        } = *self;
        let mr = screw_spacing(f, rho_r, lt.a1);
        let mp = screw_spacing(f, rho_p, lt.a2);
        let mut need = vec![
            ("a4,căprior", a4, mr.a4_c),
            ("a4,pană ext.", g.edge_out, mp.a4_c),
            ("a4,pană int.", g.edge_in, mp.a4_c),
        ];
        if s.position != SeatPosition::Over {
            need.push(("a3,căprior", g.a3, mr.a3_c));
        }
        if s.count > 1 {
            need.push(("a2", s.a2, mr.a2.max(mp.a1)));
        }
        checks.push(CheckResult::new(
            mr.table,
            SPACING,
            need.iter().map(|x| ratio(x.1, x.2)).fold(0.0, f64::max),
            need.iter()
                .flat_map(|&(name, have, min)| {
                    [v(name, have, "mm"), v(&format!("{name},min"), min, "mm")]
                })
                .collect(),
        ));
        if lt.u_lat > 0.0 {
            self.loaded_edge(l.fh, lt, &mr, &mp, checks);
        }
    }

    /// Capătul sau marginea solicitată cea mai apropiată: capacitatea redusă în raportul distanțelor.
    fn loaded_edge(
        &self,
        fh: f64,
        lt: &Lateral,
        mr: &MinSpacing,
        mp: &MinSpacing,
        checks: &mut Vec<CheckResult>,
    ) {
        let Seat { s, g, a4, .. } = *self;
        let Lateral { fx, fy, f_v_rd, .. } = *lt;
        let mut near = Vec::new();
        if fy > 1e-9 {
            near.push(("a4,căprior", a4, mr.a4_t, fy));
        }
        if fx > 1e-9 {
            let edge = if fh > 0.0 { g.edge_out } else { g.edge_in };
            near.push(("a4,pană", edge, mp.a4_t, fx));
            // capătul de jos e solicitat când căpriorul e tras spre coamă, cel de sus
            // când e tras spre streașină
            let end = match s.position {
                SeatPosition::Eave => fh < 0.0,
                SeatPosition::Top | SeatPosition::Ridge => fh > 0.0,
                SeatPosition::Over => false,
            };
            if end {
                near.push(("a3,căprior", g.a3, mr.a3_t, fx));
            }
        }
        let worst = near
            .iter()
            .map(|&(name, have, min, force)| {
                let k = (1.0 / ratio(have, min)).min(1.0);
                (name, have, min, k, force / (k * f_v_rd))
            })
            .max_by(|x, y| x.4.total_cmp(&y.4));
        if let Some((name, have, min, k, u)) = worst {
            if k < 1.0 {
                checks.push(CheckResult::new(
                    "EC5 Tabel 8.2, redus proporțional",
                    "Șurubul spre un capăt sau o margine solicitată",
                    u,
                    vec![
                        v(name, have, "mm"),
                        v(&format!("{name},t,min"), min, "mm"),
                        v("k", k, ""),
                        v("k·Fv,Rd", k * f_v_rd / 1000.0, "kN"),
                    ],
                ));
            }
        }
    }

    /// Căpriorul slăbit de crestătură: forfecarea și, peste o pană intermediară, M + N.
    fn notch(&self, l: &Load, checks: &mut Vec<CheckResult>) {
        let Seat {
            s,
            g,
            sa,
            ca,
            pr,
            kind_r,
            ..
        } = *self;
        let Load { q, kr, contact, .. } = *l;
        let fvd = kr * in_n_mm2(pr.f_v_k) / gamma_m(kind_r);
        let (shear, kv, reference) = if s.position == SeatPosition::Over {
            // crestătura e jos, în zona comprimată de momentul de pe reazem: fără k_v
            (q.v1.abs().max(q.v2.abs()), 1.0, "EC5 6.1.7 (6.13)")
        } else {
            let (x, i) = if s.position == SeatPosition::Eave {
                (0.0, if sa > 1e-6 { ca / sa } else { 0.0 })
            } else {
                (g.seat / 2.0 / ca, sa / ca)
            };
            let nk = Notch {
                h_ef: g.h_ef,
                x,
                i,
                opposite: false,
            };
            (
                (contact * ca).max(0.0),
                notch_k_v(&nk, s.rafter.h, kind_r),
                "EC5 6.5.2 (6.60)",
            )
        };
        let b_ef = k_cr(kind_r) * s.rafter.b;
        let tau = 1.5 * shear * 1000.0 / (b_ef * g.h_ef);
        checks.push(CheckResult::new_or_zero(
            reference,
            "Forfecarea căpriorului în dreptul crestăturii",
            tau / (kv * fvd),
            vec![
                v("V", shear, "kN"),
                v("h_ef", g.h_ef, "mm"),
                v("b_ef", b_ef, "mm"),
                v("τd", tau, "N/mm²"),
                v("kv", kv, ""),
                v("fv,d", fvd, "N/mm²"),
            ],
        ));
        if s.position == SeatPosition::Over && (q.m.abs() > 1e-9 || q.n.abs() > 1e-9) {
            let k = kr / gamma_m(kind_r);
            let sm = q.m.abs() * 1e6 / (s.rafter.b * g.h_ef * g.h_ef / 6.0);
            let sn = q.n.abs() * 1000.0 / (s.rafter.b * g.h_ef);
            let fm = k * in_n_mm2(pr.f_m_k);
            let (fnd, r, un) = if q.n >= 0.0 {
                let x = k * in_n_mm2(pr.f_t0_k);
                (x, "EC5 6.2.3 (6.17)", sn / x)
            } else {
                let x = k * in_n_mm2(pr.f_c0_k);
                (x, "EC5 6.2.4 (6.19)", (sn / x).powi(2))
            };
            checks.push(CheckResult::new_or_zero(
                r,
                "Căpriorul slăbit de crestătură, M + N pe reazem",
                un + sm / fm,
                vec![
                    v("M", q.m, "kNm"),
                    v("N", q.n, "kN"),
                    v("h_ef", g.h_ef, "mm"),
                    v("σm,d", sm, "N/mm²"),
                    v("fm,d", fm, "N/mm²"),
                    v("σN,d", sn, "N/mm²"),
                    v("fN,d", fnd, "N/mm²"),
                ],
            ));
        }
    }
}
