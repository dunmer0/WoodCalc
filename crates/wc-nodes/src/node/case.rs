//! O ipoteză de încărcare a nodului: echilibrul pieselor pe arcurile tijelor, eforturile din
//! plăci și verificările.

use crate::body::Body;
use crate::brittle::{block_shear, row_shear, splitting};
use crate::fe::FePlate;
use crate::geometry::{add, chord_length, dot, norm, perp, ray_to_edge, scale, sub, P2};
use crate::perforated::PITCH;
use crate::solver::{solve, Load, Solution, Spring};
use wc_common::utilization;
use wc_common::{v, CheckResult, Value};
use wc_connections::axial::GAMMA_M2;
use wc_connections::spacing::{k_ef, min_spacing};
use wc_connections::FastenerKind;
use wc_materials::coefficients::{gamma_m, k_mod, GAMMA_M_CONNECTIONS};

use super::*;

/// Datele unei ipoteze a nodului, aceleași pentru toți pașii.
#[derive(Clone, Copy)]
struct Case<'a> {
    spec: &'a NodeSpec,
    members: &'a [Member],
    prepared: &'a [Prepared],
    bolts: &'a [BoltInfo],
    bolt_local: &'a [(f64, f64, usize)],
    pieces: &'a [usize],
    outline: &'a [P2],
    bearing: usize,
    c: &'a NodeCase,
}

