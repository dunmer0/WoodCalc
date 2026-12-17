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
    /// Articulații (înnădiri): abscisele pe proiecție, de la capătul din stânga [m].
    /// Pe un reazem = înnădire pe reazem; în câmp = articulație de tip Gerber.
    #[serde(with = "lengths_m", default)]
    pub hinges: Vec<Length>,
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
    /// Uniform distribuită între abscisele `x1` și `x2` (pe proiecție, de la capătul din stânga)
    UniformRange {
        #[serde(with = "serde_m")]
        x1: Length,
        #[serde(with = "serde_m")]
        x2: Length,
        #[serde(with = "serde_kn_per_m")]
        q: LineLoad,
        direction: LoadDirection,
    },
    /// Liniar variabilă (trapez / triunghi) între abscisele `x1` (valoarea `q1`) și `x2`
    /// (valoarea `q2`), pe proiecție, de la capătul din stânga
    LinearRange {
        #[serde(with = "serde_m")]
        x1: Length,
        #[serde(with = "serde_m")]
        x2: Length,
        #[serde(with = "serde_kn_per_m")]
        q1: LineLoad,
        #[serde(with = "serde_kn_per_m")]
        q2: LineLoad,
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
    HingeOutside,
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
            BeamError::HingeOutside => write!(
                f,
                "articulația trebuie să fie în interiorul grinzii, nu la capete"
            ),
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
            hinges: vec![],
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
        let c = self.cos();
        let mut members: Vec<Member> = parts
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
                hinges: vec![],
            })
            .collect();
        for &h in &self.hinges {
            let x = h.value;
            let pi = parts
                .iter()
                .position(|p| x <= (p.x_start + p.projected).value + 1e-9)
                .ok_or(BeamError::HingeOutside)?;
            let p = &parts[pi];
            let (x0, x1) = (p.x_start.value, (p.x_start + p.projected).value);
            if (x - x1).abs() < 1e-6 {
                if pi + 1 == parts.len() {
                    return Err(BeamError::HingeOutside);
                }
                members[pi].hinge_j = true;
            } else if (x - x0).abs() < 1e-6 {
                if pi == 0 {
                    return Err(BeamError::HingeOutside);
                }
                members[pi - 1].hinge_j = true;
            } else {
                members[pi].hinges.push((x - x0) / c);
            }
        }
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

    /// Încărcare liniar variabilă între două abscise (pe proiecție), împărțită pe porțiunile grinzii.
    fn range_loads(
        &self,
        parts: &[BeamPart],
        lc: &mut LoadCase,
        (x1, q1): (Length, LineLoad),
        (x2, q2): (Length, LineLoad),
        direction: LoadDirection,
    ) {
        let c = self.cos();
        let ((lo, qlo), (hi, qhi)) = if x1.value <= x2.value {
            ((x1.value, q1), (x2.value, q2))
        } else {
            ((x2.value, q2), (x1.value, q1))
        };
        let q_at = |x: f64| {
            if hi - lo < 1e-12 {
                qlo
            } else {
                qlo + (qhi - qlo) * ((x - lo) / (hi - lo))
            }
        };
        for p in parts {
            let (x0, xe) = (p.x_start.value, (p.x_start + p.projected).value);
            let (a, b) = (lo.max(x0), hi.min(xe));
            if b - a > 1e-9 {
                lc.member_loads.push((
                    p.member,
                    MemberLoad::Distributed {
                        q_start: q_at(a),
                        q_end: q_at(b),
                        a: m((a - x0) / c),
                        b: Some(m((b - x0) / c)),
                        direction,
                    },
                ));
            }
        }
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
                BeamLoad::UniformRange {
                    x1,
                    x2,
                    q,
                    direction,
                } => self.range_loads(&parts, &mut lc, (x1, q), (x2, q), direction),
                BeamLoad::LinearRange {
                    x1,
                    x2,
                    q1,
                    q2,
                    direction,
                } => self.range_loads(&parts, &mut lc, (x1, q1), (x2, q2), direction),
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
            hinges: vec![],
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

    fn two_spans(hinges: Vec<f64>) -> BeamModel {
        BeamModel {
            spans: vec![m(4.0), m(4.0)],
            supports: vec![
                SupportKind::Pinned,
                SupportKind::Roller,
                SupportKind::Roller,
            ],
            cantilever_left: None,
            cantilever_right: None,
            slope_deg: 0.0,
            hinges: hinges.into_iter().map(m).collect(),
        }
    }

    fn solve_uniform(b: &BeamModel) -> crate::FrameResult {
        let lc = b
            .load_case(&[BeamLoad::Uniform {
                q: kn_per_m(1.0),
                direction: LoadDirection::GravityLength,
            }])
            .unwrap();
        solve(&b.to_frame(stiff()).unwrap(), &lc).unwrap()
    }

    #[test]
    fn hinge_over_support_gives_simple_spans() {
        // Înnădire pe reazemul din mijloc: două grinzi simplu rezemate, R = 2 / 4 / 2, M reazem = 0
        let r = solve_uniform(&two_spans(vec![4.0]));
        let rz: Vec<f64> = r.reactions.iter().map(|x| in_kn(x.fz)).collect();
        for (a, b) in rz.iter().zip([2.0, 4.0, 2.0]) {
            assert!((a - b).abs() < 1e-9, "{rz:?}");
        }
        assert!(in_knm(r.members[1].stations[0].m).abs() < 1e-9);
    }

    #[test]
    fn gerber_hinge_in_span() {
        // Articulație la 1 m în deschiderea 2: grinda suspendată de 3 m dă 1,5 kN în articulație,
        // M reazem = −(1,5·1 + 1·1²/2) = −2,0 kNm, iar M în articulație = 0
        let r = solve_uniform(&two_spans(vec![5.0]));
        let st = &r.members[1].stations;
        assert!((in_knm(st[0].m) + 2.0).abs() < 1e-9, "{}", in_knm(st[0].m));
        let at_hinge = st.iter().find(|s| (s.x.value - 1.0).abs() < 1e-9).unwrap();
        assert!(in_knm(at_hinge.m).abs() < 1e-9);
        // capătul de la reazemul din dreapta primește R = 1,5
        assert!((in_kn(r.reactions[2].fz) - 1.5).abs() < 1e-9);
    }

    #[test]
    fn linear_range_across_support() {
        // triunghi 0 → 4 pe x ∈ [0, 8] (q = x/2), articulație pe reazemul din mijloc:
        // stânga: q 0→2 pe 4 m → R = 4/3 și 8/3; dreapta: trapez 2→4 = 2 uniform + triunghi 0→2
        // → R mijloc += 4 + 4/3, R dreapta = 4 + 8/3
        let b = two_spans(vec![4.0]);
        let lc = b
            .load_case(&[BeamLoad::LinearRange {
                x1: m(8.0),
                x2: m(0.0),
                q1: kn_per_m(4.0),
                q2: kn_per_m(0.0),
                direction: LoadDirection::GravityLength,
            }])
            .unwrap();
        let r = solve(&b.to_frame(stiff()).unwrap(), &lc).unwrap();
        let rz: Vec<f64> = r.reactions.iter().map(|x| in_kn(x.fz)).collect();
        for (a, e) in rz
            .iter()
            .zip([4.0 / 3.0, 8.0 / 3.0 + 4.0 / 3.0 + 4.0, 4.0 + 8.0 / 3.0])
        {
            assert!((a - e).abs() < 1e-9, "{rz:?}");
        }
    }

    #[test]
    fn uniform_range_across_support() {
        // q = 1 pe x ∈ [3, 5] peste reazemul din mijloc, cu articulație pe reazem:
        // fiecare grindă de 4 m are 1 m încărcat lângă reazem → R capăt = 1·0,5/4, R mijloc = 2 − 2·0,125
        let b = two_spans(vec![4.0]);
        let lc = b
            .load_case(&[BeamLoad::UniformRange {
                x1: m(3.0),
                x2: m(5.0),
                q: kn_per_m(1.0),
                direction: LoadDirection::GravityLength,
            }])
            .unwrap();
        let r = solve(&b.to_frame(stiff()).unwrap(), &lc).unwrap();
        let rz: Vec<f64> = r.reactions.iter().map(|x| in_kn(x.fz)).collect();
        for (a, e) in rz.iter().zip([0.125, 1.75, 0.125]) {
            assert!((a - e).abs() < 1e-9, "{rz:?}");
        }
    }

    #[test]
    fn hinge_at_end_rejected() {
        assert!(matches!(
            two_spans(vec![8.0]).to_frame(stiff()),
            Err(BeamError::HingeOutside)
        ));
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
