//! Structura 3D ca model SAF, pentru SCIA Engineer, AxisVM, FEM-Design.
//!
//! Se exportă modelul de calcul, nu cel desenat: barele cu secțiunile și articulațiile lor,
//! reazemele (cu cele date de pereți) și încărcările așa cum ajung pe bare, după împărțirea
//! suprafețelor și cu toate cazurile generate (vânt pe zone, zăpadă aglomerată, seism). Astfel
//! celălalt program primește aceleași încărcări, pe aceleași cazuri, și se pot compara
//! rezultatele caz cu caz. Ce nu are echivalent în SAF se spune în `notes`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action, ActionKind, Combination, CombinationKind};
use wc_common::geom::dot3;
use wc_common::units::{in_kg_m3, in_mm, in_mm2, in_mm4, in_n_mm2};
use wc_common::LoadDuration;
use wc_frame3d::{Dir, EndSprings, LoadCase};
use wc_saf as saf;

use super::*;

/// Datele proiectului scrise în fișier.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SafInfo {
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub number: String,
    /// Data și ora ISO 8601, date de interfață
    pub stamp: String,
    /// Încărcările de pe suprafețe, bucată cu bucată, cum le aplică WoodCalc (mii de rânduri);
    /// altfel, înlocuite cu trapeze echivalente
    #[serde(default)]
    pub exact_loads: bool,
    /// Doar modelul (noduri, bare, secțiuni, articulații, reazeme), fără cazuri, combinații și
    /// încărcări: pentru cine pune încărcările independent în celălalt program
    #[serde(default)]
    pub model_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SafExport {
    /// Fișierul .xlsx
    pub file: Vec<u8>,
    /// Ce nu s-a putut exporta sau trebuie verificat după import
    pub notes: Vec<String>,
    pub nodes: usize,
    pub members: usize,
    pub supports: usize,
    pub hinges: usize,
    pub cases: usize,
    pub combinations: usize,
    pub loads: usize,
}

/// Fișierul SAF al structurii.
pub fn export_saf(inp: &Structure3dInput, info: &SafInfo) -> Result<SafExport, String> {
    let (model, notes) = saf_model(inp, info).map_err(|e| e.to_string())?;
    let bad = saf::check(&model);
    if !bad.is_empty() {
        return Err(format!("modelul SAF nu e complet: {}", bad.join("; ")));
    }
    let file = saf::workbook(&model).map_err(|e| e.to_string())?;
    Ok(SafExport {
        file,
        notes,
        nodes: model.nodes.len(),
        members: model.members.len(),
        supports: model.supports.len(),
        hinges: model.hinges.len(),
        cases: model.cases.len(),
        combinations: model.combinations.len(),
        loads: model.curve_loads.len() + model.point_loads.len(),
    })
}

