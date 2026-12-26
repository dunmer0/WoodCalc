//! Verificările plăcilor unei ipoteze: strivirea găurilor, sudurile și reazemele.

use crate::node::hole_steel;
use crate::steel::{fillet_rd, GAMMA_M0};
use wc_connections::axial::GAMMA_M2;
use wc_connections::fastener::{Fastener, FastenerKind};

use super::*;

/// Subarborii plăcilor: fiecare placă și cele sudate pe ea, în jos.
pub(super) fn subtrees(sp: &AssemblySpec, pr: &Prepared) -> Vec<Vec<usize>> {
    let np = sp.plates.len();
    let mut sub_list: Vec<Vec<usize>> = (0..np).map(|i| vec![i]).collect();
    for &i in pr.order.iter().rev() {
        if let Some(p) = sp.plates[i].parent {
            let v = sub_list[i].clone();
            sub_list[p].extend(v);
        }
    }
    sub_list
}

/// Ce trece direct prin cordoanele plăcii `y`, din câmpul de forțe `field` al grupului de
/// suduri de pe placa cu reperul `pf` (Simpson pe fiecare cordon).
fn passed_through(
    pf: &Frame,
    cords: &[(usize, WLine)],
    y: usize,
    field: &impl Fn(P2) -> V3,
) -> Wrench {
    let mut t = Wrench::default();
    for (_, l) in cords.iter().filter(|x| x.0 == y) {
        let len = (l.b[0] - l.a[0]).hypot(l.b[1] - l.a[1]);
        let mid = [(l.a[0] + l.b[0]) / 2.0, (l.a[1] + l.b[1]) / 2.0];
        for (q, k) in [(l.a, 1.0), (mid, 4.0), (l.b, 1.0)] {
            let fq = field(q);
            let fg = add3(
                add3(scale3(pf.u, fq[0]), scale3(pf.v, fq[1])),
                scale3(pf.n, fq[2]),
            );
            t.add(Wrench::at(scale3(fg, len * k / 6.0), pf.to_global(q)));
        }
    }
    t
}

/// Secțiunea plăcilor la sudura pe placa `p` (von Mises), la forța `fl` și momentul `ml` ale
/// grupului de suduri: pe fiecare placă, fibra cea mai solicitată.
fn weld_sections(
    sp: &AssemblySpec,
    p: usize,
    secs: &[WLine],
    fibers: &[(usize, P2)],
    fl: V3,
    ml: V3,
    steel_checks: &mut Vec<CheckResult>,
) {
    let fyd = sp.f_y / GAMMA_M0;
    let (sf, ok2) = line_field(secs, fl, ml);
    let mut per: Vec<(usize, f64, f64, f64)> = Vec::new();
    for (y, q) in fibers {
        let s3 = sf(*q);
        let vm = (s3[2] * s3[2] + 3.0 * (s3[0] * s3[0] + s3[1] * s3[1])).sqrt();
        match per.iter_mut().find(|x| x.0 == *y) {
            Some(x) if x.1 >= vm => {}
            Some(x) => *x = (*y, vm, s3[2], s3[0].hypot(s3[1])),
            None => per.push((*y, vm, s3[2], s3[0].hypot(s3[1]))),
        }
    }
    for (y, vm, sn, st) in per {
        steel_checks.push(CheckResult::new_or_zero(
            "EN 1993-1-1 6.2.1 (6.1)",
            format!(
                "{}: secțiunea plăcii la sudura pe {}",
                sp.plates[y].name, sp.plates[p].name
            ),
            if ok2 { ratio(vm, fyd) } else { f64::INFINITY },
            vec![
                v("σ", sn, "N/mm²"),
                v("τ", st, "N/mm²"),
                v("σ_vm", vm, "N/mm²"),
                v("fy/γM0", fyd, "N/mm²"),
            ],
        ));
    }
}

