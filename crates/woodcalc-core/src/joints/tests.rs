use super::*;
use wc_actions::Action;
use wc_actions::ActionKind;
use wc_common::ServiceClass;
use wc_connections::{ConnectorSpec, Fastener, JointCase, JointMember, JointSpec, JointType};
use wc_ec5::MemberDesign;
use wc_materials::StrengthClass;

#[test]
fn standalone_with_actions() {
    let spec = JointSpec {
        joint: JointType::TimberDouble,
        fastener: Fastener::bolt(12.0, 400.0),
        member1: JointMember {
            material: StrengthClass::C24,
            t: 40.0,
            h: 160.0,
        },
        member2: Some(JointMember {
            material: StrengthClass::C24,
            t: 100.0,
            h: 180.0,
        }),
        angle_deg: 30.0,
        both_faces: false,
        rows: 1,
        per_row: 2,
        a1: 84.0,
        a2: 48.0,
        a3: 100.0,
        service_class: ServiceClass::SC2,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
        end_tearing: false,
    };
    let inp = JointAnalysisInput {
        spec,
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("S", ActionKind::Snow),
        ],
        forces: vec![
            JointActionForces {
                n: 2.0,
                ..Default::default()
            },
            JointActionForces {
                n: 4.0,
                ..Default::default()
            },
        ],
        direct: vec![],
    };
    let r = analyze_joint(&inp);
    let g = &r.cases[r.governing.unwrap()];
    // 1,35·2 + 1,5·4 = 8,7 kN pe 2 buloane
    assert!(r.cases.iter().any(|c| (c.f_max - 4.35).abs() < 1e-9));
    assert!(
        g.utilization > 0.0 && r.max_utilization < 1.0,
        "{}",
        r.max_utilization
    );
}

#[test]
fn connector_from_actions() {
    use wc_actions::ActionKind;
    use wc_connections::connector::{DeclaredCapacity, Interaction};
    let spec = ConnectorSpec {
        kind: Default::default(),
        model: "Papuc".into(),
        plate_t: 2.0,
        count: 1,
        flanges: vec![],
        capacities: vec![DeclaredCapacity {
            direction: "F1 apăsare".into(),
            r_k: Some(13.0),
            r_k_steel: None,
            shear_flanges: vec![],
        }],
        interaction: Interaction::Linear,
        service_class: wc_common::ServiceClass::SC1,
        eta: String::new(),
    };
    let r = analyze_connector(&ConnectorAnalysisInput {
        spec,
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("Q", ActionKind::ImposedResidential),
        ],
        forces: vec![vec![2.0], vec![3.0]],
        direct: vec![],
    });
    // 1,35·2 + 1,5·3 = 7,2 kN, durată medie: kmod = 0,8 → Rd = 0,8·13/1,3 = 8
    let g = &r.cases[r.governing.unwrap()];
    assert!((g.checks[0].values[0].value - 7.2).abs() < 1e-9);
    assert!((r.max_utilization - 0.9).abs() < 1e-9);
}

#[test]
fn truss_group_sizing() {
    let d = MemberDesign {
        material: StrengthClass::C24,
        section: wc_materials::RectSection::mm(80.0, 120.0),
        service_class: ServiceClass::SC2,
        k_sys: 1.0,
        stability: Default::default(),
        bearing: None,
    };
    let case = |n: f64| JointCase {
        name: "c".into(),
        duration: wc_common::LoadDuration::ShortTerm,
        n,
        v: 0.0,
        m: 0.0,
        f_ax: 0.0,
        seismic: false,
    };
    let tj = TrussJoints::default();
    let (s1, r1, ok1) = size_truss_group(&tj, &d, &[case(10.0)], 0.0, true);
    let (s2, _, ok2) = size_truss_group(&tj, &d, &[case(30.0)], 0.0, true);
    assert!(ok1 && ok2);
    assert!(s2.per_row > s1.per_row);
    assert!(r1.max_utilization <= 1.0);
    assert!(s1.rows >= 2);
}
