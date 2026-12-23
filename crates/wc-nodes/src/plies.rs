//! Cum stau piesele nodului pe grosime când unele sunt din bucăți distanțate (stâlp 2×60 cu gol de
//! 60, clești): câte plane de forfecare are o tijă, ce grosimi străbate și dacă piesele se ating.
//!
//! O piesă distanțată are `pieces` bucăți de grosime `b`, cu golul `gap` între ele, simetric față
//! de planul nodului. Legăturile posibile:
//! - lemn pe lemn, prin tot: piesele se intercalează (grinda în golul stâlpului, cleștii pe
//!   lângă căprior). Cu nA și nB bucăți sunt nA + nB − 1 plane. La mai mult de două plane, EC5
//!   8.1.3(1) cere capacitatea fiecărui plan ca parte dintr-o îmbinare cu trei piese; se ia cea mai
//!   mică dintre cele două așezări (A sau B la mijloc), pe toate planele;
//! - lemn pe lemn, o tăietură: se prinde doar bucata de margine;
//! - placă pe fețe: fiecare placă prinde bucata de sub ea, cu o tăietură;
//! - placă în gol: ca placa în fantă, cu câte o bucată de fiecare parte.
//!
//! Formulele Johansen presupun piese în contact, deci golul trebuie umplut.

use wc_common::{v, CheckResult};
use wc_connections::{fastener_shear, FastenerShear, JointMember, JointSpec, JointType};

use crate::node::{NodeMember, NodeSpec, PlatePosition};

/// Jocul admis între piesele care trebuie să se atingă [mm]
const PLAY: f64 = 5.0;

impl NodeMember {
    /// Piesa e din bucăți distanțate
    pub fn split(&self) -> bool {
        self.pieces > 1 && self.gap > 0.0
    }
    /// Lățimea totală, cu goluri cu tot [mm]
    pub fn overall_b(&self) -> f64 {
        if self.split() {
            let n = self.pieces as f64;
            n * self.b + (n - 1.0) * self.gap
        } else {
            self.b
        }
    }
    /// Bucățile pe grosime, față de planul nodului [mm]
    fn strips(&self) -> Vec<(f64, f64)> {
        let n = if self.split() { self.pieces } else { 1 };
        let x0 = -self.overall_b() / 2.0;
        (0..n)
            .map(|k| x0 + k as f64 * (self.b + self.gap))
            .map(|a| (a, a + self.b))
            .collect()
    }
}

/// Lățimea pe care se suprapun două piese așezate una peste alta [mm]
pub(crate) fn overlap(a: &NodeMember, b: &NodeMember) -> f64 {
    let sb = b.strips();
    a.strips()
        .iter()
        .flat_map(|p| sb.iter().map(move |q| p.1.min(q.1) - p.0.max(q.0)))
        .filter(|w| *w > 0.0)
        .sum()
}

/// Capacitatea unei tije după unghiurile forței.
#[derive(Debug, Clone)]
pub(crate) struct Shear {
    pub spec: JointSpec,
    /// În `spec`, piesa 1 e ținta
    pub swapped: bool,
    /// A doua așezare, la mai mult de două plane
    flip: Option<JointSpec>,
    pub planes: usize,
    /// De câte ori se repetă îmbinarea din `spec` (2 la plăci pe ambele fețe cu câte o tăietură)
    pub faces: f64,
}

impl Shear {
    pub fn new(spec: JointSpec, swapped: bool, faces: f64) -> Self {
        Self {
            planes: spec.joint.shear_planes(),
            spec,
            swapped,
            flip: None,
            faces,
        }
    }
    pub fn at(&self, member: f64, target: f64) -> FastenerShear {
        let (a1, a2) = if self.swapped {
            (target, member)
        } else {
            (member, target)
        };
        let mut r = fastener_shear(&self.spec, a1, a2);
        if let Some(s) = &self.flip {
            let o = fastener_shear(s, a2, a1);
            if o.cap.f_v_rk < r.cap.f_v_rk {
                r = o;
            }
        }
        r.planes = self.planes;
        r
    }
    pub fn label(&self) -> String {
        if self.planes > 2 {
            format!("lemn-lemn, {} tăieri", self.planes)
        } else {
            self.spec.joint.label().into()
        }
    }
}

/// Grosimea prinsă de tije [mm] din piesă și din piesa-țintă
pub(crate) type Held = (f64, f64);

