//! Geometria parametrică a fermelor de lemn (fără încărcări și fără calcul).
//!
//! - ferme de acoperiș triunghiulare, în două ape, cu streașină opțională: cu pop central,
//!   Fink (W), Howe și Pratt
//! - grinzi cu zăbrele cu tălpi paralele: Pratt, Howe, Warren (cu sau fără montanți)
//!
//! Coordonatele sunt în m, cu x spre dreapta și z în sus; originea este nodul de reazem din
//! stânga (pe talpa inferioară). Reazemele sunt la capetele tălpii inferioare.

// Indexarea explicită a nodurilor e mai lizibilă decât iteratorii.
#![allow(clippy::needless_range_loop)]

use serde::{Deserialize, Serialize};

/// Zăbrelele fermelor de acoperiș (triunghiulare).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoofWeb {
    /// Pop central (2 panouri pe talpa inferioară)
    KingPost,
    /// Fink / W: talpa inferioară în 3 panouri, câte un nod la mijlocul fiecărei tălpi superioare
    Fink,
    /// Montanți întinși, diagonale comprimate (spre coamă diagonalele coboară spre centru)
    Howe,
    /// Montanți comprimați, diagonale întinse
    Pratt,
    /// Fermă de mansardă: cameră între doi montanți, grindă de tavan (clește) sus,
    /// talpa inferioară încovoiată (planșeul mansardei)
    Attic,
    /// Fermă foarfecă: tălpile inferioare urcă de la reazeme, se încrucișează la mijloc și se
    /// prind de talpa superioară de pe partea opusă; pop central de la încrucișare la coamă
    Scissor,
}

/// Zăbrelele grinzilor cu zăbrele cu tălpi paralele.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParallelWeb {
    /// Montanți comprimați, diagonale întinse
    Pratt,
    /// Montanți întinși, diagonale comprimate
    Howe,
    /// Diagonale alternante (noduri pe talpa inferioară la mijlocul panourilor), montanți la capete
    Warren,
    /// Warren cu montanți în toate nodurile tălpii superioare
    WarrenVerticals,
}

fn default_panels() -> usize {
    4
}

/// Tipul și dimensiunile fermei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrussType {
    /// Fermă de acoperiș în două ape, simetrică
    Roof {
        web: RoofWeb,
        /// Deschiderea între reazeme [m]
        span: f64,
        /// Panta apelor [°]
        slope_deg: f64,
        /// Streașina: prelungirea tălpii superioare dincolo de reazem [m, pe orizontală]
        #[serde(default)]
        overhang: f64,
        /// Numărul de panouri pe talpa inferioară (Howe / Pratt; număr par, minim 4)
        #[serde(default = "default_panels")]
        panels: usize,
        /// Mansardă: lățimea camerei între montanți [m] (implicit 0,45·L)
        #[serde(default)]
        room_width: Option<f64>,
        /// Mansardă: cota grinzii de tavan [m] (implicit 2,4 m, sub coamă)
        #[serde(default)]
        room_height: Option<f64>,
        /// Foarfecă: panta tălpilor inferioare [°] (implicit jumătate din înălțimea coamei)
        #[serde(default)]
        bottom_slope_deg: Option<f64>,
    },
    /// Grindă cu zăbrele cu tălpi paralele, rezemată la capetele tălpii inferioare
    Parallel {
        web: ParallelWeb,
        span: f64,
        /// Înălțimea între axele tălpilor [m]
        height: f64,
        /// Numărul de panouri pe talpa superioară (Pratt / Howe: număr par; minim 2)
        #[serde(default = "default_panels")]
        panels: usize,
    },
    /// Fermă desenată de utilizator: noduri și bare oarecare
    Custom(CustomTruss),
}

/// O bară a fermei desenate de utilizator.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CustomBar {
    pub i: usize,
    pub j: usize,
    pub role: Role,
    /// Prinderea la capătul i / j: `None` = automat (zăbrelele articulate, tălpile continue
    /// peste nodurile unde continuă în linie dreaptă), `Some(true)` = articulat, `Some(false)` = rigid
    #[serde(default)]
    pub hinge_i: Option<bool>,
    #[serde(default)]
    pub hinge_j: Option<bool>,
}

/// Tipul unui reazem al fermei.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportType {
    /// Articulație: blochează deplasarea pe verticală și pe orizontală
    Pinned,
    /// Reazem simplu: blochează doar deplasarea pe verticală
    Roller,
}

/// Un reazem: nodul și tipul lui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrussSupport {
    pub node: usize,
    pub kind: SupportType,
}

impl TrussSupport {
    pub fn pinned(node: usize) -> Self {
        Self {
            node,
            kind: SupportType::Pinned,
        }
    }
    pub fn roller(node: usize) -> Self {
        Self {
            node,
            kind: SupportType::Roller,
        }
    }
}

