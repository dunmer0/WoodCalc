//! Grupul de tije al unei îmbinări și verificările lui la o ipoteză.

use super::*;
use crate::fastener::Fastener;
use wc_common::Value;

/// Grupul de tije, cu tot ce nu depinde de ipoteză.
pub(super) struct Group<'a> {
    s: &'a JointSpec,
    f: &'a Fastener,
    pub ctx: Ctx<'a>,
    pub steel: bool,
    /// Piesa 2, doar la lemn pe lemn
    m2: Option<JointMember>,
    pub planes: usize,
    pub faces: usize,
    pub rows: usize,
    pub per_row: usize,
    /// Tijele de pe o față, respectiv toate
    per_face: usize,
    pub nt: usize,
    pub a4: f64,
    /// Pozițiile tijelor față de centrul grupului și momentul lor polar Σ(x² + y²)
    pos: Vec<(f64, f64)>,
    ip: f64,
    /// Unghiul dintre fibrele celor două piese [rad]
    theta: f64,
}

/// Tija cea mai solicitată, raportat la capacitatea ei (care depinde de unghiul forței).
#[derive(Clone, Copy, Default)]
struct Worst {
    u_lat: f64,
    /// Forța pe tijă [N] și unghiurile ei cu fibrele celor două piese [°]
    fr: f64,
    a1: f64,
    a2: f64,
    fh1: f64,
    fh2: f64,
    /// nef/n
    kef: f64,
    /// Fv,Rd [N]
    rd: f64,
}

const GM: f64 = GAMMA_M_CONNECTIONS;

impl<'a> Group<'a> {
    pub fn new(s: &'a JointSpec) -> Self {
        let f = &s.fastener;
        let steel = s.joint.is_steel();
        let m2 = if steel { None } else { s.member2 };
        let ctx = Ctx::new(s);
        let planes = s.joint.shear_planes();
        let faces = if s.both_faces { 2 } else { 1 };
        let rows = s.rows.max(1);
        let per_row = s.per_row.max(1);
        let per_face = rows * per_row;
        let nt = per_face * faces;
        let a4 = (s.member1.h - (rows as f64 - 1.0) * s.a2) / 2.0;
        let pos = positions(rows, per_row, s.a1, s.a2);
        let ip: f64 = pos.iter().map(|(x, y)| x * x + y * y).sum();
        let theta = s.angle_deg.to_radians();
        Group {
            s,
            f,
            ctx,
            steel,
            m2,
            planes,
            faces,
            rows,
            per_row,
            per_face,
            nt,
            a4,
            pos,
            ip,
            theta,
        }
    }

    /// Verificările de alcătuire: grosimi, pătrundere, tijele din fețe opuse, rândurile pe piesă.
    pub fn geometry(&self, notes: &mut Vec<String>) -> Vec<CheckResult> {
        let Group {
            s,
            f,
            ref ctx,
            m2,
            rows,
            a4,
            ..
        } = *self;
        let (rho1, rho2) = (ctx.rho1, ctx.rho2);
        let mut geometry = Vec::new();
        let d = f.d;
        if f.kind.is_nail() {
            if !f.predrilled {
                for (name, m) in
                    std::iter::once(("piesa 1", s.member1)).chain(m2.map(|m| ("piesa 2", m)))
                {
                    let rho = wc_common::units::in_kg_m3(m.material.props().rho_k);
                    let t_min = (7.0 * d).max((13.0 * d - 30.0) * rho / 400.0);
                    geometry.push(CheckResult::new(
                        "EC5 8.3.1.2(6) (8.18)",
                        format!("Grosimea minimă fără găuri pregătite ({name})"),
                        t_min / m.t.max(1e-9),
                        vec![v("t", m.t, "mm"), v("t_min", t_min, "mm")],
                    ));
                }
                if d > 6.0 || rho1.max(rho2) > 500.0 {
                    notes.push(
                    "EC5 8.3.1.2(2): cuiele cu d > 6 mm sau în lemn cu ρk > 500 kg/m³ se bat în găuri pregătite"
                        .into(),
                );
                }
            }
            let need = if f.kind == FastenerKind::NailSmooth {
                8.0
            } else {
                6.0
            };
            geometry.push(CheckResult::new(
                "EC5 8.3.1.2 / 8.3.2(7)",
                "Pătrunderea în piesa din vârf",
                need * d / ctx.th.t_pen.max(1e-9),
                vec![
                    v("t_pen", ctx.th.t_pen, "mm"),
                    v("t_pen,min", need * d, "mm"),
                ],
            ));
        }
        if s.both_faces
            && matches!(s.joint, JointType::SteelSingle { .. })
            && !matches!(f.kind, FastenerKind::Bolt | FastenerKind::Dowel)
        {
            let (u, reference) = opposite_faces(f, s.member1.t, ctx.th.t_pen);
            geometry.push(CheckResult::new(
                reference,
                "Tijele din cele două fețe nu se lovesc",
                u,
                vec![
                    v("b", s.member1.t, "mm"),
                    v("t_pen", ctx.th.t_pen, "mm"),
                    v("d", d, "mm"),
                ],
            ));
        }
        if a4 <= 0.0 {
            geometry.push(CheckResult::new(
                "EC5 8.5.1",
                "Rândurile încap pe înălțimea piesei 1",
                f64::INFINITY,
                vec![
                    v("h", s.member1.h, "mm"),
                    v("(m−1)·a2", (rows as f64 - 1.0) * s.a2, "mm"),
                ],
            ));
        }
        geometry
    }

