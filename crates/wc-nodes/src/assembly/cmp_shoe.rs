use super::*;
use crate::shoe::{check_shoe, template_inclined_post, ShoeCase, ShoeForces};
use wc_common::{CheckResult, LoadDuration};

/// Pop înclinat întins: papucul din șablon și aceeași piesă ca plăci libere dau aceleași
/// forțe pe tije și pe ancore (la compresiune piesa liberă ia și momentul prin contact).
#[test]
fn template_shoe_matches_free_assembly_in_tension() {
    let sh = template_inclined_post();
    let f = ShoeForces {
        n: 5.0,
        v: 3.0,
        m: 0.0,
        v_lat: 0.0,
    };
    let r1 = check_shoe(
        &sh,
        &[ShoeCase {
            name: "c".into(),
            duration: LoadDuration::ShortTerm,
            forces: f,
        }],
    );
    let mut a = shoe_to_assembly(&sh);
    a.fe = false;
    let r2 = check_assembly(
        &a,
        &[AsmCase {
            name: "c".into(),
            duration: LoadDuration::ShortTerm,
            forces: vec![shoe_forces(&f)],
        }],
    );
    assert!(
        r2.geometry.iter().all(|c| c.utilization <= 1.0),
        "{:?}",
        r2.geometry
    );
    assert_eq!(r2.welds.len(), 4);
    let rod1 = r1.node.cases[0].bolts[0].f_abs;
    let rod2 = r2.cases[0].fasteners[0].f_lat;
    assert!((rod1 - rod2).abs() / rod1 < 0.05, "{rod1} {rod2}");
    let anchor = |groups: &[(String, Vec<CheckResult>)]| {
        groups
            .iter()
            .flat_map(|g| g.1.iter())
            .find(|c| c.title.contains("Ancora"))
            .and_then(|c| c.values.iter().find(|x| x.symbol == "N_Ed"))
            .map(|x| x.value)
            .unwrap_or(0.0)
    };
    let (n1, n2) = (anchor(&r1.cases[0].groups), anchor(&r2.cases[0].groups));
    assert!((n1 - n2).abs() < 0.05 * n1, "{n1} {n2}");
    // aceeași piesă în element finit: plăcile se deformează, forțele se schimbă puțin
    let mut fe = a.clone();
    fe.fe = true;
    let r3 = check_assembly(
        &fe,
        &[AsmCase {
            name: "c".into(),
            duration: LoadDuration::ShortTerm,
            forces: vec![shoe_forces(&f)],
        }],
    );
    assert!(!r3.meshes.is_empty());
    let rod3 = r3.cases[0].fasteners[0].f_lat;
    assert!((rod1 - rod3).abs() / rod1 < 0.15, "{rod1} {rod3}");
    let n3 = anchor(&r3.cases[0].groups);
    // efectul de pârghie (placa de bază se încovoaie) mărește forța din ancore
    assert!(n3 > 0.95 * n1 && n3 < 2.0 * n1, "{n1} {n3}");
}
