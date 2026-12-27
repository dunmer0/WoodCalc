use super::*;
use crate::geometry::P2;
use crate::shoe::Anchors;
use crate::steel::fillet_rd;
use wc_common::{CheckResult, LoadDuration, ServiceClass};
use wc_connections::fastener::{Fastener, FastenerKind};
use wc_materials::StrengthClass;

fn rect(w: f64, h: f64) -> Vec<P2> {
    vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
}

fn bolt() -> Fastener {
    Fastener::new(FastenerKind::Bolt, 16.0, 200.0, 800.0)
}

/// U simplu: placă de bază 300×200, două plăci laterale verticale (în planul x–z, la
/// y = ±(b/2 + t/2)), piesa verticală 100×160 între ele, prinsă cu 2 buloane prin tot.
pub(super) fn u_shoe() -> AssemblySpec {
    let b = 100.0;
    let t = 10.0;
    let base = AsmPlate {
        name: "Placa de bază".into(),
        t: 15.0,
        origin: [0.0, 0.0, 7.5],
        u: [1.0, 0.0, 0.0],
        v: [0.0, 1.0, 0.0],
        outline: vec![
            [-150.0, -100.0],
            [150.0, -100.0],
            [150.0, 100.0],
            [-150.0, 100.0],
        ],
        parent: None,
        weld_a: 4.0,
    };
    let side = |name: &str, y: f64| AsmPlate {
        name: name.into(),
        t,
        origin: [-80.0, y, 15.0],
        u: [1.0, 0.0, 0.0],
        v: [0.0, 0.0, 1.0],
        outline: rect(160.0, 200.0),
        parent: Some(0),
        weld_a: 5.0,
    };
    AssemblySpec {
        rest: None,
        fits: vec![],
        fit_ends: vec![],
        spacing: SpacingCheck::All,
        plate_plastic: true,
        plate_buckling: true,
        fe_adaptive: false,
        plates: vec![
            base,
            side("Laterala 1", -(b / 2.0 + t / 2.0)),
            side("Laterala 2", b / 2.0 + t / 2.0),
        ],
        members: vec![AsmMember {
            name: "Stâlp".into(),
            material: StrengthClass::C24,
            b,
            h: 160.0,
            origin: [0.0, 0.0, 15.0],
            axis: [0.0, 0.0, 1.0],
            up: [1.0, 0.0, 0.0],
            length: 600.0,
            continuous: false,
            end_tan: 0.0,
        }],
        groups: vec![AsmGroup {
            plate: 1,
            member: 0,
            fastener: bolt(),
            layout: AsmLayout::Through { plate2: 2 },
            points: vec![[80.0, 70.0], [80.0, 160.0]],
            staggered: false,
        }],
        contacts: vec![AsmContact {
            member: 0,
            plate: 0,
        }],
        anchors: None,
        anchor_plate: 0,
        f_y: 235.0,
        f_u: 360.0,
        service_class: ServiceClass::SC2,
        plastic: true,
        slip_limit: 10.0,
        fe: false,
        fe_timber: false,
        support: None,
    }
}

fn case(f: AsmForces) -> AsmCase {
    AsmCase {
        name: "c".into(),
        duration: LoadDuration::ShortTerm,
        forces: vec![f],
    }
}

#[test]
fn clip_segment_to_polygon() {
    let poly = rect(100.0, 50.0);
    let s = clip_segment(&poly, [-20.0, 10.0], [150.0, 10.0]);
    assert_eq!(s.len(), 1);
    assert!((s[0].0[0] - 0.0).abs() < 1e-9 && (s[0].1[0] - 100.0).abs() < 1e-9);
    // pe contur
    let s = clip_segment(&poly, [10.0, 0.0], [90.0, 0.0]);
    assert_eq!(s.len(), 1);
}

#[test]
fn weld_group_bending_matches_section_modulus() {
    // linie de 100 mm, pereche de cordoane la ±10: moment în jurul axei u
    let lines = [
        WLine {
            a: [-50.0, -10.0],
            b: [50.0, -10.0],
            w: 1.0,
        },
        WLine {
            a: [-50.0, 10.0],
            b: [50.0, 10.0],
            w: 1.0,
        },
    ];
    // Mu = 1e5 Nmm → fn = ±Mu·v/I, I = 2·100·100 = 20000
    let (f, ok) = line_field(&lines, [0.0, 0.0, 0.0], [1e5, 0.0, 0.0]);
    assert!(ok);
    assert!(
        (f([0.0, 10.0])[2] - 50.0).abs() < 1e-6,
        "{:?}",
        f([0.0, 10.0])
    );
    // în plan: Mn = 1e5 → torsiune polară
    let (f, ok) = line_field(&lines, [0.0, 0.0, 0.0], [0.0, 0.0, 1e5]);
    assert!(ok);
    let ip = 2.0 * (100f64.powi(3) / 12.0) + 20000.0;
    assert!((f([50.0, 10.0])[1] - 1e5 * 50.0 / ip).abs() < 1e-6);
    // o singură linie nu preia moment în jurul ei
    let (_, ok) = line_field(&lines[..1], [0.0, 0.0, 0.0], [1e5, 0.0, 0.0]);
    assert!(!ok);
}

