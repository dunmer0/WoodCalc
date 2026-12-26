//! O ipoteză de încărcare a ansamblului: echilibrul pieselor pe arcurile tijelor și pe contacte,
//! eforturile din plăci (element finit) și verificările.

use crate::geometry::P2;
use wc_common::{v, CheckResult};
use wc_connections::joint::fastener_shear;
use wc_connections::spacing::k_ef;
use wc_materials::coefficients::GAMMA_M_CONNECTIONS;

use super::*;

mod steel;
mod system;
mod timber;

/// Matricea 3×6 care dă deplasarea punctului `p` din (t, θ) ale corpului cu referința `o`.
fn tmat(p: V3, o: V3) -> [[f64; 6]; 3] {
    let r = sub3(p, o);
    // d = t + θ × r = t − r × θ
    [
        [1.0, 0.0, 0.0, 0.0, r[2], -r[1]],
        [0.0, 1.0, 0.0, -r[2], 0.0, r[0]],
        [0.0, 0.0, 1.0, r[1], -r[0], 0.0],
    ]
}

/// Arc 3D: rigiditatea laterală (în planul ⟂ n) și axială.
fn spring_k(nrm: V3, k_lat: f64, k_ax: f64) -> [[f64; 3]; 3] {
    let mut k = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let nn = nrm[i] * nrm[j];
            k[i][j] = k_lat * ((if i == j { 1.0 } else { 0.0 }) - nn) + k_ax * nn;
        }
    }
    k
}

fn mat_vec(k: &[[f64; 3]; 3], d: V3) -> V3 {
    [dot3(k[0], d), dot3(k[1], d), dot3(k[2], d)]
}

/// Unghiul 0…90° dintre o direcție și fibre.
fn alpha_to(e: V3, f: V3) -> f64 {
    let n = norm3(f);
    if n < 1e-12 {
        return 0.0;
    }
    (dot3(e, f).abs() / n).clamp(0.0, 1.0).acos().to_degrees()
}

/// Fv,Rd al unei tije (toate planurile) la unghiul α [N], și dacă modul e ductil.
fn lateral_rd(f: &Fx, kef: (usize, f64), alpha: f64, kmod: f64) -> (f64, bool, String) {
    let fs = fastener_shear(&f.js, alpha, 0.0);
    let k = if kef.0 > 1 {
        k_ef(&f.js.fastener, kef.0, kef.1, alpha)
    } else {
        1.0
    };
    let (mode, ductile) = fs
        .cap
        .modes
        .iter()
        .min_by(|a, b| a.value.total_cmp(&b.value))
        .map(|m| (m.name.clone(), m.ductile))
        .unwrap_or_default();
    (
        kmod * fs.planes as f64 * fs.cap.f_v_rk * k / GAMMA_M_CONNECTIONS,
        ductile,
        mode,
    )
}

/// Un punct de contact pe fața de capăt a unei piese.
pub(super) struct Cp {
    member: usize,
    pub(super) plate: usize,
    pub(super) p: V3,
    pub(super) dir: V3,
    k: f64,
}

/// Contactele: 5 × 5 puncte pe fața de capăt, aduse în lungul axei pe fața plăcii.
pub(super) fn contact_points(sp: &AssemblySpec, pr: &Prepared) -> Vec<Cp> {
    let nm = sp.members.len();
    let mut cps: Vec<Cp> = Vec::new();
    for ct in &sp.contacts {
        if ct.member >= nm || ct.plate >= sp.plates.len() {
            continue;
        }
        let m = &sp.members[ct.member];
        let (_, nh, bd) = pr.mframes[ct.member];
        let pf = &pr.frames[ct.plate];
        let side = if pf.local(m.origin)[2] >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let dir = scale3(pf.n, side);
        let n = 5;
        let k = 100.0 * m.b * m.h / (n * n) as f64;
        for i in 0..n {
            for j in 0..n {
                let y = (i as f64 / (n - 1) as f64 - 0.5) * m.h;
                let z = (j as f64 / (n - 1) as f64 - 0.5) * m.b;
                // punctul feței de capăt adus în lungul axei pe fața plăcii (capăt tăiat
                // paralel cu placa)
                let p0 = add3(m.origin, add3(scale3(nh, y), scale3(bd, z)));
                let (e, _, _) = pr.mframes[ct.member];
                let den = dot3(e, pf.n);
                let gap = pf.local(p0)[2] - side * sp.plates[ct.plate].t / 2.0;
                let p = if den.abs() > 0.1 {
                    sub3(p0, scale3(e, gap / den))
                } else {
                    p0
                };
                cps.push(Cp {
                    member: ct.member,
                    plate: ct.plate,
                    p,
                    dir,
                    k,
                });
            }
        }
    }
    cps
}

/// Legăturile unei ipoteze: gradele de libertate, încărcările și deplasările relative ale
/// tijelor și contactelor (piesa minus placa), scrise ca termeni (grad, coeficient 3D).
struct System<'a> {
    sp: &'a AssemblySpec,
    pr: &'a Prepared,
    sh: Option<&'a shellfe::ShellModel>,
    /// Gradele pieselor (6 de fiecare) și ale lemnului în FE.
    ndof: usize,
    /// Toate gradele, cu cele ale oțelului (FE sau corp rigid).
    ntot: usize,
    /// Piesa-reazem, ținută fix.
    support: Option<usize>,
    load: Vec<f64>,
    kmods: Vec<f64>,
    cps: Vec<Cp>,
    /// Termenii fiecărui punct al fiecărei tije.
    pms: Vec<Vec<Vec<(usize, V3)>>>,
    /// Termenii fiecărui contact.
    cpms: Vec<Vec<(usize, V3)>>,
}