fn node_name(k: usize) -> String {
    format!("N{}", k + 1)
}
fn bar_name(k: usize) -> String {
    format!("B{}", k + 1)
}
/// Numărul fără zecimale de prisos („120”, „87.5”).
fn short(x: f64) -> String {
    let s = format!("{x:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Modelul SAF al structurii și observațiile despre ce nu a intrat în el.
pub fn saf_model(
    inp: &Structure3dInput,
    info: &SafInfo,
) -> Result<(saf::Model, Vec<String>), Structure3dError> {
    if inp.bars.is_empty() {
        return Err(Structure3dError::Empty);
    }
    if inp.actions.is_empty() {
        return Err(Structure3dError::NoActions);
    }
    let coupled = walls::with_supports(inp);
    let inp = coupled.as_ref();
    let model = frame_model(inp)?;
    let lengths = bar_lengths(inp);
    let mut warnings = Vec::new();
    let loads::Loads {
        mut cases,
        mut drawn,
        trs,
        ..
    } = loads::project_loads(inp, &model, &lengths, &mut warnings)?;
    let gen = climate::generate(inp, &trs, &cases, &mut warnings);
    let climate::Extended {
        actions, combos, ..
    } = climate::extend(inp, gen, &mut cases, &mut drawn);

    let mut notes = Vec::new();
    let mut out = saf::Model {
        info: saf::Info {
            project: info.project.clone(),
            number: info.number.clone(),
            model: inp.name.clone(),
            application: "WoodCalc".into(),
            stamp: info.stamp.clone(),
        },
        ..Default::default()
    };

    // barele de lungime nulă nu au ce căuta într-un model de calcul
    let kept: Vec<bool> = lengths.iter().map(|&l| l > 1e-6).collect();
    let dropped = kept.iter().filter(|k| !**k).count();
    if dropped > 0 {
        notes.push(format!("{dropped} bare de lungime nulă nu s-au exportat."));
    }
    sections(inp, &kept, &mut out, &mut notes);
    members(inp, &lengths, &kept, &mut out, &mut notes);
    supports(inp, &mut out, &mut notes);
    if !info.model_only {
        let case_names = load_cases(&actions, &cases, &mut out);
        all_loads(
            &model,
            &lengths,
            &kept,
            &cases,
            &case_names,
            info.exact_loads,
            &mut out,
        );
        all_combinations(&actions, combos, &case_names, &mut out);
    }

    if !model.panels.is_empty() {
        notes.push(
            "Plăcile care contravântuiesc (OSB, placaj) nu au echivalent în SAF: în celălalt \
             program structura rămâne fără ele și poate ieși instabilă sau mai deformabilă."
                .into(),
        );
    }
    if !inp.walls.is_empty() {
        notes.push(
            "Pereții s-au exportat ca reazeme în nodurile care stau pe ei, cu aceleași grade de \
             libertate blocate ca în calculul WoodCalc."
                .into(),
        );
    }
    if inp.second_order && !info.model_only {
        notes.push(
            "Calculul de ordinul 2 cu imperfecțiuni se pornește din celălalt program; în fișier \
             sunt doar încărcările de ordinul 1."
                .into(),
        );
    }
    if out
        .members
        .iter()
        .any(|m| m.behaviour != saf::Behaviour::Standard)
        || out
            .supports
            .iter()
            .any(|s| s.dofs.contains(&saf::Dof::CompressionOnly))
    {
        notes.push(
            "Barele doar întinse sau doar comprimate și reazemele care se pot ridica cer calcul \
             neliniar în celălalt program."
                .into(),
        );
    }
    if out
        .hinges
        .iter()
        .any(|h| h.dofs.iter().any(|d| matches!(d, saf::Dof::Flexible(_))))
    {
        notes.push(
            "Îmbinările semi-rigide s-au exportat cu rigiditatea de serviciu Kser; la SLU \
             WoodCalc calculează cu Ku = 2/3·Kser (EC5 2.2.2)."
                .into(),
        );
    }
    if !info.exact_loads && !info.model_only && !inp.surfaces.is_empty() {
        notes.push(format!(
            "Încărcările suprafețelor ajung pe bare în bucăți de câțiva centimetri; în fișier \
             sunt trapeze cu aceeași rezultantă, în același punct, deci reacțiunile sunt aceleași. \
             Pe o bară, forța tăietoare poate diferi local cu cel mult {}% din încărcarea barei, \
             iar momentul cu cel mult {}% din F·L/8. Bifează „încărcări exacte” pentru toate \
             bucățile.",
            short(SHEAR_TOLERANCE * 100.0).replace('.', ","),
            short(MOMENT_TOLERANCE * 100.0).replace('.', ","),
        ));
    }
    notes.push(if info.model_only {
        "Fișierul are doar modelul. În celălalt program pornește greutatea proprie a barelor și \
         pune separat învelitoarea, zăpada și vântul, pe suprafețe de acoperiș; compară întâi \
         suma reacțiunilor pe fiecare caz cu cea din WoodCalc."
            .to_string()
    } else {
        "Greutatea proprie a barelor este deja în primul caz permanent, ca încărcare pe bare: \
         nu o mai adăuga automat în celălalt program."
            .to_string()
    });
    notes.extend(warnings);
    Ok((out, notes))
}

/// Materialele și secțiunile grupelor folosite de bare.
fn sections(inp: &Structure3dInput, kept: &[bool], out: &mut saf::Model, notes: &mut Vec<String>) {
    let used = |g: usize| inp.bars.iter().zip(kept).any(|(b, &k)| k && b.section == g);
    for (k, g) in inp.sections.iter().enumerate() {
        if !used(k) {
            continue;
        }
        if let Some(st) = &g.steel {
            notes.push(format!(
                "Secțiunea „{}” e profil de oțel ({}): în fișier apare ca dreptunghi de lemn cu gabaritul profilului. Schimb-o în programul celălalt cu profilul adevărat.",
                g.name, st.profile
            ));
        }
        let class = g.member.material;
        if !out.materials.iter().any(|m| m.name == class.name()) {
            let p = class.props();
            out.materials.push(saf::Material {
                name: class.name().into(),
                density: in_kg_m3(p.rho_mean),
                e: in_n_mm2(p.e0_mean),
                g: in_n_mm2(p.g_mean),
            });
        }
        let s = g.design().section;
        let pieces = g.pieces.max(1) as f64;
        out.sections.push(saf::Section {
            name: section_name(inp, k),
            material: class.name().into(),
            h: in_mm(s.h),
            b: in_mm(s.b),
            area: in_mm2(s.area()) * 1e-6,
            iy: in_mm4(s.i_y()) * 1e-12,
            iz: in_mm4(s.i_z()) * 1e-12,
            // piesele alăturate se răsucesc fiecare în parte, ca în calcul
            it: in_mm4(g.member.section.i_tor()) * pieces * 1e-12,
        });
        if g.spaced().is_some() || g.joined().is_some() {
            notes.push(format!(
                "Secțiunea „{}” e din {} piese {}: în SAF este un singur dreptunghi {} × {} mm, \
                 deci rigiditatea pe direcția lățimii diferă de cea efectivă din WoodCalc \
                 (EC5 Anexa B/C). Corectează secțiunea după import.",
                g.name,
                g.pieces,
                if g.spaced().is_some() {
                    "distanțate"
                } else {
                    "prinse mecanic"
                },
                short(in_mm(s.b)),
                short(in_mm(s.h)),
            ));
        }
    }
}

fn section_name(inp: &Structure3dInput, k: usize) -> String {
    let s = inp.sections[k].design().section;
    format!("S{}-{}x{}", k + 1, short(in_mm(s.b)), short(in_mm(s.h)))
}

/// Nodurile folosite, barele și legăturile de la capetele lor.
fn members(
    inp: &Structure3dInput,
    lengths: &[f64],
    kept: &[bool],
    out: &mut saf::Model,
    notes: &mut Vec<String>,
) {
    let mut used = vec![false; inp.nodes.len()];
    for (b, _) in inp.bars.iter().zip(kept).filter(|(_, &k)| k) {
        used[b.i] = true;
        used[b.j] = true;
    }
    out.nodes = inp
        .nodes
        .iter()
        .enumerate()
        .filter(|(k, _)| used[*k])
        .map(|(k, n)| saf::Node {
            name: node_name(k),
            p: n.v(),
        })
        .collect();

    let mut eccentric = false;
    for (k, b) in inp.bars.iter().enumerate().filter(|(k, _)| kept[*k]) {
        let (pi, pj) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
        let r = wc_frame3d::axes(pi, pj, b.roll_deg);
        let vertical = r[0][2].abs() > 0.999;
        let ecc = b.ecc.filter(|e| e.y != 0.0 || e.z != 0.0);
        eccentric |= ecc.is_some();
        out.members.push(saf::Member {
            name: bar_name(k),
            kind: if vertical { "Column" } else { "Beam" }.into(),
            section: section_name(inp, b.section),
            nodes: [node_name(b.i), node_name(b.j)],
            length: lengths[k],
            z: r[2],
            layer: inp.sections[b.section].name.clone(),
            behaviour: if b.tension_only {
                saf::Behaviour::TensionOnly
            } else if b.compression_only {
                saf::Behaviour::CompressionOnly
            } else {
                saf::Behaviour::Standard
            },
            ecc: ecc.map_or([0.0; 2], |e| [e.y, e.z]),
            ecc_in_analysis: ecc.is_some_and(|e| e.calc),
        });
        let ends = [end_dofs(&b.end_i, b.hinge_i), end_dofs(&b.end_j, b.hinge_j)];
        let rigid = |d: &[saf::Dof; 6]| d.iter().all(|x| *x == saf::Dof::Rigid);
        let mut hinge = |position: saf::Position, dofs: [saf::Dof; 6], tag: &str| {
            out.hinges.push(saf::Hinge {
                name: format!("H{}{tag}", k + 1),
                member: bar_name(k),
                position,
                dofs,
            });
        };
        if ends[0] == ends[1] {
            if !rigid(&ends[0]) {
                hinge(saf::Position::Both, ends[0], "");
            }
        } else {
            if !rigid(&ends[0]) {
                hinge(saf::Position::Begin, ends[0], "a");
            }
            if !rigid(&ends[1]) {
                hinge(saf::Position::End, ends[1], "b");
            }
        }
    }
    if eccentric {
        notes.push(
            "Barele cu excentricitate (de ex. căpriori așezați pe pană) au valorile din WoodCalc, \
             pe axele locale y și z. Verifică după import că sunt de aceeași parte a nodurilor: \
             programele nu folosesc toate același semn."
                .into(),
        );
    }
}

/// Legăturile unui capăt de bară, în axele locale: arcurile date, cu articulația peste ele.
fn end_dofs(e: &EndSprings, hinge: bool) -> [saf::Dof; 6] {
    let ks = [e.ux, e.uy, e.uz, e.rx, e.ry, e.rz];
    std::array::from_fn(|q| {
        if hinge && (q == 4 || q == 5) {
            return saf::Dof::Free;
        }
        match ks[q] {
            None => saf::Dof::Rigid,
            Some(k) if k <= 0.0 => saf::Dof::Free,
            // kN/mm = MN/m; kNm/rad → MNm/rad
            Some(k) => saf::Dof::Flexible(if q < 3 { k } else { k / 1e3 }),
        }
    })
}

fn supports(inp: &Structure3dInput, out: &mut saf::Model, notes: &mut Vec<String>) {
    let mut lost = 0;
    for (k, s) in inp.supports.iter().enumerate() {
        let name = node_name(s.node);
        if !out.nodes.iter().any(|n| n.name == name) {
            lost += 1;
            continue;
        }
        let locked = s.dofs();
        let mut dofs: [saf::Dof; 6] = std::array::from_fn(|q| match (locked[q], s.k[q]) {
            (false, _) => saf::Dof::Free,
            (true, None) => saf::Dof::Rigid,
            (true, Some(k)) if k <= 0.0 => saf::Dof::Free,
            (true, Some(k)) => saf::Dof::Flexible(if q < 3 { k } else { k / 1e3 }),
        });
        if s.compression_only && dofs[2] == saf::Dof::Rigid {
            dofs[2] = saf::Dof::CompressionOnly;
        }
        if dofs.iter().all(|d| *d == saf::Dof::Free) {
            continue;
        }
        out.supports.push(saf::Support {
            name: format!("Sn{}", k + 1),
            node: name,
            dofs,
        });
    }
    if lost > 0 {
        notes.push(format!(
            "{lost} reazeme stau pe noduri fără bare și nu s-au exportat."
        ));
    }
}

fn has_loads(c: &LoadCase) -> bool {
    !(c.bar_loads.is_empty() && c.bar_points.is_empty() && c.node_loads.is_empty())
}

/// Grupurile și cazurile de încărcare: câte un caz pentru fiecare acțiune permanentă sau cu
/// încărcări. Întoarce numele cazului fiecărei acțiuni (`None` = acțiune fără caz).
fn load_cases(actions: &[Action], cases: &[LoadCase], out: &mut saf::Model) -> Vec<Option<String>> {
    let mut names: Vec<Option<String>> = Vec::with_capacity(actions.len());
    let mut taken: Vec<String> = Vec::new();
    // grupurile exclusive ale proiectului → grupul SAF
    let mut exclusive: BTreeMap<String, String> = BTreeMap::new();
    for (a, action) in actions.iter().enumerate() {
        let permanent = action.kind.is_permanent();
        if !permanent && !cases.get(a).is_some_and(has_loads) {
            names.push(None);
            continue;
        }
        // numele acțiunii, scurtat și făcut unic
        let base: String = action.name.trim().chars().take(40).collect();
        let base = if base.is_empty() {
            format!("LC{}", a + 1)
        } else {
            base
        };
        let mut name = base.clone();
        let mut n = 2;
        while taken.contains(&name) {
            name = format!("{base} ({n})");
            n += 1;
        }
        taken.push(name.clone());

        let kind = match action.kind {
            ActionKind::Permanent => saf::GroupKind::Permanent,
            ActionKind::Seismic => saf::GroupKind::Seismic,
            _ => saf::GroupKind::Variable,
        };
        let group = if permanent {
            "LG-G".to_string()
        } else if let Some(g) = &action.exclusive_group {
            let next = format!("LG-X{}", exclusive.len() + 1);
            exclusive
                .entry(format!("{kind:?}/{g}"))
                .or_insert(next)
                .clone()
        } else {
            format!("LG-{}", a + 1)
        };
        if !out.groups.iter().any(|g| g.name == group) {
            out.groups.push(saf::LoadGroup {
                name: group.clone(),
                kind,
                exclusive: !permanent && action.exclusive_group.is_some(),
                load_type: group_type(action.kind).into(),
            });
        }
        out.cases.push(saf::LoadCase {
            name: name.clone(),
            description: action.name.clone(),
            group,
            variable: (!permanent).then(|| match action.duration() {
                LoadDuration::Permanent | LoadDuration::LongTerm => saf::Duration::Long,
                LoadDuration::MediumTerm => saf::Duration::Medium,
                LoadDuration::ShortTerm => saf::Duration::Short,
                LoadDuration::Instantaneous => saf::Duration::Instantaneous,
            }),
            load_type: case_type(action.kind).into(),
        });
        names.push(Some(name));
    }
    names
}

/// „Load type” al grupului variabil (text liber în SAF, cu valorile uzuale).
fn group_type(kind: ActionKind) -> &'static str {
    match kind {
        ActionKind::Permanent | ActionKind::Seismic => "",
        ActionKind::ImposedResidential => "Domestic",
        ActionKind::ImposedOffice => "Offices",
        ActionKind::ImposedAssembly => "Congregation",
        ActionKind::ImposedShopping => "Shopping",
        ActionKind::ImposedStorage => "Storage",
        ActionKind::Roof => "Roofs",
        ActionKind::Snow => "Snow",
        ActionKind::Wind => "Wind",
        ActionKind::Temperature => "Temperature",
    }
}

/// „Load type” al cazului de încărcare.
fn case_type(kind: ActionKind) -> &'static str {
    match kind {
        ActionKind::Permanent => "Others",
        ActionKind::Snow => "Snow",
        ActionKind::Wind => "Wind",
        ActionKind::Roof => "Maintenance",
        ActionKind::Temperature => "Temperature",
        ActionKind::Seismic => "Seismic",
        _ => "Static",
    }
}

