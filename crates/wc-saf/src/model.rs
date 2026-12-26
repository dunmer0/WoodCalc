//! Modelul neutru al unui export SAF. Obiectele se leagă prin nume, ca în fișier.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub type V3 = [f64; 3];

/// Datele din foile „Project” și „Model”.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub project: String,
    #[serde(default)]
    pub number: String,
    /// Numele modelului (structura exportată)
    pub model: String,
    /// Programul și versiunea care au scris fișierul
    pub application: String,
    /// Data și ora, `2026-12-26T19:15:00`
    pub stamp: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// Numele = clasa de rezistență („C24”, „GL24h”): după el caută programele în biblioteca lor
    pub name: String,
    /// [kg/m³]
    pub density: f64,
    /// [MPa]
    pub e: f64,
    /// [MPa]
    pub g: f64,
}

/// Secțiune dreptunghiulară plină.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub name: String,
    pub material: String,
    /// Înălțimea, pe z local [mm]
    pub h: f64,
    /// Lățimea, pe y local [mm]
    pub b: f64,
    /// [m²]
    pub area: f64,
    /// [m⁴]
    pub iy: f64,
    pub iz: f64,
    pub it: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub p: V3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Behaviour {
    Standard,
    TensionOnly,
    CompressionOnly,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub name: String,
    /// „Column”, „Beam”, „Rafter”… (text liber în SAF)
    pub kind: String,
    pub section: String,
    pub nodes: [String; 2],
    pub length: f64,
    /// Direcția axei z locale (înălțimea secțiunii), în axele globale
    pub z: V3,
    /// Stratul: grupa de secțiuni
    pub layer: String,
    pub behaviour: Behaviour,
    /// Excentricitatea axei față de noduri, pe y și z locale [mm]
    pub ecc: [f64; 2],
    /// Excentricitatea intră în calcul (altfel e doar a piesei desenate)
    pub ecc_in_analysis: bool,
}

/// Legătura pe un grad de libertate.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Dof {
    Rigid,
    Free,
    /// Arc: translații [MN/m], rotiri [MNm/rad]
    Flexible(f64),
    /// Ține doar la apăsare (reazem care se poate ridica)
    CompressionOnly,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Support {
    pub name: String,
    pub node: String,
    /// ux, uy, uz, fix, fiy, fiz, în axele globale
    pub dofs: [Dof; 6],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    Begin,
    End,
    Both,
}