impl Case<'_> {
    fn kmod(&self, mi: usize) -> f64 {
        k_mod(
            self.spec.members[mi].material.kind(),
            self.spec.service_class,
            self.c.duration,
        )
    }

    /// Arcurile tijelor, cu plafonul plastic dacă se cere, și grupul fiecăruia.
    fn springs(&self) -> (Vec<Spring>, Vec<usize>) {
        let Case {
            spec,
            prepared,
            bolts,
            ..
        } = *self;
        let kmod_of = |mi: usize| self.kmod(mi);
        let mut springs = Vec::with_capacity(bolts.len());
        let mut spring_group = Vec::with_capacity(bolts.len());
        for (gi, pg) in prepared.iter().enumerate() {
            let g = pg.group.clone();
            let kmod = kmod_of(pg.member);
            for &b in &pg.bolts {
                let cap: Option<Box<dyn Fn(P2) -> f64>> = if spec.plastic {
                    let shear = pg.shear.clone();
                    let g = g.clone();
                    let ang_m = spec.members[pg.member].angle_deg;
                    let ang_t = pg.target.map(|t| spec.members[t].angle_deg);
                    Some(Box::new(move |d: P2| {
                        let am = grain_angle(d, ang_m);
                        let at = ang_t.map(|a| grain_angle(d, a)).unwrap_or(0.0);
                        let fs = shear.at(am, at);
                        let ductile = fs
                            .cap
                            .modes
                            .iter()
                            .min_by(|a, b| a.value.total_cmp(&b.value))
                            .map(|m| m.ductile)
                            .unwrap_or(false);
                        if !ductile {
                            return f64::INFINITY;
                        }
                        let kef = k_ef(&g.fastener, g.per_row.max(1), g.a1, am);
                        shear.faces * kmod * fs.planes as f64 * fs.cap.f_v_rk * kef
                            / GAMMA_M_CONNECTIONS
                    }))
                } else {
                    None
                };
                springs.push(Spring {
                    a: pg.member,
                    b: pg.other,
                    p: bolts[b].p,
                    k: pg.k_u,
                    cap,
                });
                spring_group.push(gi);
            }
        }
        (springs, spring_group)
    }

    /// Eforturile pieselor, în afară de piesa-reazem [N, Nmm].
    fn loads(&self) -> Vec<Load> {
        let Case {
            members,
            bearing,
            c,
            ..
        } = *self;
        let mut loads = Vec::new();
        for (mi, m) in members.iter().enumerate() {
            if mi == bearing {
                continue;
            }
            let f = c.forces.get(mi).copied().unwrap_or_default();
            loads.push(Load {
                body: mi,
                f: scale(add(scale(m.e, f.n), scale(m.n, f.v)), 1000.0),
                m: f.m * 1e6,
            });
        }
        loads
    }

    /// Reacțiunea la piesa-reazem: forțele tijelor pe ea, cu semn schimbat.
    fn reaction(&self, springs: &[Spring], sol: &Solution) -> MemberForces {
        let Case {
            members, bearing, ..
        } = *self;
        let mut fb = [0.0; 2];
        let mut mb = 0.0;
        for (si, s) in springs.iter().enumerate() {
            let f = sol.force[si];
            let f_on = if s.a == bearing {
                Some(f)
            } else if s.b == bearing {
                Some(scale(f, -1.0))
            } else {
                None
            };
            if let Some(f) = f_on {
                fb = add(fb, f);
                mb += s.p[0] * f[1] - s.p[1] * f[0];
            }
        }
        // la placa fixă: în axele globale (n pe x, v pe y)
        let (ex, ny) = match members.get(bearing) {
            Some(b) => (b.e, b.n),
            None => ([1.0, 0.0], [0.0, 1.0]),
        };
        MemberForces {
            n: -dot(fb, ex) / 1000.0,
            v: -dot(fb, ny) / 1000.0,
            m: -mb / 1e6,
            p: 0.0,
        }
    }

    /// Forța, capacitatea și modul de cedare ale fiecărei tije.
    fn bolt_results(&self, spring_group: &[usize], sol: &Solution) -> Vec<BoltResult> {
        let Case {
            spec,
            members,
            prepared,
            bolts,
            ..
        } = *self;
        let kmod_of = |mi: usize| self.kmod(mi);
        let mut bolt_res = Vec::with_capacity(bolts.len());
        for (si, &gi) in spring_group.iter().enumerate() {
            let pg = &prepared[gi];
            let g = &pg.group;
            let f = sol.force[si];
            let fa = norm(f);
            let d = if fa > 0.0 {
                scale(f, 1.0 / fa)
            } else {
                members[pg.member].e
            };
            let (rd, am, at, fs, _) = bolt_rd(spec, pg, g, d, kmod_of(pg.member));
            let (mode, ductile) = governing_mode(&fs);
            bolt_res.push(BoltResult {
                f: scale(f, 1e-3),
                f_abs: fa / 1000.0,
                alpha1: am,
                alpha2: at,
                rd: rd / 1000.0,
                utilization: utilization(fa, rd),
                plastic: sol.plastic[si],
                slip: norm(sol.slip[si]),
                mode,
                ductile,
            });
        }
        bolt_res
    }

    /// Echilibrul: nodul-mecanism și colapsul plastic se trec la piesa-reazem. Întoarce dacă
    /// e colaps.
    fn equilibrium(&self, sol: &Solution, member_checks: &mut [MemberChecks]) -> bool {
        let Case { spec, bearing, .. } = *self;
        let nm = self.members.len();
        if sol.mechanism {
            member_checks[bearing.min(nm - 1)].checks.push(CheckResult::new_or_zero(
            "nod",
            "Nodul e mecanism (piesă prinsă cu o singură tijă sau încărcare peste capacitatea plastică)",
            f64::INFINITY,
            vec![],
        ));
        }
        // colaps: tijele plafonate nu echilibrează încărcarea, sau lunecările cresc nemărginit
        let slip_max = sol.slip.iter().map(|d| norm(*d)).fold(0.0, f64::max);
        let collapse = !sol.mechanism
            && (sol.residual > 1e-2
                || (spec.plastic && slip_max > 50.0 * spec.slip_limit.max(1.0)));
        if collapse {
            member_checks[bearing.min(nm - 1)]
                .checks
                .push(CheckResult::new_or_zero(
                    "nod (redistribuire plastică)",
                    "Colaps plastic: tijele ajunse la Fv,Rd nu mai pot echilibra încărcarea",
                    1.0 + sol.residual,
                    vec![
                        v("dezechilibru", sol.residual * 100.0, "%"),
                        v("δ_max", slip_max.min(1e4), "mm"),
                    ],
                ));
        }
        collapse
    }

    /// Placa în elemente finite: tensiunile von Mises pe elemente și în noduri, cu eroarea
    /// estimată ZZ.
    fn plate_fe(
        &self,
        fe: Option<&FePlate>,
        sol: &Solution,
        plate_checks: &mut Vec<CheckResult>,
    ) -> (Vec<f64>, Vec<f64>, f64) {
        let Case {
            spec,
            members,
            prepared,
            bolts,
            ..
        } = *self;
        let nm = members.len();
        let mut plate_vm = Vec::new();
        let mut plate_vm_nodes = Vec::new();
        let mut plate_zz = 0.0;
        if let (Some(fe), Some(p), false) = (fe, &spec.plate, sol.mechanism) {
            let q = &sol.q[nm];
            let u = fe.recover(q);
            let vm = fe.von_mises(&u);
            // zona găurilor (r < d0 de la centru) e informativă: acolo decid strivirea și secțiunea netă
            let near_hole = |t: usize| {
                let c = fe.centroid(t);
                fe.points
                    .iter()
                    .any(|b| (c[0] - b[0]).hypot(c[1] - b[1]) < hole_zone(prepared, bolts, *b))
            };
            let (mut far, mut near) = (0.0f64, 0.0f64);
            for (t, &s) in vm.iter().enumerate() {
                if near_hole(t) {
                    near = near.max(s);
                } else {
                    far = far.max(s);
                }
            }
            // tensiunile netezite (proiecția L²) în noduri și estimatorul de eroare ZZ
            let (nodal, zz) = fe.smoothed(&u);
            let near_node = |p2: [f64; 2]| {
                fe.points
                    .iter()
                    .any(|b| (p2[0] - b[0]).hypot(p2[1] - b[1]) < hole_zone(prepared, bolts, *b))
            };
            let far_nodal = fe
                .mesh
                .nodes
                .iter()
                .zip(&nodal)
                .filter(|(p2, _)| !near_node(**p2))
                .map(|(_, s)| crate::recovery::von_mises(*s))
                .fold(0.0f64, f64::max);
            // estimatorul în afara găurilor, unde se face verificarea (la găuri tensiunea e singulară)
            plate_zz = zz.relative_on(|t| !near_hole(t));
            plate_vm_nodes = nodal
                .iter()
                .map(|s| (crate::recovery::von_mises(*s) * 10.0).round() / 10.0)
                .collect();
            let f_d = p.f_y / GAMMA_M0;
            plate_checks.push(CheckResult::new_or_zero(
                "SR EN 1993-1-1 6.2.1 (6.1), MEF",
                "Placa (elemente finite): tensiunea von Mises în afara găurilor",
                utilization(far, f_d),
                vec![
                    v("σ_vm,max", far, "N/mm²"),
                    v("σ_vm la găuri", near, "N/mm²"),
                    v("fy/γM0", f_d, "N/mm²"),
                    v("ochi", fe.mesh.h, "mm"),
                    v("σ_vm netezit", far_nodal, "N/mm²"),
                    v("eroare ZZ", 100.0 * plate_zz, "%"),
                ],
            ));
            plate_vm = vm.iter().map(|x| (x * 10.0).round() / 10.0).collect();
        }
        (plate_vm, plate_vm_nodes, plate_zz)
    }
}