fn axis_of(d: Dir) -> (saf::Axis, bool) {
    match d {
        Dir::X => (saf::Axis::X, false),
        Dir::Y => (saf::Axis::Y, false),
        Dir::Z => (saf::Axis::Z, false),
        Dir::LocalX => (saf::Axis::X, true),
        Dir::LocalY => (saf::Axis::Y, true),
        Dir::LocalZ => (saf::Axis::Z, true),
    }
}

/// O bucată de încărcare pe bară: de la `x0` la `x1` [m], cu valorile de la capete [kN/m].
#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    x0: f64,
    x1: f64,
    q0: f64,
    q1: f64,
}

impl Piece {
    fn length(&self) -> f64 {
        self.x1 - self.x0
    }
    /// Rezultanta [kN]
    fn force(&self) -> f64 {
        (self.q0 + self.q1) / 2.0 * self.length()
    }
    /// Momentul rezultantei față de `x0` [kNm]
    fn moment(&self) -> f64 {
        self.length().powi(2) * (self.q0 + 2.0 * self.q1) / 6.0
    }
    fn at(&self, x: f64) -> f64 {
        self.q0 + (self.q1 - self.q0) * (x - self.x0) / self.length()
    }
}

/// Suma bucăților suprapuse, ca șir de bucăți una după alta (între ele pot rămâne goluri).
fn summed(pieces: &[Piece]) -> Vec<Piece> {
    let mut xs: Vec<f64> = pieces.iter().flat_map(|p| [p.x0, p.x1]).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    xs.windows(2)
        .filter_map(|w| {
            let (x0, x1) = (w[0], w[1]);
            let mid = (x0 + x1) / 2.0;
            let mut on = pieces
                .iter()
                .filter(|p| p.x0 < mid && mid < p.x1)
                .peekable();
            on.peek()?;
            let (q0, q1) = on.fold((0.0, 0.0), |(a, b), p| (a + p.at(x0), b + p.at(x1)));
            Some(Piece { x0, x1, q0, q1 })
        })
        .collect()
}

