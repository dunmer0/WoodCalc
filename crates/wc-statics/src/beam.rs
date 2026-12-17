//! Grinzi pe o singură linie (simple, continue, cu console, înclinate),
//! transformate în modele de cadru.

use serde::{Deserialize, Serialize};
use wc_common::units::{
    m, serde_kn, serde_kn_per_m, serde_m, Area, Force, Length, LineLoad, Pressure, SecondMoment,
};

use crate::frame::{Frame, LoadCase, LoadDirection, Member, MemberLoad, Node, Support};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportKind {
    /// Articulație fixă
    Pinned,
    /// Reazem simplu (rezemare pe verticală)
    Roller,
    /// Încastrare
    Fixed,
}

/// Grindă dreaptă pe mai multe reazeme, eventual înclinată (căprior).
/// Lungimile sunt pe proiecția orizontală.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeamModel {
    /// Deschiderile dintre reazeme [m, proiecție orizontală]
    #[serde(with = "lengths_m")]
    pub spans: Vec<Length>,
    /// Tipul fiecărui reazem (spans.len() + 1 valori)
    pub supports: Vec<SupportKind>,
    /// Consolă la stânga [m, proiecție]
    #[serde(with = "wc_common::units::serde_opt_m", default)]
    pub cantilever_left: Option<Length>,
    /// Consolă la dreapta [m, proiecție]
    #[serde(with = "wc_common::units::serde_opt_m", default)]
    pub cantilever_right: Option<Length>,
    /// Panta [grade], 0 = orizontală
    #[serde(default)]
    pub slope_deg: f64,
}

mod lengths_m {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use wc_common::units::{clean, in_m, m, Length};

    pub fn serialize<S: Serializer>(v: &[Length], s: S) -> Result<S::Ok, S::Error> {
        v.iter()
            .map(|x| clean(in_m(*x)))
            .collect::<Vec<_>>()
            .serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Length>, D::Error> {
        Ok(Vec::<f64>::deserialize(d)?.into_iter().map(m).collect())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    Span,
    CantileverLeft,
    CantileverRight,
}

/// O porțiune a grinzii (o bară a modelului).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BeamPart {
    pub member: usize,
    pub kind: PartKind,
    /// Abscisa de început, pe proiecție, de la capătul din stânga al grinzii
    #[serde(with = "serde_m")]
    pub x_start: Length,
    /// Lungimea pe proiecție
    #[serde(with = "serde_m")]
    pub projected: Length,
    /// Lungimea reală (pe bară)
    #[serde(with = "serde_m")]
    pub length: Length,
}

/// O încărcare pe grindă, dată de utilizator.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BeamLoad {
    /// Uniform distribuită pe toată grinda
    Uniform {
        #[serde(with = "serde_kn_per_m")]
        q: LineLoad,
        direction: LoadDirection,
    },
    /// Uniform distribuită doar pe o porțiune (deschidere sau consolă)
    UniformOnPart {
        part: usize,
        #[serde(with = "serde_kn_per_m")]
        q: LineLoad,
        direction: LoadDirection,
    },
    /// Forță concentrată la abscisa `x` (pe proiecție, de la capătul din stânga)
    Point {
        #[serde(with = "serde_kn")]
        p: Force,
        #[serde(with = "serde_m")]
        x: Length,
        direction: LoadDirection,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum BeamError {
    SupportCount { expected: usize, got: usize },
    NoSpan,
    PointOutside,
    BadPart,
}

impl std::fmt::Display for BeamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BeamError::SupportCount { expected, got } => {
                write!(f, "sunt necesare {expected} reazeme, nu {got}")
            }
            BeamError::NoSpan => write!(f, "grinda trebuie să aibă cel puțin o deschidere"),
            BeamError::PointOutside => write!(f, "forța concentrată este în afara grinzii"),
            BeamError::BadPart => write!(f, "încărcarea se referă la o porțiune inexistentă"),
        }
    }
}

impl std::error::Error for BeamError {}

/// Proprietățile de rigiditate ale barei.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stiffness {
    pub e: Pressure,
    pub g: Pressure,
    pub area: Area,
    pub inertia: SecondMoment,
}

