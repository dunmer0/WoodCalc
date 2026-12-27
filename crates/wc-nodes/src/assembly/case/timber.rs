//! Verificările pieselor de lemn ale unei ipoteze: tijele, cedările fragile, capătul care
//! apasă pe placă și secțiunea netă.

use crate::brittle::{block_shear, row_shear, splitting};
use crate::node::closest_pair;
use wc_connections::axial::axial_capacity;
use wc_connections::fastener::FastenerKind;
use wc_connections::spacing::min_spacing;
use wc_materials::coefficients::{gamma_m, GAMMA_M_CONNECTIONS};

use super::*;

/// Cedările fragile ale lemnului: despicarea (EC5 8.1.4) și ruperea în bloc (Anexa A).
/// `on_timber` = forța laterală a fiecărei tije pe lemn [N].
fn brittle_checks(
    sp: &AssemblySpec,
    pr: &Prepared,
    mi: usize,
    on_timber: &[V3],
    kmod: f64,
    out: &mut Vec<CheckResult>,
) {
    /// Sub atât [N] forța e zgomot numeric
    const NOISE: f64 = 1.0;
    let m = &sp.members[mi];
    let (e, nh, bd) = pr.mframes[mi];
    let props = m.material.props();
    // tijele piesei pe grupuri, cu fața străpunsă: direcția y a feței și lățimea piesei ⟂ pe ea
    struct Set {
        fx: Vec<usize>,
        on_b: bool,
        s: (f64, f64),
    }
    let mut sets: Vec<Set> = Vec::new();
    for gi in (0..sp.groups.len()).filter(|&g| sp.groups[g].member == mi) {
        let fx: Vec<usize> = (0..pr.fx.len()).filter(|&i| pr.fx[i].group == gi).collect();
        let Some(&first) = fx.first() else { continue };
        let f0 = &pr.fx[first];
        // fața laterală (y pe h) sau fața de sus / de jos (y pe b)
        let on_b = dot3(f0.nrm, bd).abs() < dot3(f0.nrm, nh).abs();
        let s = fx
            .iter()
            .map(|&i| pr.fx[i].s)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |a, s| {
                (a.0.min(s), a.1.max(s))
            });
        // ruperea în bloc: pe fiecare față, cu forța dusă de tijele ei
        if !m.continuous {
            let n = -fx.iter().map(|&i| dot3(on_timber[i], e)).sum::<f64>();
            let pts: Vec<P2> = fx.iter().map(|&i| [pr.fx[i].s, pr.fx[i].y]).collect();
            if n > NOISE {
                out.extend(block_shear(
                    &f0.js,
                    &pts,
                    n,
                    1.0,
                    wc_common::units::in_n_mm2(props.f_t0_k),
                    wc_common::units::in_n_mm2(props.f_v_k),
                    kmod,
                    format!(
                        "Ruperea în bloc a lemnului din dreptul tijelor ({})",
                        sp.plates[sp.groups[gi].plate].name
                    ),
                ));
                out.extend(row_shear(
                    &f0.js,
                    &pts,
                    n,
                    1.0,
                    wc_common::units::in_n_mm2(props.f_v_k),
                    kmod,
                    format!(
                        "Forfecarea în rând a lemnului din dreptul tijelor ({})",
                        sp.plates[sp.groups[gi].plate].name
                    ),
                ));
            }
        }
        // despicarea: grupurile din același loc (cele două fețe) împing împreună
        let near = |q: &Set| {
            let depth = if on_b { m.b } else { m.h };
            q.on_b == on_b && s.0 - q.s.1 < depth && q.s.0 - s.1 < depth
        };
        let mut joined = Set { fx, on_b, s };
        while let Some(k) = sets.iter().position(near) {
            let q = sets.swap_remove(k);
            joined.s = (joined.s.0.min(q.s.0), joined.s.1.max(q.s.1));
            joined.fx.extend(q.fx);
        }
        sets.push(joined);
    }
    for q in &sets {
        let (dir, depth, width) = if q.on_b {
            (bd, m.b, m.h)
        } else {
            (nh, m.h, m.b)
        };
        let fy: f64 = q.fx.iter().map(|&i| dot3(on_timber[i], dir)).sum();
        if fy.abs() > NOISE {
            out.extend(splitting(
                width,
                depth,
                q.fx.iter().map(|&i| pr.fx[i].y),
                fy,
                if m.continuous { 0.5 } else { 1.0 },
                kmod,
                &m.name,
            ));
        }
    }
}