/// Lipește bucățile vecine care sunt aceeași dreaptă (o încărcare uniformă dată pe porțiuni
/// redevine una singură).
fn joined(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
    for p in pieces {
        if let Some(last) = out.last_mut() {
            let scale = [last.q0, last.q1, p.q0, p.q1]
                .iter()
                .fold(0.0, |m: f64, q| m.max(q.abs()));
            let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * scale;
            let line = Piece {
                x0: last.x0,
                x1: p.x1,
                q0: last.q0,
                q1: p.q1,
            };
            if (p.x0 - last.x1).abs() < 1e-9 && near(last.q1, p.q0) && near(line.at(p.x0), p.q0) {
                *last = line;
                continue;
            }
        }
        out.push(p);
    }
    out
}

/// Cât se poate depărta încărcarea simplificată de cea reală.
#[derive(Debug, Clone, Copy)]
struct Tolerance {
    /// Forța tăietoare (încărcarea adunată de-a lungul barei) [kN]
    shear: f64,
    /// Momentul încovoietor [kNm]
    moment: f64,
}

/// Din încărcarea barei: forța tăietoare se poate depărta cu atât din rezultantă…
const SHEAR_TOLERANCE: f64 = 0.05;
/// …iar momentul cu atât din F·L/8.
const MOMENT_TOLERANCE: f64 = 0.005;
/// Toleranțele nu coboară sub atât din cele ale celei mai încărcate bare a cazului.
const FLOOR: f64 = 0.2;

