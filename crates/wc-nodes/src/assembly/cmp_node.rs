use super::*;
use crate::node::check_node;
use crate::node::tests::{case, truss_node};
use wc_common::CheckResult;
use wc_connections::fastener::{Fastener, FastenerKind};

/// Nodul de fermă: calculul vechi (placă rigidă, în plan) și piesa liberă (rigidă, apoi FE)
/// dau aceleași forțe pe tije; piesa-reazem preia restul.
#[test]
fn truss_node_matches_free_assembly() {
    let ns = truss_node();
    let c = case(20.0);
    let r1 = check_node(&ns, std::slice::from_ref(&c));
    let mut a = node_to_assembly(&ns).unwrap();
    let ac = AsmCase {
        name: "c".into(),
        duration: c.duration,
        forces: node_forces(&ns, &c.forces),
    };
    a.fe = false;
    a.fe_timber = false;
    let r2 = check_assembly(&a, std::slice::from_ref(&ac));
    assert!(
        r2.geometry.iter().all(|g| g.utilization.is_finite()),
        "{:?}",
        r2.geometry
    );
    let c2 = &r2.cases[0];
    assert!(c2.converged && !c2.mechanism, "{c2:?} {:?}", r2.notes);
    let mut f1: Vec<f64> = r1.cases[0].bolts.iter().map(|b| b.f_abs).collect();
    let mut f2: Vec<f64> = c2.fasteners.iter().map(|f| f.f_lat).collect();
    f1.sort_by(|a, b| a.total_cmp(b));
    f2.sort_by(|a, b| a.total_cmp(b));
    assert_eq!(f1.len(), f2.len());
    for (x, y) in f1.iter().zip(&f2) {
        assert!((x - y).abs() < 0.03 * f1.last().unwrap(), "{f1:?} {f2:?}");
    }
    // reacțiunea: 20 kN la 45°
    let rr = c2.reaction;
    assert!((rr[0].hypot(rr[2]) - 20.0).abs() < 0.05, "{rr:?}");
    // același nod în FE (plăci shell, lemn ortotrop): forțele se schimbă puțin
    a.fe = true;
    a.fe_timber = true;
    let r3 = check_assembly(&a, &[ac]);
    assert!(
        r3.notes.iter().all(|n| !n.contains("nu s-au putut")),
        "{:?}",
        r3.notes
    );
    let c3 = &r3.cases[0];
    assert!(c3.converged && !c3.mechanism, "{:?}", r3.notes);
    let s1: f64 = f1.iter().sum();
    let s3: f64 = c3.fasteners.iter().map(|f| f.f_lat).sum();
    assert!((s1 - s3).abs() < 0.15 * s1, "{s1} {s3}");
    assert!(c3.plate_vm.iter().any(|v| !v.is_empty()));
}

#[test]
fn brittle_checks_match_the_planar_node() {
    use crate::node::PlatePosition::*;
    let find = |c: &[CheckResult], r: &str| -> Vec<f64> {
        c.iter()
            .filter(|k| k.reference.starts_with(r))
            .map(|k| k.utilization)
            .collect()
    };
    for pos in [Slot, OuterBoth, OuterOne, BothFacesSingle] {
        let mut ns = truss_node();
        ns.plate.as_mut().unwrap().position = pos;
        if matches!(pos, OuterOne | BothFacesSingle) {
            for m in &mut ns.members {
                let f = &mut m.group.as_mut().unwrap().fastener;
                *f = Fastener::new(FastenerKind::Screw, 8.0, 50.0, 600.0);
            }
        }
        // sub capacitatea tijelor, ca forțele să fie aceleași în ambele calcule
        let mut c = case(4.0);
        c.forces[1].v = 1.0;
        let r1 = check_node(&ns, std::slice::from_ref(&c));
        let mut a = node_to_assembly(&ns).unwrap();
        a.fe = false;
        a.fe_timber = false;
        let ac = AsmCase {
            name: "c".into(),
            duration: c.duration,
            forces: node_forces(&ns, &c.forces),
        };
        let r2 = check_assembly(&a, &[ac]);
        for (mi, m) in ns.members.iter().enumerate() {
            let p = &r1.cases[0].members[mi].checks;
            let q = &r2.cases[0].groups.iter().find(|g| g.0 == m.name).unwrap().1;
            let (s1, s2) = (find(p, "EC5 8.1.4"), find(q, "EC5 8.1.4"));
            assert_eq!((s1.len(), s2.len()), (1, 1), "{pos:?} {}", m.name);
            assert!(
                (s1[0] - s2[0]).abs() < 0.01 * s1[0],
                "{pos:?} {s1:?} {s2:?}"
            );
            let (b1, b2) = (find(p, "EC5 Anexa A"), find(q, "EC5 Anexa A"));
            // pe două fețe, calculul 3D verifică fiecare față cu forța ei
            let faces = if pos == BothFacesSingle { 2 } else { 1 };
            let n = if m.continuous { 0 } else { 1 };
            assert_eq!((b1.len(), b2.len()), (n, n * faces), "{pos:?} {}", m.name);
            for x in &b2 {
                assert!((b1[0] - x).abs() < 0.01 * x, "{pos:?} {b1:?} {b2:?}");
            }
        }
    }
}