/// Prinderea de placă a unei piese distanțate. `None` = piesa e una singură.
pub(crate) fn on_plate(
    m: &NodeMember,
    pos: PlatePosition,
    plate_t: f64,
    js: &JointSpec,
    checks: &mut Vec<CheckResult>,
    notes: &mut Vec<String>,
) -> Option<(Shear, Held)> {
    if !m.split() {
        return None;
    }
    let mut js = js.clone();
    let (faces, held) = match pos {
        PlatePosition::Slot => {
            js.member1.t = 2.0 * m.b + plate_t;
            if m.pieces != 2 {
                checks.push(CheckResult::new_or_zero(
                    "nod",
                    format!("{}: placa în gol merge doar la două piese", m.name),
                    f64::INFINITY,
                    vec![v("n", m.pieces as f64, "")],
                ));
            }
            fits(&m.name, "placa", m.gap, plate_t, checks);
            (1.0, 2.0 * m.b)
        }
        PlatePosition::OuterOne => {
            notes.push(format!(
                "{}: placa de pe o față prinde doar piesa de sub ea; restul trece prin fururi.",
                m.name
            ));
            (1.0, m.b)
        }
        PlatePosition::OuterBoth | PlatePosition::BothFacesSingle => {
            js.joint = JointType::SteelSingle { plate_t };
            if m.pieces > 2 {
                notes.push(format!(
                    "{}: plăcile prind doar piesele de margine; cele din mijloc se leagă prin fururi.",
                    m.name
                ));
            }
            (2.0, 2.0 * m.b)
        }
    };
    Some((Shear::new(js, false, faces), (held, 0.0)))
}

/// Prinderea lemn pe lemn când piesa sau ținta e distanțată. `None` = amândouă sunt dintr-o bucată.
pub(crate) fn on_timber(
    m: &NodeMember,
    tm: &NodeMember,
    double: bool,
    center: bool,
    js: &JointSpec,
    checks: &mut Vec<CheckResult>,
    notes: &mut Vec<String>,
) -> Option<(Shear, Held)> {
    if !m.split() && !tm.split() {
        return None;
    }
    if !double {
        for x in [m, tm].into_iter().filter(|x| x.split()) {
            notes.push(format!(
                "{}: tijele cu o tăietură prind doar piesa de margine; restul trece prin fururi. Pentru o prindere simetrică alege „două tăieri”.",
                x.name
            ));
        }
        return Some((Shear::new(js.clone(), false, 1.0), (m.b, tm.b)));
    }
    // piesa dintr-o bucată care stă pe laterale e dublă, ca la clești
    let count = |x: &NodeMember, outside: bool| match (x.split(), outside) {
        (true, _) => x.pieces,
        (false, true) => 2,
        (false, false) => 1,
    };
    let (na, nb) = (count(m, !center), count(tm, center));
    if na.abs_diff(nb) > 1 {
        checks.push(CheckResult::new_or_zero(
            "nod",
            format!("{} și {}: piesele se pot intercala", m.name, tm.name),
            f64::INFINITY,
            vec![v("n1", na as f64, ""), v("n2", nb as f64, "")],
        ));
    }
    for (a, b, n) in [(m, tm, na), (tm, m, nb)] {
        if a.split() && n > 1 {
            fits(&a.name, &b.name, a.gap, b.b, checks);
        }
    }
    let side = |x: &NodeMember| JointMember {
        material: x.material,
        t: x.b,
        h: x.h,
    };
    let around = |out: &NodeMember, mid: &NodeMember| JointSpec {
        joint: JointType::TimberDouble,
        member1: side(out),
        member2: Some(side(mid)),
        ..js.clone()
    };
    let planes = (na + nb).max(3) - 1;
    let mut s = Shear::new(
        if nb > na {
            around(tm, m)
        } else {
            around(m, tm)
        },
        nb > na,
        1.0,
    );
    if planes > 2 {
        s = Shear::new(around(m, tm), false, 1.0);
        s.flip = Some(around(tm, m));
        s.planes = planes;
        notes.push(format!(
            "{} și {}: {planes} plane de forfecare pe tijă; fiecare plan are capacitatea celei mai slabe îmbinări cu trei piese din care face parte (EC5 8.1.3).",
            m.name, tm.name
        ));
    }
    Some((s, (na as f64 * m.b, nb as f64 * tm.b)))
}