/// Șirul de bucăți cu golurile dintre ele umplute cu bucăți fără încărcare.
fn without_gaps(pieces: &[Piece]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
    for p in pieces {
        if let Some(last) = out.last().filter(|l| p.x0 - l.x1 > 1e-9) {
            out.push(Piece {
                x0: last.x1,
                x1: p.x0,
                q0: 0.0,
                q1: 0.0,
            });
        }
        out.push(*p);
    }
    out
}

/// Trapezul cu aceeași rezultantă, în același punct, ca un șir de bucăți una după alta, și de
/// câte ori depășește toleranța cea mai mare abatere a diagramelor de forță tăietoare și de
/// moment (sub 1 = încape).
fn trapezoid(pieces: &[Piece], tol: Tolerance) -> (Piece, f64) {
    let (first, last) = (pieces[0], pieces[pieces.len() - 1]);
    let l = last.x1 - first.x0;
    let force: f64 = pieces.iter().map(Piece::force).sum();
    let moment: f64 = pieces
        .iter()
        .map(|p| p.moment() + p.force() * (p.x0 - first.x0))
        .sum();
    let fit = Piece {
        x0: first.x0,
        x1: last.x1,
        q0: 4.0 * force / l - 6.0 * moment / (l * l),
        q1: 6.0 * moment / (l * l) - 2.0 * force / l,
    };
    // abaterile la capătul fiecărei bucăți; la capătul șirului sunt nule din construcție
    let (mut shear, mut bending, mut over) = (0.0, 0.0, 0.0);
    for p in &pieces[..pieces.len() - 1] {
        let d = Piece {
            q0: p.q0 - fit.at(p.x0),
            q1: p.q1 - fit.at(p.x1),
            ..*p
        };
        let lp = d.length();
        bending += shear * lp + d.q0 * lp * lp / 2.0 + (d.q1 - d.q0) * lp * lp / 6.0;
        shear += d.force();
        over = f64::max(
            over,
            f64::max(shear.abs() / tol.shear, bending.abs() / tol.moment),
        );
    }
    (fit, over)
}

