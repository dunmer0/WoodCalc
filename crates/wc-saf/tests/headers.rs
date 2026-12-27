//! Fișierul scris are foile și coloanele din exemplul oficial SAF 2.0.0
//! (`saf_2_0_0_headers.json`, scos din „SAF example HOUSE metric ZYX 2.0.0” de pe saf.guide).

use calamine::{Data, Reader, Xlsx};
use std::collections::BTreeMap;
use std::io::Cursor;
use wc_saf::sheets::combination_term;
use wc_saf::*;

fn sample() -> Model {
    let dofs = |free: &[usize]| -> [Dof; 6] {
        std::array::from_fn(|q| {
            if free.contains(&q) {
                Dof::Free
            } else {
                Dof::Rigid
            }
        })
    };
    Model {
        info: Info {
            project: "Proiect de probă".into(),
            number: "12".into(),
            model: "Cadru".into(),
            application: "WoodCalc".into(),
            stamp: "2026-12-26T21:30:00".into(),
        },
        materials: vec![Material {
            name: "C24".into(),
            density: 420.0,
            e: 11000.0,
            g: 690.0,
        }],
        sections: vec![Section {
            name: "S1-100x200".into(),
            material: "C24".into(),
            h: 200.0,
            b: 100.0,
            area: 0.02,
            iy: 6.6667e-5,
            iz: 1.6667e-5,
            it: 4.58e-5,
        }],
        nodes: vec![
            Node {
                name: "N1".into(),
                p: [0.0, 0.0, 0.0],
            },
            Node {
                name: "N2".into(),
                p: [0.0, 0.0, 3.0],
            },
            Node {
                name: "N3".into(),
                p: [4.0, 0.0, 3.0],
            },
        ],
        members: vec![
            Member {
                name: "B1".into(),
                kind: "Column".into(),
                section: "S1-100x200".into(),
                nodes: ["N1".into(), "N2".into()],
                length: 3.0,
                z: [1.0, 0.0, 0.0],
                layer: "Stâlpi".into(),
                behaviour: Behaviour::Standard,
                ecc: [0.0, 0.0],
                ecc_in_analysis: false,
            },
            Member {
                name: "B2".into(),
                kind: "Beam".into(),
                section: "S1-100x200".into(),
                nodes: ["N2".into(), "N3".into()],
                length: 4.0,
                z: [0.0, 0.0, 1.0],
                layer: "Grinzi".into(),
                behaviour: Behaviour::TensionOnly,
                ecc: [0.0, 100.0],
                ecc_in_analysis: true,
            },
        ],
        supports: vec![
            Support {
                name: "Sn1".into(),
                node: "N1".into(),
                dofs: [Dof::Rigid; 6],
            },
            Support {
                name: "Sn2".into(),
                node: "N3".into(),
                dofs: [
                    Dof::Free,
                    Dof::Flexible(2.5),
                    Dof::CompressionOnly,
                    Dof::Free,
                    Dof::Free,
                    Dof::Free,
                ],
            },
        ],
        hinges: vec![Hinge {
            name: "H2".into(),
            member: "B2".into(),
            position: Position::End,
            dofs: dofs(&[4, 5]),
        }],
        groups: vec![
            LoadGroup {
                name: "LG-G".into(),
                kind: GroupKind::Permanent,
                exclusive: false,
                load_type: String::new(),
            },
            LoadGroup {
                name: "LG-X1".into(),
                kind: GroupKind::Variable,
                exclusive: true,
                load_type: "Wind".into(),
            },
        ],
        cases: vec![
            LoadCase {
                name: "G".into(),
                description: "Permanente".into(),
                group: "LG-G".into(),
                variable: None,
                load_type: "Others".into(),
            },
            LoadCase {
                name: "W".into(),
                description: "Vânt".into(),
                group: "LG-X1".into(),
                variable: Some(Duration::Instantaneous),
                load_type: "Wind".into(),
            },
        ],
        combinations: vec![
            Combination {
                name: "SLU1".into(),
                description: "1.35·G".into(),
                uls: true,
                terms: vec![(1.35, "G".into())],
            },
            Combination {
                name: "SLU2".into(),
                description: "1.35·G + 1.5·W".into(),
                uls: true,
                terms: vec![(1.35, "G".into()), (1.5, "W".into())],
            },
        ],
        curve_loads: vec![CurveLoad {
            name: "LF1".into(),
            case: "G".into(),
            member: "B2".into(),
            axis: Axis::Z,
            local: false,
            q: [-1.0, -2.0],
            from: 0.5,
            to: 4.0,
            source: "Standard".into(),
        }],
        point_loads: vec![
            PointLoad {
                name: "F1".into(),
                case: "W".into(),
                target: Target::Node("N2".into()),
                axis: Axis::X,
                local: false,
                value: 3.0,
                moment: false,
            },
            PointLoad {
                name: "F2".into(),
                case: "W".into(),
                target: Target::Member("B2".into(), 1.5),
                axis: Axis::Z,
                local: true,
                value: -2.0,
                moment: false,
            },
            PointLoad {
                name: "M1".into(),
                case: "W".into(),
                target: Target::Node("N2".into()),
                axis: Axis::Y,
                local: false,
                value: 0.4,
                moment: true,
            },
        ],
    }
}