/// Piesa (sau placa) de grosime `t` intră în golul `gap` și îl umple
fn fits(name: &str, inner: &str, gap: f64, t: f64, out: &mut Vec<CheckResult>) {
    let vals = || vec![v("gol", gap, "mm"), v("t", t, "mm")];
    if t > gap + 0.5 {
        out.push(CheckResult::new_or_zero(
            "nod",
            format!("{name}: {inner} încape în golul dintre piese"),
            t / gap,
            vals(),
        ));
    } else if gap - t > PLAY {
        out.push(CheckResult::new_or_zero(
            "nod",
            format!("{name}: {inner} umple golul dintre piese (altfel pune adaosuri)"),
            gap / t.max(1e-9),
            vals(),
        ));
    }
}

/// Plăcile de pe fețe cer piese la fel de late, altfel nu se așază pe toate
pub(crate) fn flush(spec: &NodeSpec) -> Option<CheckResult> {
    let p = spec.plate.as_ref()?;
    let on: Vec<&NodeMember> = spec
        .members
        .iter()
        .filter(|m| {
            m.groups().any(|g| {
                matches!(g.link, crate::node::Link::Plate)
                    && g.plate_position.unwrap_or(p.position) != PlatePosition::Slot
            })
        })
        .collect();
    if !on.iter().any(|m| m.split()) {
        return None;
    }
    let w = || on.iter().map(|m| m.overall_b());
    let (lo, hi) = (w().fold(f64::INFINITY, f64::min), w().fold(0.0, f64::max));
    (hi - lo > PLAY).then(|| {
        CheckResult::new_or_zero(
            "nod",
            "Plăcile de pe fețe se așază pe toate piesele (aceeași lățime totală)",
            hi / lo,
            vec![v("bmin", lo, "mm"), v("bmax", hi, "mm")],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::tests::{case, truss_node};
    use crate::node::{check_node, Link, NodeReport};
    use wc_connections::{Fastener, FastenerKind};

    /// Stâlp vertical continuu (piesa 0) și o grindă la 90° prinsă cu 2×2 M12, centrată pe el.
    fn cross(post: (f64, usize, f64), beam: (f64, usize, f64), link: Link) -> NodeSpec {
        let mut s = truss_node();
        s.plate = None;
        for (m, (b, pieces, gap)) in s.members.iter_mut().zip([post, beam]) {
            (m.b, m.pieces, m.gap) = (b, pieces, gap);
        }
        s.members[0].group = None;
        let m = &mut s.members[1];
        m.angle_deg = 90.0;
        let g = m.group.as_mut().unwrap();
        (g.link, g.a1, g.a2, g.a3) = (link, 60.0, 60.0, 90.0);
        m.end = -120.0;
        s
    }
    fn timber(double: bool, center: bool) -> Link {
        Link::Timber {
            target: 0,
            double,
            center,
        }
    }
    fn util(r: &NodeReport, what: &str) -> f64 {
        let c = r.cases[0].members.iter().flat_map(|m| &m.checks);
        c.filter(|c| c.title.contains(what))
            .map(|c| c.utilization)
            .fold(0.0, f64::max)
    }
    const SPLIT: (f64, usize, f64) = (60.0, 2, 60.0);
    const SOLID: (f64, usize, f64) = (60.0, 1, 0.0);

    #[test]
    fn beam_between_the_post_pieces_is_a_three_member_joint() {
        // la fel cu nodul în care ținta e descrisă ca dublă, fără gol
        let old = check_node(&cross(SOLID, SOLID, timber(true, true)), &[case(20.0)]);
        let new = check_node(&cross(SPLIT, SOLID, timber(true, true)), &[case(20.0)]);
        assert_eq!(new.groups[0].shear_planes, 2);
        for what in ["Capacitatea", "Despicarea", "netă"] {
            assert!(
                (util(&old, what) - util(&new, what)).abs() < 1e-12,
                "{what}"
            );
        }
        assert!(
            new.geometry.iter().all(|c| c.utilization <= 1.0),
            "{:?}",
            new.geometry
        );
        // cleștii pe lângă un stâlp plin
        let new = check_node(&cross(SOLID, SPLIT, timber(true, false)), &[case(20.0)]);
        let old = check_node(&cross(SOLID, SOLID, timber(true, false)), &[case(20.0)]);
        assert!((util(&old, "Capacitatea") - util(&new, "Capacitatea")).abs() < 1e-12);
        assert!((util(&old, "netă") - util(&new, "netă")).abs() < 1e-12);
    }

    #[test]
    fn gap_must_be_filled() {
        for (gap, bad) in [(50.0, true), (60.0, false), (64.0, false), (90.0, true)] {
            let r = check_node(
                &cross((60.0, 2, gap), SOLID, timber(true, true)),
                &[case(5.0)],
            );
            assert_eq!(r.max_utilization > 1.0, bad, "{gap}");
        }
    }

    #[test]
    fn interleaved_pieces_have_three_planes() {
        let s = cross(SPLIT, SPLIT, timber(true, false));
        let r = check_node(&s, &[case(20.0)]);
        assert_eq!(r.groups[0].shear_planes, 3);
        // aceleași grosimi: fiecare plan e cel mai slab dintre cele două așezări cu trei piese
        let rd = |s: &NodeSpec| check_node(s, &[case(20.0)]).cases[0].bolts[0].rd;
        let a = rd(&cross(SOLID, SOLID, timber(true, true))) / 2.0;
        let b = rd(&cross(SOLID, SOLID, timber(true, false))) / 2.0;
        let have = r.cases[0].bolts[0].rd;
        assert!(
            (have - 3.0 * a.min(b)).abs() < 0.03 * have,
            "{have} {a} {b}"
        );
        // 4 piese nu intră între 2
        let r = check_node(
            &cross(SPLIT, (60.0, 4, 60.0), timber(true, false)),
            &[case(1.0)],
        );
        assert!(r.max_utilization.is_infinite());
    }

    #[test]
    fn single_shear_holds_only_the_outer_piece() {
        let r = check_node(&cross(SPLIT, SOLID, timber(false, false)), &[case(10.0)]);
        let solid = check_node(&cross(SOLID, SOLID, timber(false, false)), &[case(10.0)]);
        assert!((util(&r, "Capacitatea") - util(&solid, "Capacitatea")).abs() < 1e-12);
        assert!(r.notes.iter().any(|n| n.contains("piesa de margine")));
    }

    #[test]
    fn plates_hold_the_piece_under_them() {
        let nails = |split: bool| {
            let mut s = truss_node();
            let p = s.plate.as_mut().unwrap();
            (p.position, p.t) = (PlatePosition::BothFacesSingle, 2.0);
            for m in &mut s.members {
                if split {
                    (m.b, m.pieces, m.gap) = SPLIT;
                } else {
                    m.b = 180.0;
                }
                m.group.as_mut().unwrap().fastener =
                    Fastener::new(FastenerKind::NailRing, 4.0, 50.0, 600.0);
            }
            s
        };
        let (a, b) = (
            check_node(&nails(true), &[case(10.0)]),
            check_node(&nails(false), &[case(10.0)]),
        );
        assert!((util(&a, "Capacitatea") - util(&b, "Capacitatea")).abs() < 1e-12);
        assert!((util(&a, "netă") / util(&b, "netă") - 1.5).abs() < 1e-9);
        // piese cu lățimi diferite sub aceeași placă
        let mut s = nails(true);
        (s.members[1].b, s.members[1].pieces) = (60.0, 1);
        assert!(check_node(&s, &[]).max_utilization > 1.0);
        // placa în gol, ca într-o fantă cu 60 mm de fiecare parte
        let mut s = truss_node();
        for m in &mut s.members {
            (m.b, m.pieces, m.gap) = (60.0, 2, 8.0);
        }
        let mut slot = truss_node();
        for m in &mut slot.members {
            m.b = 128.0;
        }
        let (a, b) = (
            check_node(&s, &[case(30.0)]),
            check_node(&slot, &[case(30.0)]),
        );
        assert!((util(&a, "Capacitatea") - util(&b, "Capacitatea")).abs() < 1e-12);
        assert!(a.geometry.iter().all(|c| c.utilization <= 1.0));
    }

    #[test]
    fn contact_only_where_the_pieces_overlap() {
        let at = |b, pieces, gap| {
            let mut m = truss_node().members[0].clone();
            (m.b, m.pieces, m.gap) = (b, pieces, gap);
            m
        };
        assert_eq!(overlap(&at(60.0, 1, 0.0), &at(60.0, 2, 60.0)), 0.0);
        assert_eq!(overlap(&at(180.0, 1, 0.0), &at(60.0, 2, 60.0)), 120.0);
        assert_eq!(overlap(&at(100.0, 1, 0.0), &at(80.0, 1, 0.0)), 80.0);
    }
}