/// Un grup de tije într-o ipoteză rezolvată.
struct Group<'a> {
    cx: &'a Case<'a>,
    pg: &'a Prepared,
    sol: &'a Solution,
    bolt_res: &'a [BoltResult],
    /// Forțele tijelor pe piesă, în axele ei (în lung, perpendicular).
    fl: Vec<(f64, f64)>,
}

impl<'a> Group<'a> {
    fn new(
        cx: &'a Case<'a>,
        pg: &'a Prepared,
        sol: &'a Solution,
        bolt_res: &'a [BoltResult],
    ) -> Self {
        let mem = &cx.members[pg.member];
        let range = || pg.bolts.iter().copied();
        let fl: Vec<(f64, f64)> = range()
            .map(|b| {
                let ff = sol.force[b];
                (dot(ff, mem.e), dot(ff, mem.n))
            })
            .collect();
        Group {
            cx,
            pg,
            sol,
            bolt_res,
            fl,
        }
    }

    /// Verificările grupului: pe piesa lui în `member_checks`, pe oțel în `plate_checks`.
    fn checks(
        &self,
        collapse: bool,
        steel_bolt: &[bool],
        member_checks: &mut [MemberChecks],
        plate_checks: &mut Vec<CheckResult>,
    ) {
        self.lateral(collapse, member_checks);
        self.spacing(member_checks);
        self.split(member_checks);
        // > 0: piesa trage de nod
        let n_g = -self.fl.iter().map(|x| x.0).sum::<f64>();
        self.net_section(n_g, member_checks);
        self.block(n_g, member_checks);
        self.steel(steel_bolt, plate_checks);
    }