type Sheets = BTreeMap<String, Vec<Vec<String>>>;

fn read(bytes: Vec<u8>) -> Sheets {
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).expect("fișierul nu e xlsx");
    let names = book.sheet_names().to_vec();
    names
        .into_iter()
        .map(|n| {
            let range = book.worksheet_range(&n).unwrap();
            let rows = range
                .rows()
                .map(|r| {
                    r.iter()
                        .map(|c| match c {
                            Data::Empty => String::new(),
                            c => c.to_string(),
                        })
                        .collect()
                })
                .collect();
            (n, rows)
        })
        .collect()
}

#[test]
fn sheets_and_columns_are_those_of_the_official_example() {
    let official: BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("saf_2_0_0_headers.json")).unwrap();
    let model = sample();
    assert_eq!(check(&model), Vec::<String>::new());
    let sheets = read(workbook(&model).unwrap());
    assert_eq!(sheets.len(), 14, "{:?}", sheets.keys());
    for (name, rows) in &sheets {
        let want = official
            .get(name)
            .unwrap_or_else(|| panic!("foaia „{name}” nu există în SAF 2.0.0"));
        if name == "Project" || name == "Model" {
            // perechi nume – valoare: rândurile scrise sunt dintre cele oficiale, în ordinea lor
            let mut rest = want.iter();
            for row in rows {
                assert!(
                    rest.any(|w| *w == row[0]),
                    "{name}: rândul „{}” lipsește din SAF sau nu e la locul lui",
                    row[0]
                );
            }
        } else if name == "StructuralLoadCombination" {
            // coloanele fixe și primul caz; la al doilea, exemplul oficial are o scăpare
            // („Load Multiplier 2”), pe care documentația și exemplul mai nou nu o au
            assert_eq!(rows[0][..7], want[..7], "{name}");
            assert_eq!(rows[0][7..10], combination_term(2), "{name}");
            assert_eq!(rows[0].last(), want.last(), "{name}");
        } else {
            assert_eq!(&rows[0], want, "{name}");
        }
    }
}