#[test]
fn u_shoe_compression_goes_to_contact() {
    let s = u_shoe();
    let r = check_assembly(
        &s,
        &[case(AsmForces {
            n: -20.0,
            ..Default::default()
        })],
    );
    assert!(
        r.geometry.iter().all(|c| c.utilization < 1.0),
        "{:?}",
        r.geometry
    );
    let c = &r.cases[0];
    assert!(c.converged && !c.mechanism, "{c:?}");
    // compresiunea centrică: aproape totul prin contact
    assert!(
        c.fasteners.iter().all(|f| f.f_lat < 0.5),
        "{:?}",
        c.fasteners
    );
    assert!((c.reaction[2] - 20.0).abs() < 0.01, "{:?}", c.reaction);
    // sudurile plăcilor laterale găsite
    assert_eq!(r.welds.len(), 4);
}

#[test]
fn u_shoe_uplift_and_shear_through_bolts_and_welds() {
    let s = u_shoe();
    let f = AsmForces {
        n: 10.0,
        v: 4.0,
        ..Default::default()
    };
    let r = check_assembly(&s, &[case(f)]);
    let c = &r.cases[0];
    assert!(c.converged && !c.mechanism, "{c:?}");
    // 2 buloane preiau întinderea, forța tăietoare și momentul ei față de buloane
    // (V aplicată la capăt, buloanele la 70…160 mm deasupra): rezultanta √(10² + 4²)
    let sum: f64 = c.fasteners.iter().map(|f| f.f_lat).sum();
    assert!(sum > 10.77 && sum < 16.0, "{:?}", c.fasteners);
    // reacțiunea = minus forța transmisă
    assert!(
        (c.reaction[2] + 10.0).abs() < 0.01 && (c.reaction[0] + 4.0).abs() < 0.01,
        "{:?}",
        c.reaction
    );
    let welds: Vec<&CheckResult> = c
        .groups
        .iter()
        .flat_map(|g| g.1.iter())
        .filter(|x| x.title.starts_with("Sudura"))
        .collect();
    assert_eq!(welds.len(), 2);
    // fiecare placă laterală ia jumătate: 5 kN întindere + 2 kN tăietoare la 115 mm
    // deasupra sudurii (centrul tijelor) → cordoanele 2×160 mm
    let fw = fillet_rd(5.0, 360.0);
    for w in welds {
        assert!(w.utilization > 0.0 && w.utilization < 1.0);
        let f_ed = w
            .values
            .iter()
            .find(|x| x.symbol == "f_w,Ed")
            .unwrap()
            .value;
        // întindere 5000/320 = 15,6 N/mm; moment 2000·115 pe secțiunea 2 cordoane: I_u
        let expected_min = 5000.0 / 320.0;
        assert!(f_ed > expected_min && f_ed < fw, "{f_ed}");
    }
}

#[test]
fn base_plate_with_anchors_takes_uplift() {
    let mut s = u_shoe();
    s.anchors = Some(Anchors {
        label: "M16".into(),
        d: 16.0,
        positions: vec![
            [-120.0, -70.0],
            [120.0, -70.0],
            [120.0, 70.0],
            [-120.0, 70.0],
        ],
        n_rd: 20.0,
        v_rd: 15.0,
        f_ck: 25.0,
        design: None,
        concrete: Default::default(),
    });
    let r = check_assembly(
        &s,
        &[case(AsmForces {
            n: 10.0,
            ..Default::default()
        })],
    );
    let c = &r.cases[0];
    let g = c
        .groups
        .iter()
        .find(|g| g.0.contains("beton"))
        .expect("grup beton");
    let anc = g.1.iter().find(|x| x.title.contains("Ancora")).unwrap();
    // 10 kN pe 4 ancore = 2,5 kN fiecare: (2,5/20)^1,5
    let n = anc
        .values
        .iter()
        .find(|x| x.symbol == "N_Ed")
        .unwrap()
        .value;
    assert!((n - 2.5).abs() < 0.05, "{anc:?}");
    // compresiune: betonul
    let r = check_assembly(
        &s,
        &[case(AsmForces {
            n: -30.0,
            m: 2.0,
            ..Default::default()
        })],
    );
    let g = r.cases[0]
        .groups
        .iter()
        .find(|g| g.0.contains("beton"))
        .unwrap();
    assert!(
        g.1.iter().any(|x| x.title.contains("Strivirea betonului")),
        "{g:?}"
    );
}