    /// Capacitatea laterală a tijei celei mai solicitate și lunecarea celor plasticizate.
    fn lateral(&self, collapse: bool, member_checks: &mut [MemberChecks]) {
        let Case { spec, .. } = *self.cx;
        let pg = self.pg;
        let sol = self.sol;
        let bolt_res = self.bolt_res;
        let mi = pg.member;
        let kmod = self.cx.kmod(mi);
        let range = || pg.bolts.iter().copied();
        let (_, wb) = range()
            .map(|b| (b, &bolt_res[b]))
            .max_by(|a, b| a.1.utilization.total_cmp(&b.1.utilization))
            .unwrap();
        let mut vals = vec![v("F_v,Ed", wb.f_abs, "kN"), v("α", wb.alpha1, "°")];
        if pg.target.is_some() {
            vals.push(v("α țintă", wb.alpha2, "°"));
        }
        vals.extend([
            v("kmod", kmod, ""),
            v("Fv,Rd", wb.rd, "kN"),
            v("lunecare", wb.slip, "mm"),
        ]);
        let n_pl = range().filter(|&b| sol.plastic[b]).count();
        if n_pl > 0 {
            vals.push(v("tije plastice", n_pl as f64, ""));
        }
        member_checks[mi].checks.push(CheckResult::new_or_zero(
            format!("EC5 8.2 ({})", wb.mode),
            "Capacitatea laterală a tijei celei mai solicitate",
            wb.utilization,
            vals,
        ));
        if spec.plastic && n_pl > 0 && !collapse {
            let s_max = range().map(|b| bolt_res[b].slip).fold(0.0, f64::max);
            member_checks[mi].checks.push(CheckResult::new_or_zero(
                "nod (redistribuire plastică)",
                "Lunecarea tijelor plasticizate",
                s_max / spec.slip_limit.max(1e-9),
                vec![v("δ_max", s_max, "mm"), v("δ_u", spec.slip_limit, "mm")],
            ));
        }
    }

    /// Distanțele minime în piesă, la unghiul fiecărei tije.
    fn spacing(&self, member_checks: &mut [MemberChecks]) {
        let Case {
            spec, bolt_local, ..
        } = *self.cx;
        let pg = self.pg;
        let bolt_res = self.bolt_res;
        let fl = &self.fl;
        let mi = pg.member;
        let m = &spec.members[mi];
        let g = &pg.group;
        let f = &g.fastener;
        let props = m.material.props();
        let rho_k = wc_common::units::in_kg_m3(props.rho_k);
        let rows = g.rows.max(1);
        let per = g.per_row.max(1);
        let mut need = [0.0f64; 4];
        let mut a3_lab = "a3,c";
        let mut a4_lab = "a4,c";
        let y_top = g.offset + (rows as f64 - 1.0) * g.a2 / 2.0;
        let y_bot = g.offset - (rows as f64 - 1.0) * g.a2 / 2.0;
        let a4_top = m.h / 2.0 - y_top;
        let a4_bot = m.h / 2.0 + y_bot;
        let mut a4_have = a4_top.min(a4_bot);
        for (k, &b) in pg.bolts.iter().enumerate() {
            let br = &bolt_res[b];
            let ms = min_spacing(f, rho_k, br.alpha1, pg.steel);
            need[0] = need[0].max(ms.a1);
            need[1] = need[1].max(ms.a2);
            let (fx, fy) = fl[k];
            if !m.continuous && bolt_local[b].2 == 0 {
                // capătul e spre nod (−x): solicitat dacă tija împinge lemnul spre capăt
                if fx < 0.0 {
                    need[2] = need[2].max(ms.a3_t);
                    a3_lab = "a3,t";
                } else {
                    need[2] = need[2].max(ms.a3_c);
                }
            }
            // marginea spre care împinge tija e solicitată
            let (have, loaded) = if fy > 0.0 {
                (a4_top, true)
            } else if fy < 0.0 {
                (a4_bot, true)
            } else {
                (a4_top.min(a4_bot), false)
            };
            let req = if loaded { ms.a4_t } else { ms.a4_c };
            if loaded && req / have.max(1e-9) > need[3] / a4_have.max(1e-9) {
                a4_lab = "a4,t";
                a4_have = have;
            }
            need[3] = need[3].max(req * a4_have.max(1e-9) / have.max(1e-9));
        }
        let ms_table = min_spacing(f, rho_k, 0.0, pg.steel).table;
        let mut vals = Vec::new();
        let mut u_sp = 0.0f64;
        let mut push = |name: &str, have: f64, req: f64, used: bool| {
            if used {
                u_sp = u_sp.max(req / have.max(1e-9));
                vals.push(v(name, have, "mm"));
                vals.push(v(&format!("{name},min"), req, "mm"));
            }
        };
        push("a1", g.a1, need[0], per > 1 && g.points.is_empty());
        push("a2", g.a2, need[1], rows > 1 && g.points.is_empty());
        push(a3_lab, g.a3, need[2], !m.continuous);
        push(a4_lab, a4_have, need[3], true);
        if let Some((u, pair)) = closest_pair(&g.points, need[0], need[1]) {
            u_sp = u_sp.max(u);
            vals.extend(pair);
        }
        member_checks[mi].checks.push(CheckResult::new_or_zero(
            ms_table,
            "Distanțe minime în piesă",
            u_sp,
            vals,
        ));
    }