/// Reazemele în JSON: lista nouă sau perechea veche [articulație, reazem simplu].
fn de_supports<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<TrussSupport>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Pair([usize; 2]),
        List(Vec<TrussSupport>),
    }
    Ok(match Either::deserialize(d)? {
        Either::Pair([a, b]) => vec![TrussSupport::pinned(a), TrussSupport::roller(b)],
        Either::List(l) => l,
    })
}

/// Fermă din noduri și bare oarecare, cu oricâte reazeme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomTruss {
    /// Nodurile [x, z] în m
    pub nodes: Vec<[f64; 2]>,
    pub bars: Vec<CustomBar>,
    /// Reazemele (cel puțin două, cel puțin o articulație)
    #[serde(deserialize_with = "de_supports")]
    pub supports: Vec<TrussSupport>,
}

/// Rolul unei bare în fermă (fiecare rol are propria secțiune).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    TopChord,
    BottomChord,
    Diagonal,
    Vertical,
    /// Clește / grindă de tavan (ferma de mansardă)
    Collar,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::TopChord => "talpă superioară",
            Role::BottomChord => "talpă inferioară",
            Role::Diagonal => "diagonală",
            Role::Vertical => "montant",
            Role::Collar => "clește",
        }
    }
    fn prefix(self) -> &'static str {
        match self {
            Role::TopChord => "TS",
            Role::BottomChord => "TI",
            Role::Diagonal => "D",
            Role::Vertical => "M",
            Role::Collar => "C",
        }
    }
}

/// O bară: de la nodul `i` la nodul `j`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub i: usize,
    pub j: usize,
    pub role: Role,
    pub name: String,
    /// Prinderea aleasă de utilizator la capete (`None` = automat)
    #[serde(default)]
    pub hinge_i: Option<bool>,
    #[serde(default)]
    pub hinge_j: Option<bool>,
}

/// Geometria fermei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussLayout {
    /// Nodurile [x, z] în m
    pub nodes: Vec<[f64; 2]>,
    pub bars: Vec<Bar>,
    /// Barele tălpii superioare din stânga, de la streașină spre coamă (orientate tot așa);
    /// la tălpile paralele: toată talpa superioară, de la stânga la dreapta
    pub top_left: Vec<usize>,
    /// Barele tălpii superioare din dreapta, de la streașină spre coamă (doar fermele de acoperiș)
    pub top_right: Vec<usize>,
    /// Barele tălpii inferioare, de la stânga la dreapta
    pub bottom: Vec<usize>,
    /// Reazemele, de la stânga la dreapta (la tipurile parametrice: articulație la stânga,
    /// reazem simplu la dreapta)
    pub supports: Vec<TrussSupport>,
    pub span: f64,
    /// Înălțimea maximă a fermei (la coamă sau între tălpi) [m]
    pub height: f64,
    /// Panta tălpii superioare [°] (0 la tălpi paralele)
    pub slope_deg: f64,
    /// Streașina [m, pe orizontală]
    pub overhang: f64,
}

impl TrussLayout {
    pub fn bar_length(&self, b: usize) -> f64 {
        let (a, c) = (self.nodes[self.bars[b].i], self.nodes[self.bars[b].j]);
        ((c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2)).sqrt()
    }

    /// Lungimile pe orizontală ale barelor dintr-o talpă (în ordinea dată).
    pub fn projections(&self, chord: &[usize]) -> Vec<f64> {
        chord
            .iter()
            .map(|&b| (self.nodes[self.bars[b].j][0] - self.nodes[self.bars[b].i][0]).abs())
            .collect()
    }

    /// Acoperiș în pantă (zăpada pe două ape și vântul pe zone): o talpă superioară înclinată.
    pub fn is_roof(&self) -> bool {
        self.bars
            .iter()
            .filter(|b| b.role == Role::TopChord)
            .any(|b| {
                let (a, c) = (self.nodes[b.i], self.nodes[b.j]);
                (c[1] - a[1]).abs() > 0.05 * (c[0] - a[0]).abs()
            })
    }