impl BeamModel {
    pub fn simple(span: Length) -> Self {
        Self {
            spans: vec![span],
            supports: vec![SupportKind::Pinned, SupportKind::Roller],
            cantilever_left: None,
            cantilever_right: None,
            slope_deg: 0.0,
        }
    }

    fn cos(&self) -> f64 {
        self.slope_deg.to_radians().cos()
    }

    /// Porțiunile grinzii, de la stânga la dreapta.
    pub fn parts(&self) -> Vec<BeamPart> {
        let c = self.cos();
        let mut out = Vec::new();
        let mut x = m(0.0);
        let mut push = |kind, len: Length, x: &mut Length| {
            out.push(BeamPart {
                member: out.len(),
                kind,
                x_start: *x,
                projected: len,
                length: len / c,
            });
            *x += len;
        };
        if let Some(l) = self.cantilever_left.filter(|l| l.value > 0.0) {
            push(PartKind::CantileverLeft, l, &mut x);
        }
        for &l in &self.spans {
            push(PartKind::Span, l, &mut x);
        }
        if let Some(l) = self.cantilever_right.filter(|l| l.value > 0.0) {
            push(PartKind::CantileverRight, l, &mut x);
        }
        out
    }

    /// Lungimea totală pe proiecție.
    pub fn total_projected(&self) -> Length {
        self.parts().iter().fold(m(0.0), |a, p| a + p.projected)
    }

    pub fn to_frame(&self, k: Stiffness) -> Result<Frame, BeamError> {
        if self.spans.is_empty() {
            return Err(BeamError::NoSpan);
        }
        if self.supports.len() != self.spans.len() + 1 {
            return Err(BeamError::SupportCount {
                expected: self.spans.len() + 1,
                got: self.supports.len(),
            });
        }
        let tan = self.slope_deg.to_radians().tan();
        let parts = self.parts();
        let mut nodes = vec![Node::new(m(0.0), m(0.0))];
        for p in &parts {
            let x = p.x_start + p.projected;
            nodes.push(Node::new(x, x * tan));
        }
        let members = parts
            .iter()
            .map(|p| Member {
                i: p.member,
                j: p.member + 1,
                e: k.e,
                g: k.g,
                area: k.area,
                inertia: k.inertia,
                shear_factor: 5.0 / 6.0,
                hinge_i: false,
                hinge_j: false,
            })
            .collect();
        let first_support_node = usize::from(self.cantilever_left.is_some_and(|l| l.value > 0.0));
        let supports = self
            .supports
            .iter()
            .enumerate()
            .map(|(i, kind)| {
                let n = first_support_node + i;
                match kind {
                    SupportKind::Pinned => Support::pinned(n),
                    SupportKind::Roller => Support::roller(n),
                    SupportKind::Fixed => Support::fixed(n),
                }
            })
            .collect();
        Ok(Frame {
            nodes,
            members,
            supports,
            segments: 20,
        })
    }

    /// Nodurile modelului în care sunt reazemele (în ordinea din `supports`).
    pub fn support_nodes(&self) -> Vec<usize> {
        let first = usize::from(self.cantilever_left.is_some_and(|l| l.value > 0.0));
        (0..self.supports.len()).map(|i| first + i).collect()
    }