    /// Despicarea piesei (EC5 8.1.4) și, la lemn pe lemn, a piesei-țintă.
    fn split(&self, member_checks: &mut [MemberChecks]) {
        let Case {
            spec,
            members,
            bolts,
            bolt_local,
            pieces,
            ..
        } = *self.cx;
        let pg = self.pg;
        let sol = self.sol;
        let fl = &self.fl;
        let mi = pg.member;
        let m = &spec.members[mi];
        let kmod = self.cx.kmod(mi);
        let range = || pg.bolts.iter().copied();
        let kmod_of = |mi: usize| self.cx.kmod(mi);
        let b_tot = pg.held.map_or(m.b * pieces[mi] as f64, |h| h.0);
        let fy_sum: f64 = fl.iter().map(|x| x.1).sum();
        if let Some(r) = splitting(
            b_tot,
            m.h,
            range().map(|b| bolt_local[b].1),
            fy_sum,
            if m.continuous { 0.5 } else { 1.0 },
            kmod,
            &m.name,
        ) {
            member_checks[mi].checks.push(r);
        }
        // în piesa-țintă (lemn-lemn)
        if let Some(t) = pg.target {
            let tm = &members[t];
            let tsm = &spec.members[t];
            let fyt: f64 = range().map(|b| -dot(sol.force[b], tm.n)).sum();
            let ys = range().map(|b| tm.local(bolts[b].p).1);
            let b_t = pg.held.map_or(tsm.b * pieces[t] as f64, |h| h.1);
            if let Some(r) = splitting(
                b_t,
                tsm.h,
                ys,
                fyt,
                if tsm.continuous { 0.5 } else { 1.0 },
                kmod_of(t),
                &format!("{} (de la {})", tsm.name, m.name),
            ) {
                member_checks[t].checks.push(r);
            }
        }
    }

    /// Întinderea pe secțiunea netă a piesei, la forța `n_g` [N] cu care trage de nod.
    fn net_section(&self, n_g: f64, member_checks: &mut [MemberChecks]) {
        let Case { spec, pieces, .. } = *self.cx;
        let pg = self.pg;
        let mi = pg.member;
        let m = &spec.members[mi];
        let g = &pg.group;
        let f = &g.fastener;
        let kmod = self.cx.kmod(mi);
        let props = m.material.props();
        let rows = g.rows.max(1);
        let slot = match (&spec.plate, pg.steel) {
            (Some(p), true) if pg.position == Some(PlatePosition::Slot) && !m.split() => p.t + 2.0,
            _ => 0.0,
        };
        if n_g > 0.0 && !m.continuous {
            let d0 = hole_timber(f);
            let width = pg.held.map_or((m.b - slot) * pieces[mi] as f64, |h| h.0);
            let a_net = (m.h - rows as f64 * d0).max(0.0) * width;
            let ft = kmod * wc_common::units::in_n_mm2(props.f_t0_k) / gamma_m(m.material.kind());
            member_checks[mi].checks.push(CheckResult::new_or_zero(
                "EC5 6.1.2, 5.2(3)",
                "Întinderea pe secțiunea netă a piesei",
                utilization(n_g / a_net.max(1e-9), ft),
                vec![
                    v("N", n_g / 1000.0, "kN"),
                    v("A_net", a_net, "mm²"),
                    v("σt,0,d", n_g / a_net.max(1e-9), "N/mm²"),
                    v("ft,0,d", ft, "N/mm²"),
                ],
            ));
        }
    }