/// Înlocuiește un șir de bucăți una după alta, fără goluri, cu trapeze cât mai lungi. Fiecare
/// trapez are aceeași rezultantă, în același punct, ca bucățile pe care le înlocuiește (deci
/// reacțiunile nu se schimbă), iar diagramele de forță tăietoare și de moment ale barei nu se
/// depărtează de cele reale cu mai mult de `tol`. Unde un singur trapez nu încape în toleranță
/// (un prag de zonă de vânt, de ex.), șirul se rupe în locul care lasă cele mai mici abateri și
/// fiecare parte se tratează separat.
fn simplified(pieces: &[Piece], tol: Tolerance, out: &mut Vec<Piece>) {
    if pieces.is_empty() {
        return;
    }
    let (fit, over) = trapezoid(pieces, tol);
    if over <= 1.0 {
        out.push(fit);
        return;
    }
    let cut = (1..pieces.len())
        .map(|k| {
            let worse = f64::max(
                trapezoid(&pieces[..k], tol).1,
                trapezoid(&pieces[k..], tol).1,
            );
            (k, worse)
        })
        .fold(
            (1, f64::INFINITY),
            |best, c| if c.1 < best.1 { c } else { best },
        )
        .0;
    simplified(&pieces[..cut], tol, out);
    simplified(&pieces[cut..], tol, out);
}

/// Încărcările fiecărui caz. Cele date pe proiecție se trec pe lungimea barei (aceeași
/// rezultantă), iar cele suprapuse se adună. Suprafețele își lasă încărcarea pe bare în multe
/// bucăți mici (împărțirea se face pe o rețea de puncte): fără `exact`, bucățile se înlocuiesc
/// cu trapeze echivalente ([`simplified`]).
fn all_loads(
    model: &wc_frame3d::Model,
    lengths: &[f64],
    kept: &[bool],
    cases: &[LoadCase],
    case_names: &[Option<String>],
    exact: bool,
    out: &mut saf::Model,
) {
    const GLOBAL: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let (mut nl, mut nf, mut nm) = (0, 0, 0);
    for (case, name) in cases.iter().zip(case_names) {
        let Some(name) = name else { continue };
        // (bara, axa, locală) → bucățile ei, în ordinea barelor
        let mut by_bar: BTreeMap<(usize, usize, bool), Vec<Piece>> = BTreeMap::new();
        for l in &case.bar_loads {
            if !kept.get(l.bar).copied().unwrap_or(false) {
                continue;
            }
            let (x0, x1) = (
                l.a.max(0.0),
                l.b.unwrap_or(lengths[l.bar]).min(lengths[l.bar]),
            );
            if x1 - x0 < 1e-9 {
                continue;
            }
            let (axis, local) = axis_of(l.dir);
            let k = if l.projected && !local {
                let ex = wc_frame3d::bar_axes(model, l.bar).map_or([1.0, 0.0, 0.0], |r| r[0]);
                (1.0 - dot3(ex, GLOBAL[axis as usize]).powi(2))
                    .max(0.0)
                    .sqrt()
            } else {
                1.0
            };
            by_bar
                .entry((l.bar, axis as usize, local))
                .or_default()
                .push(Piece {
                    x0,
                    x1,
                    q0: l.q1 * k,
                    q1: l.q2 * k,
                });
        }
        // bucățile fiecărei bare, adunate, și rezultanta lor în modul
        let summed: Vec<_> = by_bar
            .into_iter()
            .map(|(key, pieces)| {
                let pieces = joined(summed(&pieces));
                let total: f64 = pieces.iter().map(|p| p.force().abs()).sum();
                (key, pieces, total)
            })
            .collect();
        // barele cu încărcare mică față de cea mai încărcată din caz nu cer mai multă precizie
        let floor = summed.iter().fold(
            Tolerance {
                shear: 1e-9,
                moment: 1e-9,
            },
            |t, ((bar, ..), _, f)| Tolerance {
                shear: t.shear.max(FLOOR * SHEAR_TOLERANCE * f),
                moment: t
                    .moment
                    .max(FLOOR * MOMENT_TOLERANCE * f * lengths[*bar] / 8.0),
            },
        );
        for ((bar, axis, local), pieces, total) in summed {
            let pieces = if exact {
                pieces
            } else {
                let tol = Tolerance {
                    shear: floor.shear.max(SHEAR_TOLERANCE * total),
                    moment: floor
                        .moment
                        .max(MOMENT_TOLERANCE * total * lengths[bar] / 8.0),
                };
                let mut fitted = Vec::new();
                simplified(&without_gaps(&pieces), tol, &mut fitted);
                joined(fitted)
            };
            for p in pieces {
                if p.q0.abs() < 1e-9 && p.q1.abs() < 1e-9 {
                    continue;
                }
                nl += 1;
                out.curve_loads.push(saf::CurveLoad {
                    name: format!("LF{nl}"),
                    case: name.clone(),
                    member: bar_name(bar),
                    axis: [saf::Axis::X, saf::Axis::Y, saf::Axis::Z][axis],
                    local,
                    q: [p.q0, p.q1],
                    from: p.x0,
                    to: p.x1,
                    source: "Standard".into(),
                });
            }
        }
        for p in &case.bar_points {
            if !kept.get(p.bar).copied().unwrap_or(false) || p.f.abs() < 1e-9 {
                continue;
            }
            let (axis, local) = axis_of(p.dir);
            nf += 1;
            out.point_loads.push(saf::PointLoad {
                name: format!("F{nf}"),
                case: name.clone(),
                target: saf::Target::Member(bar_name(p.bar), p.at.clamp(0.0, lengths[p.bar])),
                axis,
                local,
                value: p.f,
                moment: false,
            });
        }
        for l in &case.node_loads {
            let node = node_name(l.node);
            if !out.nodes.iter().any(|n| n.name == node) {
                continue;
            }
            for (q, &value) in l.f.iter().enumerate().filter(|(_, v)| v.abs() >= 1e-9) {
                let moment = q >= 3;
                let n = if moment { &mut nm } else { &mut nf };
                *n += 1;
                out.point_loads.push(saf::PointLoad {
                    name: format!("{}{n}", if moment { "M" } else { "F" }),
                    case: name.clone(),
                    target: saf::Target::Node(node.clone()),
                    axis: [saf::Axis::X, saf::Axis::Y, saf::Axis::Z][q % 3],
                    local: false,
                    value,
                    moment,
                });
            }
        }
    }
}