    /// Transformă încărcările utilizatorului în încărcări pe barele modelului.
    pub fn load_case(&self, loads: &[BeamLoad]) -> Result<LoadCase, BeamError> {
        let parts = self.parts();
        let c = self.cos();
        let mut lc = LoadCase::default();
        for ld in loads {
            match *ld {
                BeamLoad::Uniform { q, direction } => {
                    for p in &parts {
                        lc.member_loads
                            .push((p.member, MemberLoad::uniform(q, direction)));
                    }
                }
                BeamLoad::UniformOnPart { part, q, direction } => {
                    let p = parts.get(part).ok_or(BeamError::BadPart)?;
                    lc.member_loads
                        .push((p.member, MemberLoad::uniform(q, direction)));
                }
                BeamLoad::Point { p, x, direction } => {
                    let part = parts
                        .iter()
                        .find(|pt| {
                            x.value >= pt.x_start.value - 1e-9
                                && x.value <= (pt.x_start + pt.projected).value + 1e-9
                        })
                        .ok_or(BeamError::PointOutside)?;
                    let at = (x - part.x_start) / c;
                    let at = if at.value < 0.0 {
                        m(0.0)
                    } else if at > part.length {
                        part.length
                    } else {
                        at
                    };
                    lc.member_loads.push((
                        part.member,
                        MemberLoad::Point {
                            force: p,
                            at,
                            direction,
                        },
                    ));
                }
            }
        }
        Ok(lc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::solve;
    use wc_common::units::{in_kn, in_knm, kn, kn_per_m, mm2, mm4, n_mm2};

    fn stiff() -> Stiffness {
        Stiffness {
            e: n_mm2(11000.0),
            g: n_mm2(690.0),
            area: mm2(20000.0),
            inertia: mm4(100.0 * 200f64.powi(3) / 12.0),
        }
    }

    #[test]
    fn beam_with_overhang() {
        // Deschidere 4 m + consolă 1 m, q = 2: M reazem = −qa²/2 = −1; R_stânga = q(L² − a²)/(2L) = 3.75
        let b = BeamModel {
            cantilever_right: Some(m(1.0)),
            ..BeamModel::simple(m(4.0))
        };
        let f = b.to_frame(stiff()).unwrap();
        let lc = b
            .load_case(&[BeamLoad::Uniform {
                q: kn_per_m(2.0),
                direction: LoadDirection::GravityLength,
            }])
            .unwrap();
        let r = solve(&f, &lc).unwrap();
        assert!((in_knm(r.members[1].stations[0].m) + 1.0).abs() < 1e-9);
        assert!((in_kn(r.reactions[0].fz) - 3.75).abs() < 1e-9);
    }

    #[test]
    fn point_load_on_second_span() {
        let b = BeamModel {
            spans: vec![m(3.0), m(3.0)],
            supports: vec![
                SupportKind::Pinned,
                SupportKind::Roller,
                SupportKind::Roller,
            ],
            cantilever_left: None,
            cantilever_right: None,
            slope_deg: 0.0,
        };
        let lc = b
            .load_case(&[BeamLoad::Point {
                p: kn(10.0),
                x: m(4.5),
                direction: LoadDirection::GravityLength,
            }])
            .unwrap();
        assert_eq!(lc.member_loads[0].0, 1);
        let mut f = b.to_frame(stiff()).unwrap();
        let r_shear = solve(&f, &lc).unwrap();
        for mb in &mut f.members {
            mb.shear_factor = 0.0;
        }
        let r = solve(&f, &lc).unwrap();
        // cu deformația din forfecare reacțiunea scade puțin (≈ 0,6% aici)
        assert!(in_kn(r_shear.reactions[1].fz) < in_kn(r.reactions[1].fz));
        let total: f64 = r.reactions.iter().map(|x| in_kn(x.fz)).sum();
        assert!((total - 10.0).abs() < 1e-9);
        // Forță P la mijlocul deschiderii 2 (grindă continuă cu 2 deschideri egale): R_mijloc = 11/16 P
        assert!(
            (in_kn(r.reactions[1].fz) - 6.875).abs() < 1e-9,
            "{}",
            in_kn(r.reactions[1].fz)
        );
    }

    #[test]
    fn support_count_checked() {
        let b = BeamModel {
            supports: vec![SupportKind::Pinned],
            ..BeamModel::simple(m(4.0))
        };
        assert!(matches!(
            b.to_frame(stiff()),
            Err(BeamError::SupportCount { .. })
        ));
    }

    #[test]
    fn json_shape() {
        let b: BeamModel = serde_json::from_str(
            r#"{"spans":[4.2],"supports":["pinned","roller"],"slope_deg":35}"#,
        )
        .unwrap();
        assert_eq!(b.parts().len(), 1);
        assert!((b.parts()[0].length.value - 4.2 / 35f64.to_radians().cos()).abs() < 1e-9);
    }
}