    /// NP 005 (4.4): ierarhizarea în îmbinare la α = 0, în gruparea seismică.
    pub fn hierarchy(&self, geometry: &mut Vec<CheckResult>, notes: &mut Vec<String>) {
        let Group { s, ref ctx, .. } = *self;
        let (cap0, _, _) = ctx.shear(0.0, s.angle_deg);
        if s.seismic {
            let u = GAMMA_RD * cap0.ductile / cap0.brittle;
            geometry.push(CheckResult::new(
                "NP 005-2022 4.5.1 (4.4)",
                "Ierarhizare: cedarea ductilă (tija) înaintea celei fragile (lemnul)",
                if u.is_finite() { u } else { 0.0 },
                vec![
                    v("γRd", GAMMA_RD, ""),
                    v("F'v,Rk(d)", cap0.ductile / 1000.0, "kN"),
                    v("F'v,Rk(nd)", cap0.brittle / 1000.0, "kN"),
                ],
            ));
            notes.push(
            "NP 005 4.5.1: în gruparea seismică Fv,Rd(d) = βsd·kmod·Fv,Rk·nf·nt/γM, βsd = 0,8, kmod pentru acțiuni instantanee; tijele din oțel ductil (Anexa E)."
                .into(),
        );
        }
    }

    pub fn case(&self, c: &JointCase) -> JointCaseResult {
        let s = self.s;
        let kmod = k_mod(s.member1.material.kind(), s.service_class, c.duration);
        let mut checks = Vec::new();
        let w = self.worst(c, kmod, &mut checks);
        self.lateral(c, kmod, &w, &mut checks);
        self.axial(c, kmod, w.u_lat, &mut checks);
        self.splitting(c, kmod, &mut checks);
        self.end_tearing(c, kmod, &mut checks);
        self.spacing(w.a1, &mut checks);
        self.strap(c, &mut checks);

        let utilization = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
        JointCaseResult {
            name: c.name.clone(),
            duration: c.duration,
            f_max: w.fr / 1000.0,
            alpha1: w.a1,
            alpha2: w.a2,
            checks,
            utilization,
        }
    }