/// Starea de echilibru găsită prin iterații.
struct State {
    q: Vec<f64>,
    /// Rigiditatea laterală secantă a tijelor.
    k_lat: Vec<f64>,
    /// Contactele, punctele de beton și ancorele care lucrează.
    active: Vec<bool>,
    conc_on: Vec<bool>,
    anch_on: Vec<bool>,
    /// Pe tijă: Fv,Rd [N], dacă modul e ductil, numele modului, unghiul α.
    caps: Vec<(f64, bool, String, f64)>,
    converged: bool,
    singular: bool,
}

/// Forțele din legături la starea de echilibru.
struct Forces {
    /// Torsorul și forțele punctuale (forță, punct) de pe fiecare placă.
    plate_loads: Vec<Wrench>,
    point_loads: Vec<Vec<(V3, V3)>>,
    fres: Vec<AsmFastenerResult>,
    /// Forța laterală a fiecărei tije pe lemn [N].
    on_timber: Vec<V3>,
    max_slip: f64,
    /// Strivirea găurilor: (placa, forța, punctul în planul plăcii, d).
    plate_bearing: Vec<(usize, f64, P2, f64)>,
    /// Apăsarea capetelor: (piesa, placa, forța).
    contact_force: Vec<(usize, usize, f64)>,
}

/// Deplasarea relativă dată de termenii `pm` la deplasările `q`.
fn pm_disp(q: &[f64], pm: &[(usize, V3)]) -> V3 {
    pm.iter()
        .fold([0.0; 3], |a, &(d, c)| add3(a, scale3(c, q[d])))
}

pub(super) fn run_case(
    sp: &AssemblySpec,
    pr: &Prepared,
    c: &AsmCase,
    notes: &mut Vec<String>,
) -> AsmCaseResult {
    run_case_with(sp, pr, pr.shell.as_ref(), c, notes)
}

/// Ipoteza cu un model FE al oțelului dat (cel elastic sau unul plastificat).
pub(super) fn run_case_with(
    sp: &AssemblySpec,
    pr: &Prepared,
    sh: Option<&shellfe::ShellModel>,
    c: &AsmCase,
    notes: &mut Vec<String>,
) -> AsmCaseResult {
    let sys = System::new(sp, pr, sh, c);
    let st = sys.solve();
    let fo = sys.forces(&st);
    let (nm, ndof) = (sp.members.len(), sys.ndof);
    let q = &st.q;
    let mut groups: Vec<(String, Vec<CheckResult>)> = Vec::new();
    let mechanism = sys.mechanism(&st, fo.max_slip, notes);

    // ---- lemnul și tijele ----
    let mut timber_util: Vec<Vec<f64>> = Vec::new();
    for (mi, m) in sp.members.iter().enumerate() {
        let (ch, tu) = sys.member_checks(mi, c, &st, &fo);
        timber_util.extend(tu);
        if !ch.is_empty() {
            groups.push((m.name.clone(), ch));
        }
    }

    // ---- plăcile și sudurile ----
    let mut steel_checks: Vec<CheckResult> = Vec::new();
    sys.hole_bearing(&fo.plate_bearing, &mut steel_checks);
    let sub_list = steel::subtrees(sp, pr);
    sys.weld_checks(&fo.plate_loads, &sub_list, notes, &mut steel_checks);
    let mut root_load: Vec<Wrench> = vec![Wrench::default(); sp.plates.len()];
    // ce ajunge pe fiecare placă-rădăcină
    for &i in &pr.order {
        if sp.plates[i].parent.is_none() {
            for &y in &sub_list[i] {
                root_load[i].add(fo.plate_loads[y]);
            }
        }
    }
    let mut plate_vm = Vec::new();
    let mut plate_u = Vec::new();
    let mut fe_u = Vec::new();
    let mut fe = FeDigest::default();
    if let Some(s) = sh {
        let u_fe = s.recover(&q[ndof..]);
        plate_u = s.node_disp(&u_fe);
        let (ch, vm, digest) = s.steel_checks(sp, pr, &u_fe);
        steel_checks.extend(ch);
        plate_vm = vm;
        fe_u = u_fe;
        fe = digest;
    }
    if !steel_checks.is_empty() {
        groups.push(("Plăcile și sudurile".into(), steel_checks));
    }

    // ---- reazemele ----
    let (reaction, bearing_pts) =
        sys.supports(&st, &root_load, &fo.point_loads, &mut groups, notes);
    let mut utilization = groups
        .iter()
        .flat_map(|g| g.1.iter().map(|c| c.utilization))
        .fold(0.0, f64::max);
    if mechanism {
        utilization = f64::INFINITY;
        groups.push((
            "Echilibru".into(),
            vec![CheckResult::new_or_zero(
                "nod",
                "Piesele sunt ținute (fără mecanism)",
                f64::INFINITY,
                vec![v("δ", fo.max_slip, "mm")],
            )],
        ));
    }
    AsmCaseResult {
        name: c.name.clone(),
        duration: c.duration,
        groups,
        fasteners: fo.fres,
        reaction: [
            -reaction.f[0] / 1000.0,
            -reaction.f[1] / 1000.0,
            -reaction.f[2] / 1000.0,
            -reaction.m[0] / 1e6,
            -reaction.m[1] / 1e6,
            -reaction.m[2] / 1e6,
        ],
        bearing: bearing_pts,
        converged: st.converged,
        mechanism,
        utilization,
        plate_vm,
        timber_util,
        plate_u,
        member_q: (0..nm)
            .map(|i| std::array::from_fn(|k| q[6 * i + k]))
            .collect(),
        fe_u,
        fe_ef: Vec::new(),
        fe,
        alpha_cr: None,
        plate_buckle: Vec::new(),
    }
}
