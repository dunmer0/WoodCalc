use super::*;
use crate::roof::PurlinRoofInput;
use crate::truss::{analyze_truss, TrussInput};
use wc_nodes::shoe::ShoeSpec;

fn truss() -> TrussInput {
    serde_json::from_str(include_str!("../../../tests/fixtures/truss_fink.json")).unwrap()
}
fn roof_braces() -> PurlinRoofInput {
    serde_json::from_str(include_str!("../../../tests/fixtures/roof_braces.json")).unwrap()
}
fn roof_collar() -> PurlinRoofInput {
    serde_json::from_str(include_str!("../../../tests/fixtures/roof_collar.json")).unwrap()
}

#[test]
fn every_truss_node_builds_and_checks() {
    let t = truss();
    let cands = truss_node_candidates(&t).unwrap();
    assert!(cands.len() >= 6, "{cands:?}");
    for c in &cands {
        let nm = node_from_model(&ModelSource::Truss(Box::new(t.clone())), &c.id).unwrap();
        let r = analyze_node(&nm.input);
        assert!(!r.cases.is_empty(), "{}", c.label);
        assert!(
            r.geometry.iter().all(|g| g.utilization.is_finite()),
            "{}: {:?}",
            c.label,
            r.geometry
        );
        assert!(
            r.cases.iter().all(|k| !k.mechanism),
            "{}: mecanism",
            c.label
        );
        // eforturile pe acțiuni au dimensiunile corecte
        assert_eq!(nm.input.forces.len(), nm.input.actions.len());
        assert!(nm
            .input
            .forces
            .iter()
            .all(|f| f.len() == nm.input.spec.members.len()));
    }
}

#[test]
fn bottom_chord_node_is_continuous_bearing() {
    let t = truss();
    let an = analyze_truss(&t).unwrap();
    // un nod interior al tălpii inferioare
    let b = an.layout.bottom[1];
    let n = an.layout.bars[b].i;
    let nm = node_from_truss(&t, n).unwrap();
    let s = &nm.input.spec;
    let bm = &s.members[s.bearing];
    assert!(
        bm.continuous && bm.name == "Talpa inferioară",
        "{:?}",
        s.members
    );
    assert!(s.members.len() >= 2);
    // zăbrelele au capătul dincolo de talpă
    for (i, m) in s.members.iter().enumerate() {
        if i != s.bearing {
            assert!(m.end >= bm.h / 2.0, "{m:?}");
        }
    }
}

#[test]
fn roof_post_shoe() {
    let src = ModelSource::Roof(Box::new(roof_braces()));
    let c = model_node_candidates(&src).unwrap();
    let ids: Vec<&str> = c.iter().filter(|c| c.shoe).map(|c| c.id.as_str()).collect();
    assert!(!ids.is_empty(), "{c:?}");
    let s = shoe_from_model(&src, ids[0]).unwrap();
    assert_eq!(s.forces.len(), s.actions.len());
    // popul e comprimat sub greutatea proprie
    assert!(s.forces[0].n < 0.0, "{:?}", s.forces);
    let spec = wc_nodes::shoe::template_inclined_post();
    let r = analyze_shoe(&ShoeAnalysisInput {
        spec: ShoeSpec {
            member: s.member.clone(),
            ..spec
        },
        actions: s.actions.clone(),
        forces: s.forces.clone(),
        direct: vec![],
    });
    assert!(!r.cases.is_empty());
}

#[test]
fn roof_nodes() {
    let rb = roof_braces();
    let rc = roof_collar();
    let cb = roof_node_candidates(&rb).unwrap();
    let cc = roof_node_candidates(&rc).unwrap();
    assert!(cc.iter().any(|c| c.id == "roof:collar"), "{cc:?}");
    assert!(
        cb.iter().any(|c| c.id.starts_with("roof:brace_top")),
        "{cb:?}"
    );
    let all = cb
        .iter()
        .map(|c| (c, &rb))
        .chain(cc.iter().map(|c| (c, &rc)))
        .filter(|(c, _)| !c.shoe);
    for (c, r) in all {
        let nm = node_from_model(&ModelSource::Roof(Box::new(r.clone())), &c.id).unwrap();
        let rep = analyze_node(&nm.input);
        assert!(
            rep.cases.iter().all(|k| !k.mechanism),
            "{}: {:?}",
            c.label,
            rep.cases.first().map(|k| &k.members)
        );
        // contrafișa / cleștii au efort
        assert!(
            nm.input.forces.iter().any(|f| f[1].n.abs() > 1e-6),
            "{}",
            c.label
        );
    }
}