    /// Forțele pe tije din N, V și M (pe o față) și tija cea mai solicitată.
    fn worst(&self, c: &JointCase, kmod: f64, checks: &mut Vec<CheckResult>) -> Worst {
        let Group {
            s,
            f,
            ref ctx,
            ref pos,
            ip,
            faces,
            per_face,
            per_row,
            planes,
            theta,
            ..
        } = *self;
        let (n, vv, mm) = (
            c.n * 1000.0 / faces as f64,
            c.v * 1000.0 / faces as f64,
            c.m * 1e6 / faces as f64,
        );
        if mm.abs() > 0.0 && ip <= 0.0 {
            checks.push(CheckResult::new(
                "EC5 8.1",
                "Momentul cere cel puțin două tije",
                f64::INFINITY,
                vec![v("M", c.m, "kNm")],
            ));
        }
        let mut worst: Option<Worst> = None;
        for &(x, y) in pos {
            let (fx, fy) = if ip > 0.0 {
                (
                    n / per_face as f64 - mm * y / ip,
                    vv / per_face as f64 + mm * x / ip,
                )
            } else {
                (n / per_face as f64, vv / per_face as f64)
            };
            let fr = fx.hypot(fy);
            let dir = fy.atan2(fx);
            let a1 = grain_angle(dir, 0.0);
            let a2 = grain_angle(dir, theta);
            let (cap, fh1, fh2) = ctx.shear(a1, a2);
            let kef = k_ef(f, per_row, s.a1, a1);
            // NP 005 (4.2): în gruparea seismică, zonele disipative cu βsd
            let beta = if s.seismic && c.seismic { BETA_SD } else { 1.0 };
            let rd = beta * kmod * planes as f64 * cap.f_v_rk * kef / GM;
            let u = if rd > 0.0 {
                fr / rd
            } else if fr > 0.0 {
                f64::INFINITY
            } else {
                0.0
            };
            if worst.is_none_or(|w| u > w.u_lat) {
                worst = Some(Worst {
                    u_lat: u,
                    fr,
                    a1,
                    a2,
                    fh1,
                    fh2,
                    kef,
                    rd,
                });
            }
        }
        worst.unwrap_or_default()
    }

    /// Capacitatea laterală a tijei celei mai solicitate.
    fn lateral(&self, c: &JointCase, kmod: f64, w: &Worst, checks: &mut Vec<CheckResult>) {
        let Group {
            s,
            f,
            ref ctx,
            steel,
            planes,
            ..
        } = *self;
        let Worst {
            u_lat,
            fr,
            a1,
            a2,
            fh1,
            fh2,
            kef,
            rd,
        } = *w;
        let (cap, _, _) = ctx.shear(a1, a2);
        let mut vals = vec![v("F_v,Ed", fr / 1000.0, "kN"), v("α1", a1, "°")];
        if !steel {
            vals.push(v("α2", a2, "°"));
        }
        vals.extend([v("fh,1,k", fh1, "N/mm²")]);
        if !steel {
            vals.push(v("fh,2,k", fh2, "N/mm²"));
        }
        vals.extend([
            v("My,Rk", f.m_y_rk() / 1000.0, "Nm"),
            v("Fv,Rk", cap.f_v_rk / 1000.0, "kN/plan"),
            v("planuri", planes as f64, ""),
            v("nef/n", kef, ""),
            v("kmod", kmod, ""),
            v("γM", GM, ""),
        ]);
        if s.seismic && c.seismic {
            vals.push(v("βsd", BETA_SD, ""));
        }
        vals.push(v("Fv,Rd", rd / 1000.0, "kN"));
        checks.push(CheckResult::new(
            format!(
                "EC5 8.2 ({})",
                cap.modes
                    .iter()
                    .min_by(|a, b| a.value.total_cmp(&b.value))
                    .map(|m| m.name.as_str())
                    .unwrap_or("")
            ),
            "Capacitatea laterală a tijei celei mai solicitate",
            u_lat,
            vals,
        ));
    }

    /// Forța axială din tije: smulgerea, ruperea tijei și interacțiunea cu forța laterală.
    fn axial(&self, c: &JointCase, kmod: f64, u_lat: f64, checks: &mut Vec<CheckResult>) {
        let Group { f, ref ctx, nt, .. } = *self;
        if c.f_ax > 0.0 {
            let fe = c.f_ax * 1000.0 / nt as f64;
            let n_axial = if f.kind == FastenerKind::Screw {
                (nt as f64).powf(0.9) / nt as f64
            } else {
                1.0
            };
            let r_timber = kmod * ctx.axial.f_ax_rk * n_axial / GM;
            let u_ax = if r_timber > 0.0 {
                fe / r_timber
            } else {
                f64::INFINITY
            };
            let mut vals = vec![
                v("F_ax,Ed", fe / 1000.0, "kN"),
                v("Fax,Rk", ctx.axial.f_ax_rk / 1000.0, "kN"),
                v("Fax,Rd", r_timber / 1000.0, "kN"),
            ];
            if n_axial < 1.0 {
                vals.push(v("nef/n", n_axial, ""));
            }
            checks.push(CheckResult::new(
                &ctx.axial.reference,
                if f.kind == FastenerKind::Bolt {
                    "Strivirea lemnului sub șaibă"
                } else {
                    "Smulgerea tijei"
                },
                u_ax,
                vals,
            ));
            if ctx.axial.steel_rd > 0.0 {
                checks.push(CheckResult::new(
                    "SR EN 1993-1-8 Tabel 3.4",
                    "Ruperea tijei la întindere",
                    fe / ctx.axial.steel_rd,
                    vec![
                        v("F_t,Ed", fe / 1000.0, "kN"),
                        v("F_t,Rd", ctx.axial.steel_rd / 1000.0, "kN"),
                    ],
                ));
            }
            // interacțiunea (cuie, șuruburi); la buloane EC5 nu dă o relație de interacțiune
            if f.kind != FastenerKind::Bolt && f.kind != FastenerKind::Dowel {
                let (u, r) = if f.kind == FastenerKind::NailSmooth {
                    (u_ax + u_lat, "EC5 8.3.3 (8.28)")
                } else {
                    (u_ax * u_ax + u_lat * u_lat, "EC5 8.3.3 (8.29) / 8.7.3")
                };
                checks.push(CheckResult::new(
                    r,
                    "Interacțiune axial + lateral",
                    u,
                    vec![],
                ));
            }
        }
    }