    /// Ruperea în bloc (Anexa A): oțel pe lemn, piesă întinsă care se termină în nod.
    fn block(&self, n_g: f64, member_checks: &mut [MemberChecks]) {
        let Case {
            spec, bolt_local, ..
        } = *self.cx;
        let pg = self.pg;
        let mi = pg.member;
        let m = &spec.members[mi];
        let kmod = self.cx.kmod(mi);
        let props = m.material.props();
        let range = || pg.bolts.iter().copied();
        if pg.steel && !m.continuous {
            let pts: Vec<P2> = range()
                .map(|b| {
                    let (x, y, _) = bolt_local[b];
                    [x - m.end - y * m.end_cut_deg.to_radians().tan(), y]
                })
                .collect();
            if let Some(r) = block_shear(
                &pg.shear.spec,
                &pts,
                n_g,
                pg.shear.faces,
                wc_common::units::in_n_mm2(props.f_t0_k),
                wc_common::units::in_n_mm2(props.f_v_k),
                kmod,
                "Ruperea în bloc a lemnului din dreptul tijelor",
            ) {
                member_checks[mi].checks.push(r);
            }
            if let Some(r) = row_shear(
                &pg.shear.spec,
                &pts,
                n_g,
                pg.shear.faces,
                wc_common::units::in_n_mm2(props.f_v_k),
                kmod,
                "Forfecarea în rând a lemnului din dreptul tijelor",
            ) {
                member_checks[mi].checks.push(r);
            }
        }
    }

    /// Oțelul: forfecarea tijei, strivirea găurii în placă și secțiunea plăcii.
    fn steel(&self, steel_bolt: &[bool], plate_checks: &mut Vec<CheckResult>) {
        let (true, Some(p)) = (self.pg.steel, &self.cx.spec.plate) else {
            return;
        };
        let pg = self.pg;
        let g = &pg.group;
        let f = &g.fastener;
        let d0 = hole_steel(f);
        let planes = pg.shear.planes as f64 * pg.shear.faces;
        let n_plates = match pg.position.unwrap_or(p.position) {
            PlatePosition::OuterBoth | PlatePosition::BothFacesSingle => 2.0,
            _ => 1.0,
        };
        self.bolt_shear(planes, plate_checks);
        self.hole_bearing(p, d0, n_plates, steel_bolt, plate_checks);
        self.plate_section(p, d0, n_plates, plate_checks);
    }

    /// Forfecarea tijei, pe plan (buloane și dornuri).
    fn bolt_shear(&self, planes: f64, plate_checks: &mut Vec<CheckResult>) {
        let Case { spec, .. } = *self.cx;
        let pg = self.pg;
        let sol = self.sol;
        let mi = pg.member;
        let m = &spec.members[mi];
        let g = &pg.group;
        let f = &g.fastener;
        let range = || pg.bolts.iter().copied();
        if matches!(f.kind, FastenerKind::Bolt | FastenerKind::Dowel) {
            let a = if f.kind == FastenerKind::Bolt {
                f.tensile_area()
            } else {
                std::f64::consts::PI * f.d * f.d / 4.0
            };
            let fv_rd = 0.6 * f.f_u * a / GAMMA_M2;
            let fmax = range().map(|b| norm(sol.force[b])).fold(0.0, f64::max) / planes;
            plate_checks.push(CheckResult::new_or_zero(
                "SR EN 1993-1-8 Tabel 3.4",
                format!("{}: forfecarea tijei (pe plan)", m.name),
                utilization(fmax, fv_rd),
                vec![
                    v("F_v,Ed", fmax / 1000.0, "kN"),
                    v("A", a, "mm²"),
                    v("F_v,Rd", fv_rd / 1000.0, "kN"),
                ],
            ));
        }
    }