impl System<'_> {
    /// Verificările unei piese de lemn: tijele ei, cedările fragile, capătul și secțiunea
    /// netă. Al doilea rezultat: utilizarea lemnului din FE, dacă piesa e modelată așa.
    pub(super) fn member_checks(
        &self,
        mi: usize,
        c: &AsmCase,
        st: &State,
        fo: &Forces,
    ) -> (Vec<CheckResult>, Option<Vec<f64>>) {
        let System {
            sp, pr, ref kmods, ..
        } = *self;
        let nm = sp.members.len();
        let q = &st.q;
        let max_slip = fo.max_slip;
        let mut ch: Vec<CheckResult> = Vec::new();
        for (gi, g) in sp.groups.iter().enumerate() {
            if g.member == mi {
                self.group_checks(mi, gi, st, fo, &mut ch);
            }
        }
        brittle_checks(sp, pr, mi, &fo.on_timber, kmods[mi], &mut ch);
        self.end_bearing(mi, &fo.contact_force, &mut ch);
        let nf_ = c.forces.get(mi).map(|f| f.n).unwrap_or(0.0);
        self.net_tension(mi, nf_, &mut ch);
        if max_slip > sp.slip_limit {
            ch.push(CheckResult::new_or_zero(
                "nod",
                "Lunecarea tijelor plasticizate",
                ratio(max_slip, sp.slip_limit),
                vec![v("δ", max_slip, "mm"), v("δu", sp.slip_limit, "mm")],
            ));
        }
        let mut timber_util = None;
        if let Some((ti, t)) = pr.timber.iter().enumerate().find(|x| x.1.member == mi) {
            let base = 6 * nm + pr.timber[..ti].iter().map(|x| x.k.len()).sum::<usize>();
            let (tc, tu) = t.checks(sp, &q[base..base + t.k.len()], kmods[mi]);
            ch.extend(tc);
            timber_util = Some(tu);
        }
        (ch, timber_util)
    }

    /// Tijele unui grup: cea mai solicitată și distanțele minime.
    fn group_checks(
        &self,
        mi: usize,
        gi: usize,
        st: &State,
        fo: &Forces,
        ch: &mut Vec<CheckResult>,
    ) {
        let (sp, pr) = (self.sp, self.pr);
        let g = &sp.groups[gi];
        let nf = pr.fx.len();
        let idx: Vec<usize> = (0..nf).filter(|&i| pr.fx[i].group == gi).collect();
        if idx.is_empty() {
            return;
        }
        let title = format!(
            "{} Ø{} în {} ({})",
            g.fastener.kind.label(),
            g.fastener.d,
            sp.plates[g.plate].name,
            match g.layout {
                AsmLayout::Single => "o tăietură",
                AsmLayout::Through { .. } => "plăci pe ambele fețe",
                AsmLayout::Slot => "placă în fantă",
            }
        );
        let lat_u = self.worst_fastener(mi, gi, &idx, &title, &fo.fres, ch);
        // distanțele (EC5 Tabel 8.2 / 8.4 / 8.5), la unghiul și sensul forței din ipoteză
        let spacing_on = match sp.spacing {
            SpacingCheck::All => true,
            SpacingCheck::Loaded => lat_u >= 0.10,
            SpacingCheck::Off => false,
        };
        if spacing_on {
            self.spacing(mi, gi, &idx, &title, st, &fo.fres, ch);
        }
    }

    /// Capacitatea laterală (+ axială) a tijei celei mai solicitate din grup. Întoarce
    /// utilizarea ei laterală.
    fn worst_fastener(
        &self,
        mi: usize,
        gi: usize,
        idx: &[usize],
        title: &str,
        fres: &[AsmFastenerResult],
        ch: &mut Vec<CheckResult>,
    ) -> f64 {
        let System {
            sp, pr, ref kmods, ..
        } = *self;
        let (m, g) = (&sp.members[mi], &sp.groups[gi]);
        let (e, _, _) = pr.mframes[mi];
        let props = m.material.props();
        let rho_k = wc_common::units::in_kg_m3(props.rho_k);
        let worst = idx
            .iter()
            .copied()
            .max_by(|&a, &b| fres[a].utilization.total_cmp(&fres[b].utilization))
            .unwrap_or(idx[0]);
        let r = &fres[worst];
        let f = &pr.fx[worst];
        let fk = g.fastener.kind;
        let lat_u = r.utilization;
        let mut u = lat_u;
        let mut vals = vec![
            v("F_v,Ed", r.f_lat, "kN"),
            v("α", r.alpha, "°"),
            v("F_v,Rd", r.rd, "kN"),
            v("kmod", kmods[mi], ""),
        ];
        let axial_kind = matches!(
            fk,
            FastenerKind::Screw | FastenerKind::NailRing | FastenerKind::NailSmooth
        ) || (fk == FastenerKind::Bolt && g.layout == AsmLayout::Single);
        if axial_kind && g.layout == AsmLayout::Single {
            let ang = 90.0 - alpha_to(e, f.nrm);
            let fc90 = wc_common::units::in_n_mm2(props.f_c90_k);
            let ax = axial_capacity(&g.fastener, rho_k, 2000.0, f.t_pen, 1e3, ang, fc90);
            let rax = (kmods[mi] * ax.f_ax_rk / GAMMA_M_CONNECTIONS).min(ax.steel_rd);
            let fax_max = idx.iter().map(|&i| fres[i].f_ax).fold(0.0, f64::max);
            let ua = ratio(fax_max * 1000.0, rax);
            u = match fk {
                FastenerKind::NailSmooth => lat_u + ua,
                FastenerKind::Bolt => lat_u.max(ua),
                _ => (lat_u * lat_u + ua * ua).sqrt(),
            };
            vals.push(v("F_ax,Ed", fax_max, "kN"));
            vals.push(v("F_ax,Rd", rax / 1000.0, "kN"));
        }
        ch.push(CheckResult::new_or_zero(
            if axial_kind && g.layout == AsmLayout::Single {
                "EC5 8.2.3, 8.7.3"
            } else {
                "EC5 8.2.3"
            },
            format!("{title}: tija cea mai solicitată"),
            u,
            vals,
        ));
        lat_u
    }

    /// Distanțele minime ale tijelor unui grup (EC5 Tabel 8.2 / 8.4 / 8.5), la unghiul și
    /// sensul forței din ipoteză.
    #[allow(clippy::too_many_arguments)]
    fn spacing(
        &self,
        mi: usize,
        gi: usize,
        idx: &[usize],
        title: &str,
        st: &State,
        fres: &[AsmFastenerResult],
        ch: &mut Vec<CheckResult>,
    ) {
        let System {
            sp, pr, ref pms, ..
        } = *self;
        let (m, g) = (&sp.members[mi], &sp.groups[gi]);
        let (e, _, _) = pr.mframes[mi];
        let rho_k = wc_common::units::in_kg_m3(m.material.props().rho_k);
        let q = &st.q;
        let steel = true;
        let mut req = [0.0f64; 4];
        let mut have = [f64::INFINITY; 4];
        for &i in idx {
            let fi = &pr.fx[i];
            let fl = fres[i].f_lat;
            let alpha = fres[i].alpha;
            let ms = min_spacing(&g.fastener, rho_k, alpha, steel);
            req[0] = req[0].max(ms.a1);
            req[1] = req[1].max(ms.a2);
            // forța tijei pe lemn: opusă celei pe placă
            let d = pm_disp(q, &pms[i][0]);
            let to_end = dot3(d, e) < 0.0 && fl > 1e-6;
            let (_, nh, bd) = pr.mframes[mi];
            let wdir = if dot3(fi.nrm, bd).abs() >= dot3(fi.nrm, nh).abs() {
                nh
            } else {
                bd
            };
            let to_edge = dot3(d, wdir) * fi.y.signum() > 0.0 && fl > 1e-6;
            if !sp.members[mi].continuous {
                req[2] = req[2].max(if to_end { ms.a3_t } else { ms.a3_c });
                have[2] = have[2].min(fi.s);
            }
            req[3] = req[3].max(if to_edge { ms.a4_t } else { ms.a4_c });
            have[3] = have[3].min(fi.face / 2.0 - fi.y.abs());
            for &j in idx {
                if j == i || g.staggered {
                    continue;
                }
                let fj = &pr.fx[j];
                if (fj.y - fi.y).abs() < 1.0 {
                    have[0] = have[0].min((fj.s - fi.s).abs());
                } else {
                    have[1] = have[1].min((fj.y - fi.y).abs());
                }
            }
        }
        let names = ["a1", "a2", "a3", "a4"];
        let mut us = 0.0f64;
        let mut sv = Vec::new();
        for k in 0..4 {
            if have[k].is_finite() {
                us = us.max(ratio(req[k], have[k].max(0.0)));
                sv.push(v(names[k], have[k], "mm"));
                sv.push(v(&format!("{},min", names[k]), req[k], "mm"));
            }
        }
        if g.staggered {
            let pts: Vec<P2> = idx.iter().map(|&i| [pr.fx[i].along, pr.fx[i].y]).collect();
            if let Some((u, pair)) = closest_pair(&pts, req[0], req[1]) {
                us = us.max(u);
                sv.extend(pair);
            }
        }
        if !sv.is_empty() {
            ch.push(CheckResult::new_or_zero(
                "EC5 Tabel 8.2–8.6",
                format!("{title}: distanțe minime"),
                us,
                sv,
            ));
        }
    }

    /// Contactul pe capătul piesei (EC5 6.16).
    fn end_bearing(
        &self,
        mi: usize,
        contact_force: &[(usize, usize, f64)],
        ch: &mut Vec<CheckResult>,
    ) {
        let System {
            sp, pr, ref kmods, ..
        } = *self;
        let m = &sp.members[mi];
        let (e, _, _) = pr.mframes[mi];
        let props = m.material.props();
        let gm_t = gamma_m(m.material.kind());
        for &(cm, cpl, fc) in contact_force {
            if cm != mi || fc <= 0.0 {
                continue;
            }
            let pf = &pr.frames[cpl];
            let theta = alpha_to(e, pf.n);
            let th = theta.to_radians();
            let a = m.b * m.h / th.cos().max(0.1);
            let sigma = fc / a;
            let fc0d = kmods[mi] * wc_common::units::in_n_mm2(props.f_c0_k) / gm_t;
            let fc90d = kmods[mi] * wc_common::units::in_n_mm2(props.f_c90_k) / gm_t;
            let fca = fc0d / (fc0d / fc90d * th.sin().powi(2) + th.cos().powi(2));
            ch.push(CheckResult::new_or_zero(
                "EC5 6.2.2 (6.16)",
                format!("Capătul piesei apasă pe {}", sp.plates[cpl].name),
                ratio(sigma, fca),
                vec![
                    v("F_c", fc / 1000.0, "kN"),
                    v("A", a, "mm²"),
                    v("σc,α,d", sigma, "N/mm²"),
                    v("α", theta, "°"),
                    v("fc,α,d", fca, "N/mm²"),
                ],
            ));
        }
    }

    /// Întinderea pe secțiunea netă (EC5 6.1.2), la forța axială `nf_` [kN] a piesei.
    fn net_tension(&self, mi: usize, nf_: f64, ch: &mut Vec<CheckResult>) {
        let System {
            sp, pr, ref kmods, ..
        } = *self;
        let m = &sp.members[mi];
        let props = m.material.props();
        let gm_t = gamma_m(m.material.kind());
        if nf_ > 0.0 {
            let mut worst = 0.0f64;
            for fi in pr.fx.iter().filter(|f| f.member == mi) {
                let g = &sp.groups[fi.group];
                let hole = match g.fastener.kind {
                    FastenerKind::Bolt => g.fastener.d + 1.0,
                    FastenerKind::Dowel => g.fastener.d,
                    _ if g.fastener.d > 6.0 => g.fastener.d,
                    _ => 0.0,
                };
                let depth = match g.layout {
                    AsmLayout::Single => fi.t_pen,
                    _ => fi.js.member1.t,
                };
                let sec: f64 = pr
                    .fx
                    .iter()
                    .filter(|o| o.member == mi && (o.s - fi.s).abs() < g.fastener.d)
                    .map(|_| hole * depth)
                    .sum();
                let slot = if g.layout == AsmLayout::Slot {
                    (sp.plates[g.plate].t + 2.0) * fi.face
                } else {
                    0.0
                };
                worst = worst.max(sec + slot);
            }
            let an = m.b * m.h - worst;
            let ft = kmods[mi] * wc_common::units::in_n_mm2(props.f_t0_k) / gm_t;
            let s = nf_ * 1000.0 / an.max(1.0);
            ch.push(CheckResult::new_or_zero(
                "EC5 6.1.2",
                "Întinderea pe secțiunea netă",
                ratio(s, ft),
                vec![
                    v("N", nf_, "kN"),
                    v("A_net", an, "mm²"),
                    v("σt,0,d", s, "N/mm²"),
                    v("ft,0,d", ft, "N/mm²"),
                ],
            ));
        }
    }
}
