//! Pereții din structură: reazemele date barelor și forțele date înapoi.

use super::*;
use crate::structure3d::walls::StructWall;

fn wall(name: &str, a: [f64; 2], b: [f64; 2]) -> StructWall {
    StructWall {
        name: name.into(),
        a,
        b,
        z: 0.0,
        height: 3.0,
        thickness: 0.15,
        racking: true,
        hold_out: true,
        k_plane: None,
    }
}

/// Casetă 6×4 m cu trei grinzi pe lățime (cele de la capete pe pereții scurți) și o consolă de
/// 1 m a celei din mijloc; 2 kN/m din zăpadă pe grinzi, 5 kN pe X și 3 kN pe Y într-un nod.
fn room() -> Structure3dInput {
    let mut nodes = Vec::new();
    for x in [0.0, 3.0, 6.0] {
        nodes.push([x, 0.0, 3.0]);
        nodes.push([x, 4.0, 3.0]);
    }
    nodes.push([3.0, 5.0, 3.0]);
    let mut inp = plain(100.0, 200.0, nodes, &[(0, 1), (2, 3), (4, 5), (3, 6)]);
    inp.self_weight = false;
    inp.bar_loads = (0..4)
        .map(|bar| StructBarLoad {
            action: 1,
            bar,
            q1: -2.0,
            q2: None,
            a: 0.0,
            b: None,
            dir: Dir::Z,
            projected: false,
        })
        .collect();
    inp.node_loads = vec![StructNodeLoad {
        action: 2,
        node: 2,
        f: [5.0, 3.0, 0.0, 0.0, 0.0, 0.0],
    }];
    inp.walls = vec![
        wall("Sud", [0.0, 0.0], [6.0, 0.0]),
        wall("Nord", [0.0, 4.0], [6.0, 4.0]),
        wall("Vest", [0.0, 0.0], [0.0, 4.0]),
        wall("Est", [6.0, 0.0], [6.0, 4.0]),
    ];
    inp
}

#[test]
fn loads_reach_the_walls() {
    let r = analyze_structure3d(&room()).unwrap();
    let sum: f64 = r
        .walls
        .iter()
        .flat_map(|w| &w.nodes)
        .map(|n| n.values[1])
        .sum();
    assert!((sum - 2.0 * 13.0).abs() < 1e-6, "{sum}");
    // Sud: colțurile împărțite cu pereții scurți, grinda din mijloc descărcată de consolă
    let south: Vec<(f64, f64)> = r.walls[0]
        .nodes
        .iter()
        .map(|n| (n.x, n.values[1]))
        .collect();
    assert_eq!(south.len(), 3);
    for (got, want) in south.iter().zip([(0.0, 2.0), (3.0, 3.75), (6.0, 2.0)]) {
        assert!(
            (got.0 - want.0).abs() < 1e-9 && (got.1 - want.1).abs() < 1e-6,
            "{got:?}"
        );
    }
    // orizontala în lungul peretelui Sud; pe Y grinda duce forța la cei doi pereți, ca `out`
    assert!((r.walls[0].h[2] - 5.0).abs() < 1e-6, "{:?}", r.walls[0].h);
    assert!(r.walls[2].h[2].abs() < 1e-6);
    assert!(r.walls[0].out > 1.0);
    assert!(
        r.reactions.is_empty() && r.warnings.is_empty(),
        "{:?}",
        r.warnings
    );
}

#[test]
fn drawn_supports_keep_their_place_and_give_the_load_to_the_wall() {
    let mut inp = room();
    inp.supports = vec![Support::pinned(2)];
    let r = analyze_structure3d(&inp).unwrap();
    assert_eq!(r.reactions.len(), 1);
    assert!((r.walls[0].nodes[1].values[1] - 3.75).abs() < 1e-6);
    assert!((r.reactions[0].per_action[1][2] - 3.75).abs() < 1e-6);
}

#[test]
fn bar_over_a_wall_without_node_is_reported() {
    let mut inp = room();
    // perete median pe sub grinda din mijloc, la y = 2, fără nod
    inp.walls.push(wall("Median", [0.0, 2.0], [6.0, 2.0]));
    let r = analyze_structure3d(&inp).unwrap();
    assert_eq!(r.warnings.len(), 3, "{:?}", r.warnings);
    assert!(r.walls[4].nodes.is_empty());
    // la altă cotă nu mai trece peste el
    inp.walls[4].height = 2.5;
    assert!(analyze_structure3d(&inp).unwrap().warnings.is_empty());
}