    /// Panta barei [°], față de orizontală (0…90).
    pub fn bar_slope_deg(&self, b: usize) -> f64 {
        let (a, c) = (self.nodes[self.bars[b].i], self.nodes[self.bars[b].j]);
        (c[1] - a[1]).abs().atan2((c[0] - a[0]).abs()).to_degrees()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum TrussError {
    Span,
    Slope,
    Height,
    Overhang,
    Panels(String),
    Custom(String),
}

impl std::fmt::Display for TrussError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrussError::Span => write!(f, "Deschiderea fermei trebuie să fie pozitivă"),
            TrussError::Slope => write!(f, "Panta fermei trebuie să fie între 5° și 75°"),
            TrussError::Height => write!(f, "Înălțimea fermei trebuie să fie pozitivă"),
            TrussError::Overhang => {
                write!(
                    f,
                    "Streașina trebuie să fie pozitivă și mai mică decât jumătate din deschidere"
                )
            }
            TrussError::Panels(s) | TrussError::Custom(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for TrussError {}

#[derive(Default)]
struct Builder {
    nodes: Vec<[f64; 2]>,
    bars: Vec<Bar>,
}

impl Builder {
    fn node(&mut self, x: f64, z: f64) -> usize {
        self.nodes.push([x, z]);
        self.nodes.len() - 1
    }
    fn bar(&mut self, i: usize, j: usize, role: Role) -> usize {
        self.bars.push(Bar {
            i,
            j,
            role,
            name: String::new(),
            hinge_i: None,
            hinge_j: None,
        });
        self.bars.len() - 1
    }
    /// Numele barelor: pe roluri, de la stânga la dreapta (după mijlocul barei).
    fn name_bars(&mut self) {
        for role in [
            Role::TopChord,
            Role::BottomChord,
            Role::Diagonal,
            Role::Vertical,
            Role::Collar,
        ] {
            let mut idx: Vec<usize> = (0..self.bars.len())
                .filter(|&b| self.bars[b].role == role)
                .collect();
            let mid = |b: &Bar| {
                let (a, c) = (self.nodes[b.i], self.nodes[b.j]);
                ((a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0)
            };
            idx.sort_by(|&a, &b| {
                let (ma, mb) = (mid(&self.bars[a]), mid(&self.bars[b]));
                ma.0.total_cmp(&mb.0).then(ma.1.total_cmp(&mb.1))
            });
            for (k, b) in idx.into_iter().enumerate() {
                self.bars[b].name = format!("{}{}", role.prefix(), k + 1);
            }
        }
    }
}

fn even_panels(n: usize, min: usize) -> Result<(), TrussError> {
    if n < min || !n.is_multiple_of(2) || n > 40 {
        return Err(TrussError::Panels(format!(
            "Numărul de panouri trebuie să fie par, între {min} și 40"
        )));
    }
    Ok(())
}

/// Construiește geometria fermei.
pub fn layout(t: &TrussType) -> Result<TrussLayout, TrussError> {
    match *t {
        TrussType::Roof {
            web,
            span,
            slope_deg,
            overhang,
            bottom_slope_deg,
            ..
        } if web == RoofWeb::Scissor => scissor(span, slope_deg, overhang, bottom_slope_deg),
        TrussType::Roof {
            web,
            span,
            slope_deg,
            overhang,
            panels,
            room_width,
            room_height,
            ..
        } => roof(
            web,
            span,
            slope_deg,
            overhang,
            panels,
            (room_width, room_height),
        ),
        TrussType::Parallel {
            web,
            span,
            height,
            panels,
        } => parallel(web, span, height, panels),
        TrussType::Custom(ref c) => custom(c),
    }
}

impl TrussLayout {
    /// Fermă desenată pornind de la această geometrie (șablon editabil).
    pub fn to_custom(&self) -> CustomTruss {
        CustomTruss {
            nodes: self.nodes.clone(),
            bars: self
                .bars
                .iter()
                .map(|b| CustomBar {
                    i: b.i,
                    j: b.j,
                    role: b.role,
                    hinge_i: b.hinge_i,
                    hinge_j: b.hinge_j,
                })
                .collect(),
            supports: self.supports.clone(),
        }
    }
}

fn custom(c: &CustomTruss) -> Result<TrussLayout, TrussError> {
    let err = |s: String| Err(TrussError::Custom(s));
    let nn = c.nodes.len();
    if nn < 3 || c.bars.len() < 3 {
        return err("Ferma trebuie să aibă cel puțin 3 noduri și 3 bare".into());
    }
    if c.nodes.iter().flatten().any(|v| !v.is_finite()) {
        return err("Coordonatele nodurilor trebuie să fie numere".into());
    }
    let mut supports = c.supports.clone();
    if supports.len() < 2 {
        return err("Ferma trebuie să aibă cel puțin două reazeme".into());
    }
    if supports.iter().any(|s| s.node >= nn) {
        return err("Un reazem e pus pe un nod inexistent".into());
    }
    if supports
        .iter()
        .enumerate()
        .any(|(k, s)| supports[..k].iter().any(|o| o.node == s.node))
    {
        return err("Un nod are două reazeme".into());
    }
    if !supports.iter().any(|s| s.kind == SupportType::Pinned) {
        return err(
            "Cel puțin un reazem trebuie să fie articulație (să preia forța orizontală)".into(),
        );
    }
    supports.sort_by(|a, b| c.nodes[a.node][0].total_cmp(&c.nodes[b.node][0]));
    let mut b = Builder {
        nodes: c.nodes.clone(),
        bars: Vec::new(),
    };
    for (k, bar) in c.bars.iter().enumerate() {
        if bar.i >= nn || bar.j >= nn || bar.i == bar.j {
            return err(format!("Bara {} leagă noduri inexistente", k + 1));
        }
        let (a, d) = (c.nodes[bar.i], c.nodes[bar.j]);
        if ((d[0] - a[0]).powi(2) + (d[1] - a[1]).powi(2)).sqrt() < 1e-3 {
            return err(format!("Bara {} are lungime nulă", k + 1));
        }
        if c.bars[..k]
            .iter()
            .any(|o| (o.i == bar.i && o.j == bar.j) || (o.i == bar.j && o.j == bar.i))
        {
            return err(format!("Bara {} e dublată", k + 1));
        }
        let k = b.bar(bar.i, bar.j, bar.role);
        b.bars[k].hinge_i = bar.hinge_i;
        b.bars[k].hinge_j = bar.hinge_j;
    }
    if let Some(n) = (0..nn).find(|&n| !c.bars.iter().any(|x| x.i == n || x.j == n)) {
        return err(format!("Nodul {} nu e legat de nicio bară", n + 1));
    }
    b.name_bars();
    let xs = |n: usize| c.nodes[n][0];
    // coama: cel mai înalt nod al tălpii superioare
    let top: Vec<usize> = (0..b.bars.len())
        .filter(|&k| b.bars[k].role == Role::TopChord)
        .collect();
    let ridge_x = top
        .iter()
        .flat_map(|&k| [b.bars[k].i, b.bars[k].j])
        .max_by(|&p, &q| c.nodes[p][1].total_cmp(&c.nodes[q][1]))
        .map(xs)
        .unwrap_or_else(|| (xs(supports[0].node) + xs(supports[supports.len() - 1].node)) / 2.0);
    let mid = |k: usize| (xs(b.bars[k].i) + xs(b.bars[k].j)) / 2.0;
    let bottom: Vec<usize> = (0..b.bars.len())
        .filter(|&k| b.bars[k].role == Role::BottomChord)
        .collect();
    let bottom = lowest(&b, &bottom);
    let zmin = c.nodes.iter().map(|n| n[1]).fold(f64::MAX, f64::min);
    let zmax = c.nodes.iter().map(|n| n[1]).fold(f64::MIN, f64::max);
    Ok(TrussLayout {
        top_left: top.iter().copied().filter(|&k| mid(k) < ridge_x).collect(),
        top_right: top.iter().copied().filter(|&k| mid(k) >= ridge_x).collect(),
        bottom,
        span: xs(supports[supports.len() - 1].node) - xs(supports[0].node),
        supports,
        height: zmax - zmin,
        slope_deg: 0.0,
        overhang: 0.0,
        nodes: b.nodes,
        bars: b.bars,
    })
}

/// Barele de talpă inferioară care nu au altă talpă inferioară dedesubt: la ferma foarfecă doar
/// ele formează tavanul (jumătățile de sus ale tălpilor sunt în interiorul fermei).
fn lowest(b: &Builder, bottom: &[usize]) -> Vec<usize> {
    let ends = |k: usize| {
        let (p, q) = (b.nodes[b.bars[k].i], b.nodes[b.bars[k].j]);
        if p[0] <= q[0] {
            (p, q)
        } else {
            (q, p)
        }
    };
    bottom
        .iter()
        .copied()
        .filter(|&k| {
            let (p, q) = ends(k);
            let (x, z) = ((p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0);
            !bottom.iter().any(|&o| {
                let (c, d) = ends(o);
                o != k
                    && c[0] < x
                    && x < d[0]
                    && c[1] + (d[1] - c[1]) * (x - c[0]) / (d[0] - c[0]) < z - 1e-6
            })
        })
        .collect()
}

/// Panta, deschiderea și streașina unei ferme de acoperiș.
fn check_roof(l: f64, slope_deg: f64, overhang: f64) -> Result<(), TrussError> {
    if l.is_nan() || l <= 0.0 {
        return Err(TrussError::Span);
    }
    if !(5.0..=75.0).contains(&slope_deg) {
        return Err(TrussError::Slope);
    }
    if !(overhang >= 0.0 && overhang < l / 2.0) {
        return Err(TrussError::Overhang);
    }
    Ok(())
}

/// Ferma foarfecă: fiecare talpă inferioară merge de la reazem, prin încrucișarea de la mijloc,
/// până în talpa superioară opusă.
fn scissor(
    l: f64,
    slope_deg: f64,
    overhang: f64,
    bottom_slope_deg: Option<f64>,
) -> Result<TrussLayout, TrussError> {
    check_roof(l, slope_deg, overhang)?;
    let ta = slope_deg.to_radians().tan();
    let tb = bottom_slope_deg.map_or(ta / 2.0, |d| d.to_radians().tan());
    if !(tb > 0.02 && tb < 0.85 * ta) {
        return Err(TrussError::Custom(format!(
            "Panta tălpilor inferioare trebuie să fie între 2° și {:.0}° (sub panta acoperișului)",
            (0.85 * ta).atan().to_degrees().floor()
        )));
    }
    let mut b = Builder::default();
    let (left, right) = (b.node(0.0, 0.0), b.node(l, 0.0));
    let cross = b.node(l / 2.0, l / 2.0 * tb);
    let ridge = b.node(l / 2.0, l / 2.0 * ta);
    // talpa din stânga ajunge pe apa din dreapta la x·tan β = (L − x)·tan α
    let x = l * ta / (ta + tb);
    let (on_left, on_right) = (b.node(l - x, x * tb), b.node(x, x * tb));
    let mut top_left = Vec::new();
    let mut top_right = Vec::new();
    if overhang > 0.0 {
        let ol = b.node(-overhang, -overhang * ta);
        let or = b.node(l + overhang, -overhang * ta);
        top_left.push(b.bar(ol, left, Role::TopChord));
        top_right.push(b.bar(or, right, Role::TopChord));
    }
    for (side, start, mid) in [
        (&mut top_left, left, on_left),
        (&mut top_right, right, on_right),
    ] {
        side.push(b.bar(start, mid, Role::TopChord));
        side.push(b.bar(mid, ridge, Role::TopChord));
    }
    let bottom = vec![
        b.bar(left, cross, Role::BottomChord),
        b.bar(cross, right, Role::BottomChord),
    ];
    b.bar(cross, on_right, Role::BottomChord);
    b.bar(on_left, cross, Role::BottomChord);
    b.bar(cross, ridge, Role::Vertical);
    b.name_bars();
    Ok(TrussLayout {
        nodes: b.nodes,
        bars: b.bars,
        top_left,
        top_right,
        bottom,
        supports: vec![TrussSupport::pinned(left), TrussSupport::roller(right)],
        span: l,
        height: l / 2.0 * ta,
        slope_deg,
        overhang,
    })
}

fn roof(
    web: RoofWeb,
    l: f64,
    slope_deg: f64,
    overhang: f64,
    panels: usize,
    (room_width, room_height): (Option<f64>, Option<f64>),
) -> Result<TrussLayout, TrussError> {
    check_roof(l, slope_deg, overhang)?;
    let tan = slope_deg.to_radians().tan();
    let rise = |x: f64| if x <= l / 2.0 { x * tan } else { (l - x) * tan };
    // abscisele nodurilor de pe talpa inferioară și de pe talpa superioară (fără reazeme)
    let (xb, xt): (Vec<f64>, Vec<f64>) = match web {
        RoofWeb::Scissor => unreachable!("ferma foarfecă are geometria ei"),
        RoofWeb::KingPost => (vec![0.0, l / 2.0, l], vec![l / 2.0]),
        RoofWeb::Fink => (
            vec![0.0, l / 3.0, 2.0 * l / 3.0, l],
            vec![l / 4.0, l / 2.0, 3.0 * l / 4.0],
        ),
        RoofWeb::Attic => {
            let w = room_width.unwrap_or(0.45 * l);
            let xa = (l - w) / 2.0;
            let hc = room_height.unwrap_or_else(|| (2.4f64).min(0.8 * l / 2.0 * tan));
            let xc = hc / tan;
            if !(w > 0.0 && xa > 0.05 * l) {
                return Err(TrussError::Custom(
                    "Lățimea camerei trebuie să fie pozitivă și mai mică decât deschiderea".into(),
                ));
            }
            if !(hc > rise(xa) + 0.05 && hc < l / 2.0 * tan - 0.05) {
                return Err(TrussError::Custom(format!(
                    "Grinda de tavan trebuie să fie între capul montanților ({:.2} m) și coamă ({:.2} m)",
                    rise(xa),
                    l / 2.0 * tan
                )));
            }
            (
                vec![0.0, xa, l - xa, l],
                vec![xa / 2.0, xa, xc, l / 2.0, l - xc, l - xa, l - xa / 2.0],
            )
        }
        RoofWeb::Howe | RoofWeb::Pratt => {
            even_panels(panels, 4)?;
            let d = l / panels as f64;
            (
                (0..=panels).map(|i| i as f64 * d).collect(),
                (1..panels).map(|i| i as f64 * d).collect(),
            )
        }
    };
    let mut b = Builder::default();
    let bn: Vec<usize> = xb.iter().map(|&x| b.node(x, 0.0)).collect();
    let tn: Vec<usize> = xt.iter().map(|&x| b.node(x, rise(x))).collect();
    let ridge = tn[xt
        .iter()
        .position(|&x| (x - l / 2.0).abs() < 1e-9)
        .expect("coama")];
    let last = bn.len() - 1;

    // talpa superioară: streașină (opțional), apoi de la reazem spre coamă
    let mut top_left = Vec::new();
    let mut top_right = Vec::new();
    if overhang > 0.0 {
        let ol = b.node(-overhang, -overhang * tan);
        let or = b.node(l + overhang, -overhang * tan);
        top_left.push(b.bar(ol, bn[0], Role::TopChord));
        top_right.push(b.bar(or, bn[last], Role::TopChord));
    }
    let left_chain: Vec<usize> = std::iter::once(bn[0])
        .chain(
            xt.iter()
                .zip(&tn)
                .filter(|(&x, _)| x <= l / 2.0 + 1e-9)
                .map(|(_, &n)| n),
        )
        .collect();
    let right_chain: Vec<usize> = std::iter::once(bn[last])
        .chain(
            xt.iter()
                .zip(&tn)
                .rev()
                .filter(|(&x, _)| x >= l / 2.0 - 1e-9)
                .map(|(_, &n)| n),
        )
        .collect();
    for w in left_chain.windows(2) {
        top_left.push(b.bar(w[0], w[1], Role::TopChord));
    }
    for w in right_chain.windows(2) {
        top_right.push(b.bar(w[0], w[1], Role::TopChord));
    }
    let bottom: Vec<usize> = bn
        .windows(2)
        .map(|w| b.bar(w[0], w[1], Role::BottomChord))
        .collect();

    match web {
        RoofWeb::Scissor => {}
        RoofWeb::KingPost => {
            b.bar(bn[1], ridge, Role::Vertical);
        }
        RoofWeb::Fink => {
            b.bar(bn[1], tn[0], Role::Diagonal);
            b.bar(bn[1], ridge, Role::Diagonal);
            b.bar(bn[2], ridge, Role::Diagonal);
            b.bar(bn[2], tn[2], Role::Diagonal);
        }
        RoofWeb::Attic => {
            // tn: 0 = mijlocul tălpii de jos a apei, 1 = capul montantului, 2 = grinda de tavan,
            // 3 = coama, 4…6 în oglindă
            b.bar(bn[1], tn[1], Role::Vertical);
            b.bar(bn[2], tn[5], Role::Vertical);
            b.bar(bn[1], tn[0], Role::Diagonal);
            b.bar(bn[2], tn[6], Role::Diagonal);
            let hc = b.nodes[tn[2]][1];
            let cm = b.node(l / 2.0, hc);
            b.bar(tn[2], cm, Role::Collar);
            b.bar(cm, tn[4], Role::Collar);
            b.bar(cm, ridge, Role::Vertical);
        }
        RoofWeb::Howe | RoofWeb::Pratt => {
            let n = panels;
            // tn[k] este deasupra lui bn[k + 1]
            let top = |i: usize| tn[i - 1];
            for i in 1..n {
                b.bar(bn[i], top(i), Role::Vertical);
            }
            for i in 1..n / 2 {
                let j = n - i;
                if web == RoofWeb::Howe {
                    // diagonalele coboară spre centru: de la nodul de sus spre talpa de lângă centru
                    b.bar(top(i), bn[i + 1], Role::Diagonal);
                    b.bar(top(j), bn[j - 1], Role::Diagonal);
                } else {
                    b.bar(bn[i], top(i + 1), Role::Diagonal);
                    b.bar(bn[j], top(j - 1), Role::Diagonal);
                }
            }
        }
    }
    b.name_bars();
    Ok(TrussLayout {
        nodes: b.nodes,
        bars: b.bars,
        top_left,
        top_right,
        bottom,
        supports: vec![TrussSupport::pinned(bn[0]), TrussSupport::roller(bn[last])],
        span: l,
        height: l / 2.0 * tan,
        slope_deg,
        overhang,
    })
}

fn parallel(web: ParallelWeb, l: f64, h: f64, n: usize) -> Result<TrussLayout, TrussError> {
    if l.is_nan() || l <= 0.0 {
        return Err(TrussError::Span);
    }
    if h.is_nan() || h <= 0.0 {
        return Err(TrussError::Height);
    }
    let warren = matches!(web, ParallelWeb::Warren | ParallelWeb::WarrenVerticals);
    if warren {
        if !(2..=40).contains(&n) {
            return Err(TrussError::Panels(
                "Numărul de panouri trebuie să fie între 2 și 40".into(),
            ));
        }
    } else {
        even_panels(n, 2)?;
    }
    let d = l / n as f64;
    let mut b = Builder::default();
    let tn: Vec<usize> = (0..=n).map(|i| b.node(i as f64 * d, h)).collect();
    let top: Vec<usize> = tn
        .windows(2)
        .map(|w| b.bar(w[0], w[1], Role::TopChord))
        .collect();
    let (bn, bottom) = if warren {
        // talpa inferioară: reazemele, nodurile de sub mijlocul panourilor și, cu montanți,
        // nodurile de sub talpa superioară
        let mut xs: Vec<f64> = vec![0.0, l];
        xs.extend((0..n).map(|k| (k as f64 + 0.5) * d));
        if web == ParallelWeb::WarrenVerticals {
            xs.extend((1..n).map(|k| k as f64 * d));
        }
        xs.sort_by(f64::total_cmp);
        let bn: Vec<usize> = xs.iter().map(|&x| b.node(x, 0.0)).collect();
        let bottom: Vec<usize> = bn
            .windows(2)
            .map(|w| b.bar(w[0], w[1], Role::BottomChord))
            .collect();
        let at = |b: &Builder, x: f64| {
            *bn.iter()
                .find(|&&k| (b.nodes[k][0] - x).abs() < 1e-9)
                .expect("nod pe talpa inferioară")
        };
        let (first, last) = (bn[0], bn[bn.len() - 1]);
        b.bar(first, tn[0], Role::Vertical);
        b.bar(last, tn[n], Role::Vertical);
        for k in 0..n {
            let mid = at(&b, (k as f64 + 0.5) * d);
            b.bar(tn[k], mid, Role::Diagonal);
            b.bar(mid, tn[k + 1], Role::Diagonal);
        }
        if web == ParallelWeb::WarrenVerticals {
            for k in 1..n {
                let nb = at(&b, k as f64 * d);
                b.bar(nb, tn[k], Role::Vertical);
            }
        }
        (bn, bottom)
    } else {
        let bn: Vec<usize> = (0..=n).map(|i| b.node(i as f64 * d, 0.0)).collect();
        let bottom: Vec<usize> = bn
            .windows(2)
            .map(|w| b.bar(w[0], w[1], Role::BottomChord))
            .collect();
        for i in 0..=n {
            b.bar(bn[i], tn[i], Role::Vertical);
        }
        for i in 0..n {
            let left = i < n / 2;
            // Pratt: „\” în jumătatea din stânga (de sus spre centru), oglindit în dreapta
            let from_top = if web == ParallelWeb::Pratt {
                left
            } else {
                !left
            };
            if from_top {
                b.bar(tn[i], bn[i + 1], Role::Diagonal);
            } else {
                b.bar(bn[i], tn[i + 1], Role::Diagonal);
            }
        }
        (bn, bottom)
    };
    b.name_bars();
    Ok(TrussLayout {
        nodes: b.nodes,
        bars: b.bars,
        top_left: top,
        top_right: vec![],
        bottom,
        supports: vec![
            TrussSupport::pinned(bn[0]),
            TrussSupport::roller(bn[bn.len() - 1]),
        ],
        span: l,
        height: h,
        slope_deg: 0.0,
        overhang: 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(t: &TrussLayout, r: Role) -> usize {
        t.bars.iter().filter(|b| b.role == r).count()
    }

    /// Ferma static determinată: b + r = 2n (cu noduri articulate, r = 3).
    fn determinate(t: &TrussLayout) -> bool {
        t.bars.len() + 3 == 2 * t.nodes.len()
    }

    #[test]
    fn roof_trusses_are_determinate() {
        for web in [
            RoofWeb::KingPost,
            RoofWeb::Fink,
            RoofWeb::Howe,
            RoofWeb::Pratt,
        ] {
            for panels in [4, 6, 8] {
                let t = layout(&TrussType::Roof {
                    web,
                    span: 10.0,
                    slope_deg: 30.0,
                    overhang: 0.0,
                    panels,
                    room_width: None,
                    room_height: None,
                    bottom_slope_deg: None,
                })
                .unwrap();
                assert!(determinate(&t), "{web:?} {panels}");
                assert_eq!(t.top_left.len(), t.top_right.len());
                let h = t.nodes.iter().map(|n| n[1]).fold(0.0, f64::max);
                assert!((h - 5.0 * 30f64.to_radians().tan()).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn fink_has_w_web() {
        let t = layout(&TrussType::Roof {
            web: RoofWeb::Fink,
            span: 9.0,
            slope_deg: 25.0,
            overhang: 0.5,
            panels: 4,
            room_width: None,
            room_height: None,
            bottom_slope_deg: None,
        })
        .unwrap();
        assert_eq!(count(&t, Role::Diagonal), 4);
        assert_eq!(count(&t, Role::BottomChord), 3);
        // 2 panouri pe fiecare apă + streașina
        assert_eq!(t.top_left.len(), 3);
        assert_eq!(t.bars[t.top_left[0]].name, "TS1");
        // streașina e orientată spre coamă, ca restul tălpii
        let ov = &t.bars[t.top_right[0]];
        assert!(t.nodes[ov.i][0] > t.nodes[ov.j][0]);
    }

    #[test]
    fn parallel_trusses_are_determinate() {
        for web in [
            ParallelWeb::Pratt,
            ParallelWeb::Howe,
            ParallelWeb::Warren,
            ParallelWeb::WarrenVerticals,
        ] {
            let t = layout(&TrussType::Parallel {
                web,
                span: 12.0,
                height: 1.2,
                panels: 6,
            })
            .unwrap();
            assert!(determinate(&t), "{web:?}");
            assert_eq!(t.bars[t.bottom[0]].i, t.supports[0].node);
        }
    }

    #[test]
    fn custom_from_template_keeps_geometry() {
        let t = layout(&TrussType::Roof {
            web: RoofWeb::Fink,
            span: 9.0,
            slope_deg: 25.0,
            overhang: 0.5,
            panels: 4,
            room_width: None,
            room_height: None,
            bottom_slope_deg: None,
        })
        .unwrap();
        let c = layout(&TrussType::Custom(t.to_custom())).unwrap();
        assert_eq!(c.bars, t.bars);
        assert_eq!(c.top_left.len() + c.top_right.len(), 6);
        assert!(c.is_roof());
        assert!((c.span - 9.0).abs() < 1e-9);
        let mut bad = t.to_custom();
        bad.bars.push(bad.bars[0]);
        assert!(layout(&TrussType::Custom(bad)).is_err());
        // trei reazeme, date în orice ordine: se sortează de la stânga la dreapta
        let mut three = t.to_custom();
        let mid = (0..three.nodes.len())
            .find(|&n| three.nodes[n] == [3.0, 0.0])
            .unwrap();
        three.supports.insert(0, TrussSupport::roller(mid));
        let l3 = layout(&TrussType::Custom(three.clone())).unwrap();
        assert_eq!(l3.supports.len(), 3);
        assert_eq!(l3.supports[1].node, mid);
        three.supports.retain(|s| s.kind == SupportType::Roller);
        assert!(layout(&TrussType::Custom(three)).is_err());
        // formatul vechi [stânga, dreapta]
        let old: CustomTruss =
            serde_json::from_str(r#"{"nodes":[[0,0],[4,0],[2,1]],"bars":[],"supports":[0,1]}"#)
                .unwrap();
        assert_eq!(
            old.supports,
            vec![TrussSupport::pinned(0), TrussSupport::roller(1)]
        );
    }

    #[test]
    fn scissor_chords_cross_at_midspan() {
        let t = layout(&TrussType::Roof {
            web: RoofWeb::Scissor,
            span: 8.0,
            slope_deg: 40.0,
            overhang: 0.0,
            panels: 4,
            room_width: None,
            room_height: None,
            bottom_slope_deg: Some(20.0),
        })
        .unwrap();
        assert!(determinate(&t));
        assert_eq!(count(&t, Role::BottomChord), 4);
        // doar jumătățile de jos sunt tavan, și după trecerea în fermă desenată
        assert_eq!(t.bottom.len(), 2);
        let c = layout(&TrussType::Custom(t.to_custom())).unwrap();
        assert_eq!(c.bottom, t.bottom);
        // tălpile se opresc pe apele opuse
        let (ta, tb) = (40f64.to_radians().tan(), 20f64.to_radians().tan());
        let x = t.nodes[5][0];
        assert!((x * tb - (8.0 - x) * ta).abs() < 1e-9);
        assert!(layout(&TrussType::Roof {
            web: RoofWeb::Scissor,
            span: 8.0,
            slope_deg: 30.0,
            overhang: 0.0,
            panels: 4,
            room_width: None,
            room_height: None,
            bottom_slope_deg: Some(29.0),
        })
        .is_err());
    }

    #[test]
    fn attic_truss_has_room() {
        let t = layout(&TrussType::Roof {
            web: RoofWeb::Attic,
            span: 10.0,
            slope_deg: 45.0,
            overhang: 0.0,
            panels: 4,
            room_width: Some(6.0),
            room_height: Some(2.5),
            bottom_slope_deg: None,
        })
        .unwrap();
        assert_eq!(count(&t, Role::Collar), 2);
        assert_eq!(count(&t, Role::BottomChord), 3);
        // montanții camerei la 2 m și 8 m, înalți de 2 m (pantă 45°)
        let verts: Vec<f64> = t
            .bars
            .iter()
            .filter(|b| b.role == Role::Vertical)
            .map(|b| t.nodes[b.i][0])
            .collect();
        assert!(verts.contains(&2.0) && verts.contains(&8.0));
        assert!(layout(&TrussType::Roof {
            web: RoofWeb::Attic,
            span: 10.0,
            slope_deg: 45.0,
            overhang: 0.0,
            panels: 4,
            room_width: Some(6.0),
            room_height: Some(2.0),
            bottom_slope_deg: None,
        })
        .is_err());
    }

    #[test]
    fn rejects_odd_panels() {
        assert!(layout(&TrussType::Parallel {
            web: ParallelWeb::Pratt,
            span: 12.0,
            height: 1.0,
            panels: 5,
        })
        .is_err());
    }
}