impl System<'_> {
    /// Strivirea găurilor din plăci (EN 1993-1-8 Tabel 3.4, k1 = 2,5, αb = min(e/3d0; 1)).
    pub(super) fn hole_bearing(
        &self,
        plate_bearing: &[(usize, f64, P2, f64)],
        steel_checks: &mut Vec<CheckResult>,
    ) {
        let (sp, pr) = (self.sp, self.pr);
        for &i in &pr.order {
            let pl = &sp.plates[i];
            let mut ub = 0.0f64;
            let mut ub_vals = Vec::new();
            for &(pi, f, p, d) in plate_bearing {
                if pi != i {
                    continue;
                }
                let fake = Fastener::new(FastenerKind::Bolt, d, 0.0, 800.0);
                let d0 = hole_steel(&fake);
                let e = edge_dist(&pl.outline, p);
                let ab = (e / (3.0 * d0)).min(1.0);
                let fb = 2.5 * ab * sp.f_u * d * pl.t / GAMMA_M2;
                let u = ratio(f, fb);
                if u > ub {
                    ub = u;
                    ub_vals = vec![
                        v("F_b,Ed", f / 1000.0, "kN"),
                        v("e", e, "mm"),
                        v("d0", d0, "mm"),
                        v("αb", ab, ""),
                        v("F_b,Rd", fb / 1000.0, "kN"),
                    ];
                }
            }
            if !ub_vals.is_empty() {
                steel_checks.push(CheckResult::new_or_zero(
                    "EN 1993-1-8 Tabel 3.4",
                    format!("{}: strivirea găurilor", pl.name),
                    ub,
                    ub_vals,
                ));
            }
        }
    }

    /// Sudurile plăcilor pe plăcile-părinte și secțiunea plăcilor la sudură, cu plăcile
    /// rigide (cu FE, eforturile din plăci și suduri vin din model).
    pub(super) fn weld_checks(
        &self,
        plate_loads: &[Wrench],
        sub_list: &[Vec<usize>],
        notes: &mut Vec<String>,
        steel_checks: &mut Vec<CheckResult>,
    ) {
        let (sp, pr, sh) = (self.sp, self.pr, self.sh);
        let np = sp.plates.len();
        // legătura placă → placă-părinte: grupul de suduri cuprinde cordoanele tuturor plăcilor din
        // subarbore care ating placa-părinte (ex. rigidizările pe placa de bază); partea dusă de
        // ele trece direct și nu mai trece prin sudura lor pe placa de deasupra
        let mut transfer: Vec<Wrench> = vec![Wrench::default(); np];
        for &c in pr.order.iter().filter(|_| sh.is_none()) {
            let Some(p) = sp.plates[c].parent else {
                continue;
            };
            let pf = &pr.frames[p];
            let mut w = Wrench::default();
            for &y in &sub_list[c] {
                w.add(plate_loads[y]);
                w.f = sub3(w.f, transfer[y].f);
                w.m = sub3(w.m, transfer[y].m);
            }
            let mut cords: Vec<(usize, WLine)> = Vec::new();
            let mut secs: Vec<WLine> = Vec::new();
            let mut fibers: Vec<(usize, P2)> = Vec::new();
            let mut lengths = 0.0;
            for &y in &sub_list[c] {
                for (t, wd) in &pr.welds[y] {
                    if *t != p {
                        continue;
                    }
                    cords.extend(wd.cordons.iter().map(|l| (y, *l)));
                    secs.extend(wd.section.iter().copied());
                    fibers.extend(wd.fibers.iter().map(|q| (y, *q)));
                    lengths += wd.length;
                }
            }
            if cords.is_empty() {
                continue;
            }
            let others: Vec<&str> = {
                let mut o: Vec<usize> = cords.iter().map(|x| x.0).filter(|&y| y != c).collect();
                o.sort();
                o.dedup();
                o.iter().map(|&y| sp.plates[y].name.as_str()).collect()
            };
            let fl = pf.comps(w.f);
            let ml = pf.comps(w.moment_about(pf.o));
            let lines: Vec<WLine> = cords.iter().map(|x| x.1).collect();
            let (field, ok) = line_field(&lines, fl, ml);
            let mut uw = 0.0f64;
            let (mut fmax, mut fr_gov, mut a_gov) = (0.0f64, 0.0, 0.0);
            for (y, l) in &cords {
                let fwr = fillet_rd(sp.plates[*y].weld_a, sp.f_u);
                for q in [l.a, l.b] {
                    let f = norm3(field(q));
                    if ratio(f, fwr) >= uw {
                        uw = ratio(f, fwr);
                        fmax = f;
                        fr_gov = fwr;
                        a_gov = sp.plates[*y].weld_a;
                    }
                }
            }
            let lap = pr.welds[c].iter().any(|(t, wd)| *t == p && wd.lap);
            steel_checks.push(CheckResult::new_or_zero(
                "EN 1993-1-8 4.5.3.3",
                format!(
                    "Sudura {}{} pe {} ({})",
                    sp.plates[c].name,
                    if others.is_empty() {
                        String::new()
                    } else {
                        format!(" + {}", others.join(", "))
                    },
                    sp.plates[p].name,
                    if lap {
                        "de jur împrejur"
                    } else {
                        "pe ambele fețe"
                    }
                ),
                if ok { uw } else { f64::INFINITY },
                vec![
                    v("L", lengths, "mm"),
                    v("a", a_gov, "mm"),
                    v("F", norm3(w.f) / 1000.0, "kN"),
                    v("f_w,Ed", fmax, "N/mm"),
                    v("F_w,Rd", fr_gov, "N/mm"),
                ],
            ));
            if !ok {
                notes.push(format!(
                    "Sudura {} pe {} nu poate prelua momentul (cordoane pe o singură linie).",
                    sp.plates[c].name, sp.plates[p].name
                ));
            }
            // ce trece direct prin cordoanele plăcilor de mai jos
            for y in sub_list[c].iter().copied().filter(|&y| y != c) {
                transfer[y].add(passed_through(pf, &cords, y, &field));
            }
            if !secs.is_empty() {
                weld_sections(sp, p, &secs, &fibers, fl, ml, steel_checks);
            }
        }
    }

    /// Reazemele: betonul și ancorele plăcii de bază, și reacțiunea ansamblului.
    pub(super) fn supports(
        &self,
        st: &State,
        root_load: &[Wrench],
        point_loads: &[Vec<(V3, V3)>],
        groups: &mut Vec<(String, Vec<CheckResult>)>,
        notes: &mut Vec<String>,
    ) -> (Wrench, Vec<(P2, f64)>) {
        let System {
            sp,
            pr,
            sh,
            ndof,
            support,
            ref load,
            ..
        } = *self;
        let State {
            ref q,
            ref conc_on,
            ref anch_on,
            ..
        } = *st;
        let mut reaction = Wrench::default();
        let mut bearing_pts: Vec<(P2, f64)> = Vec::new();
        for &i in &pr.order {
            if sp.plates[i].parent.is_some() {
                continue;
            }
            reaction.add(root_load[i]);
            match &sp.anchors {
                Some(a) if sp.anchor_plate == i && sh.is_some_and(|s| !s.anch.is_empty()) => {
                    let s = sh.unwrap();
                    let (ch, pts) = s.base_checks(sp, pr, a, &q[ndof..], conc_on, anch_on);
                    bearing_pts = pts;
                    groups.push((format!("{}: beton și ancore", sp.plates[i].name), ch));
                }
                Some(a) if sp.anchor_plate == i => {
                    let (ch, pts) = base_plate(sp, pr, i, a, &root_load[i], point_loads, notes);
                    bearing_pts = pts;
                    groups.push((format!("{}: beton și ancore", sp.plates[i].name), ch));
                }
                _ if support.is_some() => {}
                _ => notes.push(format!(
                    "{} nu are ancore: e considerată prinsă rigid (reacțiunea în rezultate).",
                    sp.plates[i].name
                )),
            }
        }
        if support.is_some() && sp.anchors.is_none() {
            // reacțiunea = ce trebuie să dea piesa-reazem: minus suma eforturilor aplicate
            reaction = Wrench::default();
            for (i, m) in sp.members.iter().enumerate() {
                let f = [load[6 * i], load[6 * i + 1], load[6 * i + 2]];
                let mm = [load[6 * i + 3], load[6 * i + 4], load[6 * i + 5]];
                let mut w = Wrench::at(f, m.origin);
                w.m = add3(w.m, mm);
                reaction.add(w);
            }
        }
        (reaction, bearing_pts)
    }
}