    /// Strivirea în placă, la gaura cea mai defavorabilă.
    fn hole_bearing(
        &self,
        p: &NodePlate,
        d0: f64,
        n_plates: f64,
        steel_bolt: &[bool],
        plate_checks: &mut Vec<CheckResult>,
    ) {
        let Case {
            spec,
            bolts,
            outline,
            ..
        } = *self.cx;
        let pg = self.pg;
        let sol = self.sol;
        let mi = pg.member;
        let m = &spec.members[mi];
        let g = &pg.group;
        let f = &g.fastener;
        let range = || pg.bolts.iter().copied();
        let mut worst: Option<(f64, Vec<Value>)> = None;
        for b in range() {
            let ff = scale(sol.force[b], -1.0); // forța tijei pe placă
            let fa = norm(ff);
            if fa <= 0.0 {
                continue;
            }
            let dd = scale(ff, 1.0 / fa);
            let pp = bolts[b].p;
            let e1 = if outline.len() >= 3 {
                ray_to_edge(outline, pp, dd).unwrap_or(0.0)
            } else {
                3.0 * d0
            };
            let p1 = bolts
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != b && steel_bolt[*i])
                .filter_map(|(_, o)| {
                    let r = sub(o.p, pp);
                    let along = dot(r, dd);
                    (along > 0.0 && dot(r, perp(dd)).abs() < d0).then_some(along)
                })
                .fold(f64::INFINITY, f64::min);
            let e2 = if outline.len() >= 3 {
                let n = perp(dd);
                ray_to_edge(outline, pp, n)
                    .unwrap_or(0.0)
                    .min(ray_to_edge(outline, pp, scale(n, -1.0)).unwrap_or(0.0))
            } else {
                1.5 * d0
            };
            let mut ad = e1 / (3.0 * d0);
            if p1.is_finite() {
                ad = ad.min(p1 / (3.0 * d0) - 0.25);
            }
            let ab = ad.min(f.f_u / p.f_u).clamp(0.0, 1.0);
            let k1 = (2.8 * e2 / d0 - 1.7).clamp(0.0, 2.5);
            let fb_rd = k1 * ab * p.f_u * f.d * p.t / GAMMA_M2;
            let fe = fa / n_plates;
            let u = utilization(fe, fb_rd);
            if worst.as_ref().is_none_or(|w| u > w.0) {
                let mut vals = vec![
                    v("F_b,Ed", fe / 1000.0, "kN"),
                    v("e1", e1, "mm"),
                    v("e2", e2, "mm"),
                ];
                if p1.is_finite() {
                    vals.push(v("p1", p1, "mm"));
                }
                vals.extend([
                    v("d0", d0, "mm"),
                    v("k1", k1, ""),
                    v("αb", ab, ""),
                    v("F_b,Rd", fb_rd / 1000.0, "kN"),
                ]);
                worst = Some((u, vals));
            }
        }
        if let Some((u, vals)) = worst {
            plate_checks.push(CheckResult::new_or_zero(
                "SR EN 1993-1-8 Tabel 3.4",
                format!("{}: strivirea găurii în placă", m.name),
                u,
                vals,
            ));
        }
    }

    /// Secțiunea plăcii în dreptul primei coloane de tije.
    fn plate_section(
        &self,
        p: &NodePlate,
        d0: f64,
        n_plates: f64,
        plate_checks: &mut Vec<CheckResult>,
    ) {
        let Case {
            spec,
            members,
            bolt_local,
            outline,
            ..
        } = *self.cx;
        let pg = self.pg;
        let sol = self.sol;
        let mi = pg.member;
        let m = &spec.members[mi];
        let mem = &members[mi];
        let g = &pg.group;
        let range = || pg.bolts.iter().copied();
        let rows = g.rows.max(1);
        if outline.len() >= 3 {
            let x0 = range()
                .map(|b| bolt_local[b].0)
                .fold(f64::INFINITY, f64::min);
            let x_cut = x0 - 0.0;
            let pc = mem.to_global(x_cut, 0.0);
            let l = chord_length(outline, pc, mem.n);
            let (holes, d0) = match &p.perforated {
                Some(pf) => (l / PITCH, pf.hole_d),
                None => (rows as f64, d0),
            };
            let a_g = l * p.t * n_plates;
            let a_n = (l - holes * d0).max(0.0) * p.t * n_plates;
            let fsum = range().fold([0.0; 2], |acc, b| add(acc, sol.force[b]));
            let ned = norm(fsum);
            let rd = (a_g * p.f_y / GAMMA_M0).min(0.9 * a_n * p.f_u / GAMMA_M2);
            plate_checks.push(CheckResult::new_or_zero(
                "SR EN 1993-1-1 6.2.3",
                format!("{}: secțiunea plăcii la prima coloană de tije", m.name),
                utilization(ned, rd),
                vec![
                    v("F_Ed", ned / 1000.0, "kN"),
                    v("L", l, "mm"),
                    v("A", a_g, "mm²"),
                    v("A_net", a_n, "mm²"),
                    v("N_Rd", rd / 1000.0, "kN"),
                ],
            ));
        }
    }
}