#[test]
fn values_land_in_their_columns() {
    let sheets = read(workbook(&sample()).unwrap());
    let cell = |sheet: &str, row: usize, col: &str| -> String {
        let rows = &sheets[sheet];
        let c = rows[0]
            .iter()
            .position(|h| h == col)
            .unwrap_or_else(|| panic!("{sheet}: lipsește coloana {col}"));
        rows[row][c].clone()
    };
    assert_eq!(sheets["Model"][12][1], "2.0.0");
    assert_eq!(
        sheets["Model"][9],
        ["Global coordinate system", "Z vertical"]
    );
    assert_eq!(sheets["Model"][10], ["LCS of cross-section", "ZYX"]);
    // dreptunghiul: H;B, cu H pe z local
    assert_eq!(
        cell("StructuralCrossSection", 1, "Parameters [mm]"),
        "200;100"
    );
    assert_eq!(cell("StructuralCurveMember", 2, "Nodes"), "N2;N3");
    assert_eq!(cell("StructuralCurveMember", 2, "LCS"), "z by vector");
    assert_eq!(cell("StructuralCurveMember", 2, "Coordinate Z [m]"), "1");
    assert_eq!(
        cell("StructuralCurveMember", 2, "Behaviour in analysis"),
        "Tension only"
    );
    assert_eq!(
        cell(
            "StructuralCurveMember",
            2,
            "Analysis Z Eccentricity of End Node [mm]"
        ),
        "100"
    );
    assert_eq!(cell("StructuralPointSupport", 1, "Type"), "Fixed");
    assert_eq!(cell("StructuralPointSupport", 2, "uy"), "Flexible");
    assert_eq!(
        cell("StructuralPointSupport", 2, "Stiffness Y [MN/m]"),
        "2.5"
    );
    assert_eq!(cell("StructuralPointSupport", 2, "uz"), "Compression only");
    assert_eq!(cell("RelConnectsStructuralMember", 1, "Position"), "End");
    assert_eq!(cell("RelConnectsStructuralMember", 1, "fix"), "Rigid");
    assert_eq!(cell("RelConnectsStructuralMember", 1, "fiy"), "Free");
    // obligatorie la orice grupă, și la cea permanentă (FEM-Design refuză rândul fără ea)
    assert_eq!(cell("StructuralLoadGroup", 1, "Relation"), "Standard");
    assert_eq!(cell("StructuralLoadGroup", 2, "Relation"), "Exclusive");
    assert_eq!(cell("StructuralLoadCase", 2, "Duration"), "Instantaneous");
    assert_eq!(cell("StructuralLoadCombination", 2, "Load Factor 2"), "1.5");
    assert_eq!(
        cell("StructuralLoadCombination", 2, "Load Case name 2"),
        "W"
    );
    assert_eq!(cell("StructuralLoadCombination", 1, "Load Case name 2"), "");
    assert_eq!(cell("StructuralCurveAction", 1, "Distribution"), "Trapez");
    assert_eq!(cell("StructuralCurveAction", 1, "Value 2 [kN/m]"), "-2");
    assert_eq!(cell("StructuralCurveAction", 1, "Start point [m]"), "0.5");
    assert_eq!(cell("StructuralPointAction", 1, "Reference node"), "N2");
    assert_eq!(cell("StructuralPointAction", 2, "Force action"), "On beam");
    assert_eq!(cell("StructuralPointAction", 2, "Position x [m]"), "1.5");
    assert_eq!(
        cell("StructuralPointAction", 2, "Coordinate system"),
        "Local"
    );
    assert_eq!(cell("StructuralPointMoment", 1, "Direction"), "My");
    assert_eq!(cell("StructuralPointMoment", 1, "Value [kNm]"), "0.4");
}

#[test]
fn the_same_model_gives_the_same_ids() {
    let (a, b) = (
        read(workbook(&sample()).unwrap()),
        read(workbook(&sample()).unwrap()),
    );
    assert_eq!(a, b);
    let ids: Vec<&String> = a["StructuralPointConnection"][1..]
        .iter()
        .map(|r| r.last().unwrap())
        .collect();
    assert_eq!(ids[0].len(), 36);
    assert_ne!(ids[0], ids[1]);
}

#[test]
fn broken_links_are_reported() {
    let mut m = sample();
    m.members[0].section = "altceva".into();
    m.curve_loads[0].case = "X".into();
    m.nodes[2].name = "N1".into();
    let bad = check(&m);
    assert!(bad.iter().any(|b| b.contains("altceva")), "{bad:?}");
    assert!(bad.iter().any(|b| b.contains("cazul „X”")), "{bad:?}");
    assert!(bad.iter().any(|b| b.contains("de două ori")), "{bad:?}");
}