/// Combinațiile SLU ale calculului și cele SLS caracteristice, cu factorii pe cazurile exportate.
fn all_combinations(
    actions: &[Action],
    uls: Vec<Combination>,
    case_names: &[Option<String>],
    out: &mut saf::Model,
) {
    let sls = combinations::sls(actions, CombinationKind::SlsCharacteristic);
    let mut seen: Vec<(bool, Vec<(f64, String)>)> = Vec::new();
    let (mut nu, mut ns) = (0, 0);
    for (c, is_uls) in uls
        .into_iter()
        .map(|c| (c, true))
        .chain(sls.into_iter().map(|c| (c, false)))
    {
        let terms: Vec<(f64, String)> = c
            .factors
            .iter()
            .zip(case_names)
            .filter(|(f, _)| f.abs() > 1e-12)
            .filter_map(|(f, n)| n.clone().map(|n| (*f, n)))
            .collect();
        // fără cazurile goale, două combinații pot ajunge la fel
        if terms.is_empty() || seen.iter().any(|(u, t)| *u == is_uls && *t == terms) {
            continue;
        }
        seen.push((is_uls, terms.clone()));
        let n = if is_uls { &mut nu } else { &mut ns };
        *n += 1;
        out.combinations.push(saf::Combination {
            name: format!("{}{n}", if is_uls { "SLU" } else { "SLS" }),
            description: terms
                .iter()
                .map(|(f, n)| format!("{}·{n}", short(*f)))
                .collect::<Vec<_>>()
                .join(" + "),
            uls: is_uls,
            terms,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(x0: f64, x1: f64, q0: f64, q1: f64) -> Piece {
        Piece { x0, x1, q0, q1 }
    }
    fn total(p: &[Piece]) -> (f64, f64) {
        (
            p.iter().map(Piece::force).sum(),
            p.iter().map(|p| p.moment() + p.force() * p.x0).sum(),
        )
    }
    fn close(a: &[Piece], b: &[Piece]) -> bool {
        a.len() == b.len()
            && a.iter().zip(b).all(|(a, b)| {
                [a.x0 - b.x0, a.x1 - b.x1, a.q0 - b.q0, a.q1 - b.q1]
                    .iter()
                    .all(|d| d.abs() < 1e-9)
            })
    }
    const TIGHT: Tolerance = Tolerance {
        shear: 1e-9,
        moment: 1e-9,
    };

    #[test]
    fn overlapping_pieces_add_up() {
        // o uniformă pe toată bara și un triunghi pe jumătatea ei
        let s = summed(&[piece(0.0, 4.0, -1.0, -1.0), piece(2.0, 4.0, 0.0, -2.0)]);
        assert_eq!(
            s,
            [piece(0.0, 2.0, -1.0, -1.0), piece(2.0, 4.0, -1.0, -3.0)]
        );
        // două bucăți despărțite rămân despărțite
        let s = summed(&[piece(0.0, 1.0, 2.0, 2.0), piece(3.0, 4.0, 2.0, 2.0)]);
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn a_uniform_load_given_in_parts_becomes_one() {
        let parts: Vec<Piece> = (0..40)
            .map(|k| piece(k as f64 * 0.1, (k + 1) as f64 * 0.1, -0.8, -0.8))
            .collect();
        let j = joined(summed(&parts));
        assert_eq!(j.len(), 1);
        assert!((j[0].x1 - 4.0).abs() < 1e-12 && j[0].q0 == -0.8 && j[0].q1 == -0.8);
        // o treaptă nu se lipește
        let step = joined(vec![piece(0.0, 1.0, 1.0, 1.0), piece(1.0, 2.0, 2.0, 2.0)]);
        assert_eq!(step.len(), 2);
    }

    #[test]
    fn simplified_keeps_the_resultant_and_its_position() {
        // încărcare „zimțată”, ca aceea lăsată de o suprafață: 1 sau 2 puncte pe celulă
        let parts: Vec<Piece> = (0..50)
            .map(|k| {
                let q = if k % 7 == 3 { -0.9 } else { -0.45 };
                piece(k as f64 * 0.04, (k + 1) as f64 * 0.04, q, q)
            })
            .collect();
        let (f, m) = total(&parts);
        let tol = Tolerance {
            shear: 0.05 * f.abs(),
            moment: 0.005 * f.abs() * 2.0 / 8.0,
        };
        let mut out = Vec::new();
        simplified(&parts, tol, &mut out);
        assert!(out.len() <= 3, "{} bucăți", out.len());
        let (f2, m2) = total(&out);
        assert!((f - f2).abs() < 1e-12 && (m - m2).abs() < 1e-12);
        // acoperă aceeași porțiune de bară
        assert_eq!((out[0].x0, out.last().unwrap().x1), (0.0, 2.0));
    }

    #[test]
    fn a_real_step_is_kept() {
        // zona de margine a vântului: de trei ori mai mult pe primul metru
        let mut parts: Vec<Piece> = (0..25)
            .map(|k| piece(k as f64 * 0.04, (k + 1) as f64 * 0.04, 3.0, 3.0))
            .collect();
        parts.extend((25..100).map(|k| piece(k as f64 * 0.04, (k + 1) as f64 * 0.04, 1.0, 1.0)));
        let f = total(&parts).0;
        let tol = Tolerance {
            shear: 0.05 * f,
            moment: 0.005 * f * 4.0 / 8.0,
        };
        let mut out = Vec::new();
        simplified(&parts, tol, &mut out);
        let out = joined(out);
        assert_eq!(out.len(), 2, "{out:?}");
        assert!((out[0].x1 - 1.0).abs() < 1e-9);
        assert!((out[0].q0 - 3.0).abs() < 1e-9 && (out[1].q1 - 1.0).abs() < 1e-9);
    }

    #[test]
    fn with_no_tolerance_nothing_is_lost() {
        let parts = [
            piece(0.0, 1.0, 1.0, 2.0),
            piece(1.0, 2.0, 2.0, 3.0),
            piece(2.0, 3.0, 0.5, 0.5),
        ];
        let mut out = Vec::new();
        simplified(&parts, TIGHT, &mut out);
        // primele două sunt aceeași dreaptă, a treia e altă încărcare
        let want = [piece(0.0, 2.0, 1.0, 3.0), piece(2.0, 3.0, 0.5, 0.5)];
        assert!(close(&joined(out.clone()), &want), "{out:?}");
    }

    #[test]
    fn gaps_are_filled_with_zero_load() {
        let g = without_gaps(&[piece(0.0, 1.0, 1.0, 1.0), piece(2.0, 3.0, 1.0, 1.0)]);
        assert_eq!(g.len(), 3);
        assert_eq!(g[1], piece(1.0, 2.0, 0.0, 0.0));
    }

    #[test]
    fn end_releases_and_springs() {
        let rigid = EndSprings::default();
        assert_eq!(end_dofs(&rigid, false), [saf::Dof::Rigid; 6]);
        let hinged = end_dofs(&rigid, true);
        assert_eq!(hinged[3], saf::Dof::Rigid);
        assert_eq!((hinged[4], hinged[5]), (saf::Dof::Free, saf::Dof::Free));
        // 4 kN/mm = 4 MN/m; 250 kNm/rad = 0,25 MNm/rad
        let e = EndSprings {
            ux: Some(4.0),
            ry: Some(250.0),
            rz: Some(0.0),
            ..Default::default()
        };
        let d = end_dofs(&e, false);
        assert_eq!(d[0], saf::Dof::Flexible(4.0));
        assert_eq!(d[4], saf::Dof::Flexible(0.25));
        assert_eq!(d[5], saf::Dof::Free);
    }
}