/// Deplasările corpurilor (x, y [mm], rotirea [mrad]); la placa în FE, media punctelor de
/// prindere.
fn displacements(sol: &Solution) -> Vec<[f64; 3]> {
    sol.q
        .iter()
        .map(|q| {
            if q.len() == 3 {
                [q[0], q[1], q[2] * 1000.0]
            } else {
                let m = (q.len() / 2).max(1) as f64;
                let sx: f64 = q.iter().step_by(2).sum();
                let sy: f64 = q.iter().skip(1).step_by(2).sum();
                [sx / m, sy / m, 0.0]
            }
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_case(
    spec: &NodeSpec,
    members: &[Member],
    prepared: &[Prepared],
    bolts: &[BoltInfo],
    bolt_local: &[(f64, f64, usize)],
    pieces: &[usize],
    outline: &[P2],
    bodies: &[&dyn Body],
    bearing: usize,
    c: &NodeCase,
    fe: Option<&FePlate>,
) -> NodeCaseResult {
    let cx = Case {
        spec,
        members,
        prepared,
        bolts,
        bolt_local,
        pieces,
        outline,
        bearing,
        c,
    };
    let nm = members.len();
    let (springs, spring_group) = cx.springs();
    let loads = cx.loads();
    let sol: Solution = solve(
        bodies,
        bearing,
        &springs,
        &loads,
        if spec.plastic { 600 } else { 1 },
    );

    let reaction = cx.reaction(&springs, &sol);
    let bolt_res = cx.bolt_results(&spring_group, &sol);

    // ---------------- verificări pe piese ----------------
    let mut member_checks: Vec<MemberChecks> = (0..nm)
        .map(|mi| MemberChecks {
            member: mi,
            name: spec.members[mi].name.clone(),
            checks: vec![],
            utilization: 0.0,
        })
        .collect();
    let collapse = cx.equilibrium(&sol, &mut member_checks);
    let mut plate_checks = Vec::new();
    let mut steel_bolt = vec![false; bolts.len()];
    for q in prepared.iter().filter(|q| q.steel) {
        for &b in &q.bolts {
            steel_bolt[b] = true;
        }
    }
    for pg in prepared {
        Group::new(&cx, pg, &sol, &bolt_res).checks(
            collapse,
            &steel_bolt,
            &mut member_checks,
            &mut plate_checks,
        );
    }
    let (plate_vm, plate_vm_nodes, plate_zz) = cx.plate_fe(fe, &sol, &mut plate_checks);
    for mc in &mut member_checks {
        mc.utilization = mc.checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
    }
    let utilization = member_checks
        .iter()
        .map(|m| m.utilization)
        .chain(plate_checks.iter().map(|c| c.utilization))
        .fold(0.0, f64::max);
    NodeCaseResult {
        name: c.name.clone(),
        duration: c.duration,
        plastic_bolts: sol.plastic.iter().filter(|p| **p).count(),
        bolts: bolt_res,
        reaction,
        members: member_checks,
        plate: plate_checks,
        displacements: displacements(&sol),
        converged: sol.converged && !collapse,
        mechanism: sol.mechanism,
        plate_vm,
        plate_vm_nodes,
        plate_zz,
        utilization: if sol.mechanism || collapse {
            f64::INFINITY
        } else {
            utilization
        },
    }
}
