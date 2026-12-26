//! Generează JSON de exemplu (folosit pentru testarea interfeței fără Tauri).
use woodcalc_core::actions::{Action, ActionKind};
use woodcalc_core::common::units::{kn, knm, m};
use woodcalc_core::common::{LoadDuration, ServiceClass};
use woodcalc_core::ec5::{check_member, DesignForces, MemberDesign, Stability};
use woodcalc_core::materials::{RectSection, StrengthClass};
use woodcalc_core::{catalog, workflows};

fn main() {
    let member = MemberDesign {
        material: StrengthClass::C24,
        section: RectSection::mm(100.0, 200.0),
        service_class: ServiceClass::SC1,
        k_sys: 1.0,
        stability: Stability {
            l_ef_y: Some(m(4.0)),
            l_ef_z: Some(m(2.0)),
            l_ef_ltb: Some(m(2.0)),
            ..Default::default()
        },
        bearing: None,
    };
    let f = |n: f64, my: f64, v: f64| DesignForces {
        n: kn(n),
        m_y: knm(my),
        v_z: kn(v),
        ..Default::default()
    };
    let el = workflows::ElementWithActions {
        fire: None,
        member: member.clone(),
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("S", ActionKind::Snow),
            Action::new("W+", ActionKind::Wind).in_group("vant"),
            Action::new("W-", ActionKind::Wind).in_group("vant"),
        ],
        forces: vec![
            f(-3.0, 2.0, 2.0),
            f(-4.0, 3.0, 3.0),
            f(-1.0, 0.8, 0.8),
            f(1.0, -0.6, -0.6),
        ],
    };
    let out = serde_json::json!({
        "materials": catalog::materials(),
        "direct": check_member(&member, &f(-10.0, 6.0, 8.0), LoadDuration::ShortTerm),
        "actions": workflows::check_element_with_actions(&el).unwrap(),
    });
    println!("{out}");
}