    /// Despicarea la forțe înclinate față de fibre (8.1.4).
    fn splitting(&self, c: &JointCase, kmod: f64, checks: &mut Vec<CheckResult>) {
        let Group {
            s,
            m2,
            rows,
            per_row,
            theta,
            ..
        } = *self;
        let split = |b: f64, h: f64, he: f64, f90: f64, name: &str| -> Option<CheckResult> {
            if f90 <= 1e-9 || h <= 0.0 {
                return None;
            }
            let he = he.min(h * 0.999);
            let rk = 14.0 * b * (he / (1.0 - he / h)).sqrt();
            let rdv = kmod * rk / GM;
            Some(CheckResult::new(
                "EC5 8.1.4 (8.4)",
                format!("Despicarea {name} (forță ⊥ fibre)"),
                f90 / rdv,
                vec![
                    v("F_v,Ed", f90 / 1000.0, "kN"),
                    v("he", he, "mm"),
                    v("h", h, "mm"),
                    v("F90,Rd", rdv / 1000.0, "kN"),
                ],
            ))
        };
        let he1 = s.member1.h / 2.0 + (rows as f64 - 1.0) * s.a2 / 2.0;
        // piesa 1: forța ⊥ fibre merge pe o singură parte (piesa se termină în îmbinare)
        if let Some(r) = split(
            s.member1.t,
            s.member1.h,
            he1,
            c.v.abs() * 1000.0,
            "piesei 1",
        ) {
            checks.push(r);
        }
        if let Some(m) = m2 {
            let perp = (-c.n * theta.sin() + c.v * theta.cos()).abs() * 1000.0;
            let ext = (per_row as f64 - 1.0) * s.a1 * theta.sin().abs()
                + (rows as f64 - 1.0) * s.a2 * theta.cos().abs();
            let he2 = m.h / 2.0 + ext / 2.0;
            let share = if s.member2_end { 1.0 } else { 0.5 };
            // la două tăieri piesa centrală preia toată forța; la o tăietură, piesa 2 la fel
            if let Some(r) = split(m.t, m.h, he2, perp * share, "piesei 2") {
                checks.push(r);
            }
        }
    }

    /// Ruperea în bloc / în fișă și forfecarea în rând la capătul piesei 1 (Anexa A): la
    /// îmbinările oțel-lemn, când N întinde piesa (tijele trag lemnul spre capăt).
    fn end_tearing(&self, c: &JointCase, kmod: f64, checks: &mut Vec<CheckResult>) {
        let Group {
            s,
            steel,
            ref pos,
            faces,
            per_row,
            ..
        } = *self;
        if !steel || !s.end_tearing || c.n <= 0.0 {
            return;
        }
        // de la capăt: a3 până la prima tijă din rând
        let x0 = s.a3 + (per_row as f64 - 1.0) * s.a1 / 2.0;
        let pts: Vec<[f64; 2]> = pos.iter().map(|&(x, y)| [x0 + x, y]).collect();
        let p = s.member1.material.props();
        let (ft0, fv) = (
            wc_common::units::in_n_mm2(p.f_t0_k),
            wc_common::units::in_n_mm2(p.f_v_k),
        );
        let n = c.n * 1000.0;
        let f = faces as f64;
        checks.extend(crate::block::block_shear(
            s,
            &pts,
            n,
            f,
            ft0,
            fv,
            kmod,
            "Ruperea în bloc a lemnului de la capătul piesei 1",
        ));
        checks.extend(crate::block::row_shear(
            s,
            &pts,
            n,
            f,
            fv,
            kmod,
            "Forfecarea în rând a lemnului de la capătul piesei 1",
        ));
    }