#[test]
fn oblique_wall_and_wall_without_racking() {
    let mut inp = room();
    let s = 0.5_f64.sqrt();
    // structura rotită cu 45°
    for n in &mut inp.nodes {
        (n.x, n.y) = (s * (n.x - n.y), s * (n.x + n.y));
    }
    let rot = |p: [f64; 2]| [s * (p[0] - p[1]), s * (p[0] + p[1])];
    for w in &mut inp.walls {
        w.a = rot(w.a);
        w.b = rot(w.b);
    }
    inp.node_loads[0].f = [5.0 * s, 5.0 * s, 0.0, 0.0, 0.0, 0.0];
    let r = analyze_structure3d(&inp).unwrap();
    assert!((r.walls[0].h[2] - 5.0).abs() < 1e-6, "{:?}", r.walls[0].h);
    let mut inp = room();
    inp.walls[0].racking = false;
    let r = analyze_structure3d(&inp).unwrap();
    // grinda nu are alt drum pentru forța din lungul peretelui: avertizare, nu mecanism
    assert!(
        r.warnings.iter().any(|w| w.contains("„Sud” nu preia")),
        "{:?}",
        r.warnings
    );
    assert!((r.walls[0].nodes[1].values[1] - 3.75).abs() < 1e-6);
}

#[test]
fn seismic_forces_reach_the_walls() {
    let mut inp = room();
    inp.bar_loads.iter_mut().for_each(|l| l.action = 0);
    inp.seismic = Some(super::climate::seismic());
    let r = analyze_structure3d(&inp).unwrap();
    let base = r.seismic.as_ref().unwrap().base_shear;
    // fiecare perete are cazul lui cu excentricitatea accidentală, deci suma trece de Fb
    let x = r.walls[0].h_seismic + r.walls[1].h_seismic;
    assert!(x >= base * 0.999 && x < 1.3 * base, "{x} {base}");
}

#[test]
fn wall_with_real_stiffness_moves_and_shares_the_force() {
    // o grindă pe talpa unui perete cu 2 kN/mm în planul lui, împinsă cu 10 kN în lungul lui
    let mut inp = plain(
        100.0,
        200.0,
        vec![[0.0, 0.0, 3.0], [6.0, 0.0, 3.0]],
        &[(0, 1)],
    );
    inp.self_weight = false;
    inp.node_loads = vec![StructNodeLoad {
        action: 2,
        node: 0,
        f: [10.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    }];
    let mut w = wall("Sud", [0.0, 0.0], [6.0, 0.0]);
    w.k_plane = Some(2.0);
    inp.walls = vec![w];
    let r = analyze_structure3d(&inp).unwrap();
    // peretele ia toată forța și se deplasează cu F/K = 5 mm (grinda se scurtează foarte puțin)
    assert!((r.walls[0].h[2] - 10.0).abs() < 1e-6, "{:?}", r.walls[0].h);
    let u = r.cases[2].displacements[1][0];
    assert!((u - 5.0).abs() < 0.1, "{u}");
    // rigid: nicio deplasare
    inp.walls[0].k_plane = None;
    let rigid = analyze_structure3d(&inp).unwrap();
    assert!(rigid.cases[2].displacements[1][0].abs() < 1e-6);
    assert!((rigid.walls[0].h[2] - 10.0).abs() < 1e-6);

    // doi pereți paraleli legați printr-o grindă: forța se împarte după rigiditate
    let mut two = plain(
        100.0,
        200.0,
        vec![
            [0.0, 0.0, 3.0],
            [6.0, 0.0, 3.0],
            [0.0, 0.2, 3.0],
            [6.0, 0.2, 3.0],
        ],
        &[(0, 1), (2, 3), (0, 2), (1, 3)],
    );
    two.self_weight = false;
    two.node_loads = inp.node_loads.clone();
    let mut a = wall("A", [0.0, 0.0], [6.0, 0.0]);
    a.k_plane = Some(3.0);
    a.thickness = 0.05;
    let mut b = wall("B", [0.0, 0.2], [6.0, 0.2]);
    b.k_plane = Some(1.0);
    b.thickness = 0.05;
    two.walls = vec![a, b];
    let r2 = analyze_structure3d(&two).unwrap();
    let (ha, hb) = (r2.walls[0].h[2], r2.walls[1].h[2]);
    assert!((ha + hb - 10.0).abs() < 1e-6, "{ha} {hb}");
    assert!(ha > 2.0 * hb, "{ha} {hb}");
}