/// Articulație sau legătură elastică la capătul unei bare, în axele ei locale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hinge {
    pub name: String,
    pub member: String,
    pub position: Position,
    pub dofs: [Dof; 6],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupKind {
    Permanent,
    Variable,
    Seismic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadGroup {
    pub name: String,
    pub kind: GroupKind,
    /// Cazurile grupului nu apar împreună în combinații
    pub exclusive: bool,
    /// „Snow”, „Wind”, „Domestic”… (doar la grupurile variabile)
    pub load_type: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Duration {
    Long,
    Medium,
    Short,
    Instantaneous,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadCase {
    pub name: String,
    pub description: String,
    pub group: String,
    /// `None` = permanent
    pub variable: Option<Duration>,
    /// „Others”, „Snow”, „Wind”, „Static”, „Maintenance”, „Temperature”, „Seismic”
    pub load_type: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Combination {
    pub name: String,
    pub description: String,
    /// Starea limită ultimă; altfel de serviciu
    pub uls: bool,
    /// (factorul, cazul de încărcare)
    pub terms: Vec<(f64, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub fn name(self) -> &'static str {
        ["X", "Y", "Z"][self as usize]
    }
}

/// Încărcare distribuită pe o bară, pe lungimea ei [kN/m].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurveLoad {
    pub name: String,
    pub case: String,
    pub member: String,
    pub axis: Axis,
    /// În axele barei; altfel în cele globale
    pub local: bool,
    /// Valorile la `from` și la `to`
    pub q: [f64; 2],
    /// [m de la primul nod]
    pub from: f64,
    pub to: f64,
    /// Ce a produs-o: „Standard”, „Self weight”, „Snow”, „Wind”
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Target {
    Node(String),
    /// Bara și distanța de la primul nod [m]
    Member(String, f64),
}

/// Forță [kN] sau moment [kNm] concentrat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointLoad {
    pub name: String,
    pub case: String,
    pub target: Target,
    pub axis: Axis,
    pub local: bool,
    pub value: f64,
    pub moment: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub info: Info,
    pub materials: Vec<Material>,
    pub sections: Vec<Section>,
    pub nodes: Vec<Node>,
    pub members: Vec<Member>,
    pub supports: Vec<Support>,
    pub hinges: Vec<Hinge>,
    pub groups: Vec<LoadGroup>,
    pub cases: Vec<LoadCase>,
    pub combinations: Vec<Combination>,
    pub curve_loads: Vec<CurveLoad>,
    pub point_loads: Vec<PointLoad>,
}

/// Greșelile modelului: nume repetate și legături către obiecte care lipsesc. Gol = în regulă.
pub fn check(m: &Model) -> Vec<String> {
    fn names<'a>(
        what: &str,
        it: impl Iterator<Item = &'a String>,
        bad: &mut Vec<String>,
    ) -> HashSet<&'a str> {
        let mut seen = HashSet::new();
        for n in it {
            if n.is_empty() {
                bad.push(format!("{what} fără nume"));
            } else if !seen.insert(n.as_str()) {
                bad.push(format!("{what} „{n}” apare de două ori"));
            }
        }
        seen
    }
    let mut bad = Vec::new();
    let materials = names("materialul", m.materials.iter().map(|x| &x.name), &mut bad);
    let sections = names("secțiunea", m.sections.iter().map(|x| &x.name), &mut bad);
    let nodes = names("nodul", m.nodes.iter().map(|x| &x.name), &mut bad);
    let members = names("bara", m.members.iter().map(|x| &x.name), &mut bad);
    let groups = names("grupul", m.groups.iter().map(|x| &x.name), &mut bad);
    let cases = names("cazul", m.cases.iter().map(|x| &x.name), &mut bad);
    names("reazemul", m.supports.iter().map(|x| &x.name), &mut bad);
    names("articulația", m.hinges.iter().map(|x| &x.name), &mut bad);
    names(
        "combinația",
        m.combinations.iter().map(|x| &x.name),
        &mut bad,
    );
    names(
        "încărcarea",
        m.curve_loads
            .iter()
            .map(|x| &x.name)
            .chain(m.point_loads.iter().map(|x| &x.name)),
        &mut bad,
    );

    let mut need = |ok: bool, what: String| {
        if !ok {
            bad.push(what);
        }
    };
    for s in &m.sections {
        need(
            materials.contains(s.material.as_str()),
            format!(
                "secțiunea „{}”: lipsește materialul „{}”",
                s.name, s.material
            ),
        );
        need(
            s.h > 0.0 && s.b > 0.0,
            format!("secțiunea „{}” are o dimensiune nulă", s.name),
        );
    }
    for b in &m.members {
        need(
            sections.contains(b.section.as_str()),
            format!("bara „{}”: lipsește secțiunea „{}”", b.name, b.section),
        );
        for n in &b.nodes {
            need(
                nodes.contains(n.as_str()),
                format!("bara „{}”: lipsește nodul „{n}”", b.name),
            );
        }
        need(
            b.length > 0.0 && b.nodes[0] != b.nodes[1],
            format!("bara „{}” are lungime nulă", b.name),
        );
    }
    for s in &m.supports {
        need(
            nodes.contains(s.node.as_str()),
            format!("reazemul „{}”: lipsește nodul „{}”", s.name, s.node),
        );
    }
    for h in &m.hinges {
        need(
            members.contains(h.member.as_str()),
            format!("articulația „{}”: lipsește bara „{}”", h.name, h.member),
        );
    }
    for c in &m.cases {
        need(
            groups.contains(c.group.as_str()),
            format!("cazul „{}”: lipsește grupul „{}”", c.name, c.group),
        );
    }
    for c in &m.combinations {
        for (_, case) in &c.terms {
            need(
                cases.contains(case.as_str()),
                format!("combinația „{}”: lipsește cazul „{case}”", c.name),
            );
        }
    }
    for l in &m.curve_loads {
        need(
            cases.contains(l.case.as_str()),
            format!("încărcarea „{}”: lipsește cazul „{}”", l.name, l.case),
        );
        need(
            members.contains(l.member.as_str()),
            format!("încărcarea „{}”: lipsește bara „{}”", l.name, l.member),
        );
        need(
            l.to > l.from && l.from >= 0.0,
            format!("încărcarea „{}” are lungime nulă", l.name),
        );
    }
    for l in &m.point_loads {
        need(
            cases.contains(l.case.as_str()),
            format!("încărcarea „{}”: lipsește cazul „{}”", l.name, l.case),
        );
        let ok = match &l.target {
            Target::Node(n) => nodes.contains(n.as_str()),
            Target::Member(b, _) => members.contains(b.as_str()),
        };
        need(
            ok,
            format!("încărcarea „{}”: lipsește nodul sau bara", l.name),
        );
    }
    bad
}