    /// Distanțele minime în piesa 1, la unghiul forței pe tija cea mai solicitată.
    fn spacing(&self, a1: f64, checks: &mut Vec<CheckResult>) {
        let Group {
            s,
            f,
            steel,
            rows,
            per_row,
            a4,
            ..
        } = *self;
        let rho1 = self.ctx.rho1;
        let ms: MinSpacing = min_spacing(f, rho1, a1, steel);
        let req = [
            ("a1", s.a1, ms.a1, per_row > 1),
            ("a2", s.a2, ms.a2, rows > 1),
            ("a3,t", s.a3, ms.a3_t, true),
            ("a4,t", a4, ms.a4_t, true),
        ];
        let mut u_sp = 0.0f64;
        let mut vals = Vec::new();
        for (name, have, need, used) in req {
            if !used {
                continue;
            }
            u_sp = u_sp.max(need / have.max(1e-9));
            vals.push(v(name, have, "mm"));
            vals.push(v(&format!("{name},min"), need, "mm"));
        }
        if s.skip_spacing {
            checks.push(CheckResult::new(
                "agrement producător (ETA)",
                "Distanțe între găuri date de piesa metalică",
                0.0,
                vec![],
            ));
        } else {
            checks.push(CheckResult::new(
                ms.table,
                "Distanțe minime (piesa 1)",
                u_sp,
                vals,
            ));
        }
    }

    /// Banda metalică la întindere, în secțiunea netă.
    fn strap(&self, c: &JointCase, checks: &mut Vec<CheckResult>) {
        let s = self.s;
        if let Some(st) = &s.strap {
            let f = c.n.hypot(c.v) * 1000.0;
            let rd = st.n_rd();
            checks.push(CheckResult::new(
                "SR EN 1993-1-1 6.2.3",
                "Întinderea benzii metalice (secțiunea netă)",
                if rd > 0.0 { f / rd } else { f64::INFINITY },
                vec![
                    v("F_Ed", f / 1000.0, "kN"),
                    v(
                        "A_net",
                        (st.width - st.holes_across as f64 * st.hole_d) * st.t,
                        "mm²",
                    ),
                    v("N_u,Rd", rd / 1000.0, "kN"),
                ],
            ));
        }
    }

    /// Modulul de alunecare al unei tije pe un plan de forfecare [N/mm].
    pub fn k_ser(&self) -> f64 {
        let p1 = self.s.member1.material.props();
        let p2 = self.m2.map(|m| m.material.props());
        let f = self.f;
        let rho_m1 = wc_common::units::in_kg_m3(p1.rho_mean);
        k_ser(
            f,
            rho_m1,
            p2.map(|p| wc_common::units::in_kg_m3(p.rho_mean)),
        )
    }

    /// Valorile comune tuturor ipotezelor, pentru raport.
    pub fn values(&self, fh1: f64, fh2: f64, ks: f64) -> Vec<Value> {
        let Group {
            f,
            ref ctx,
            steel,
            a4,
            ..
        } = *self;
        let mut values = vec![v("d", f.d, "mm")];
        if f.kind == FastenerKind::Screw {
            values.push(v("d_ef", f.d_ef(), "mm"));
        }
        values.extend([
            v("t1", ctx.th.cfg_t1, "mm"),
            v("t2", ctx.th.cfg_t2, "mm"),
            v("My,Rk", f.m_y_rk() / 1000.0, "Nm"),
            v("fh,1,k", fh1, "N/mm²"),
        ]);
        if !steel {
            values.push(v("fh,2,k", fh2, "N/mm²"));
        }
        values.extend([
            v("Fax,Rk", ctx.axial.f_ax_rk / 1000.0, "kN"),
            v("Kser", ks, "N/mm"),
            v("a4", a4, "mm"),
        ]);
        values
    }
}
