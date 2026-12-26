//! Montanții și tălpile: montantul curent, tălpile dintre montanți și strivirea lor, montanții de
//! sub forțele concentrate.

use wc_actions::Combination;
use wc_common::units::{kn, knm, m};
use wc_ec5::{check_member, DesignForces, MemberDesign, Stability};
use wc_materials::RectSection;

use super::context::{WallCtx, WallParts};
use super::openings::over;
use super::{WallBearing, WallError, WallFrame, WallInput, WallMemberResult};
use crate::joints::sill::check_post_on_sill;

/// Distanța de calcul dintre montanți: interaxul dat sau, cu montanți desenați, cea mai mare
/// distanță dintre doi montanți vecini (golurile întrerup șirul: montanții de lângă gol se
/// calculează separat).
pub fn effective_spacing(inp: &WallInput) -> f64 {
    let Some(st) = &inp.studs else {
        return inp.stud_spacing;
    };
    let mut xs: Vec<f64> = st
        .iter()
        .copied()
        .filter(|x| x.is_finite() && *x >= -1e-9 && *x <= inp.length + 1e-9)
        .collect();
    xs.sort_by(|a, b| a.total_cmp(b));
    let blocked = |a: f64, b: f64| inp.openings.iter().any(|o| a < o.x + o.width && b > o.x);
    let gap = xs
        .windows(2)
        .filter(|w| !blocked(w[0], w[1]))
        .map(|w| w[1] - w[0])
        .fold(0.0, f64::max);
    if gap > 0.0 {
        gap
    } else {
        inp.stud_spacing
    }
}

/// Înfășurătoarea SLU a unei bare cu eforturile caracteristice pe acțiuni în mai multe stații.
pub(crate) fn envelope(
    name: String,
    description: String,
    member: &MemberDesign,
    combos: &[Combination],
    stations: &[(f64, Vec<DesignForces>)],
) -> WallMemberResult {
    let mut best: Option<WallMemberResult> = None;
    for c in combos {
        for (x, per_action) in stations {
            let f = per_action
                .iter()
                .zip(&c.factors)
                .fold(DesignForces::default(), |acc, (e, k)| {
                    acc.add(&e.scaled(*k))
                });
            let report = check_member(member, &f, c.duration);
            if best
                .as_ref()
                .is_none_or(|b| report.max_utilization > b.max_utilization)
            {
                best = Some(WallMemberResult {
                    name: name.clone(),
                    description: description.clone(),
                    combination: c.name.clone(),
                    x: *x,
                    forces: f,
                    max_utilization: report.max_utilization,
                    report,
                });
            }
        }
    }
    best.unwrap_or_else(|| {
        let report = check_member(
            member,
            &DesignForces::default(),
            wc_common::LoadDuration::Permanent,
        );
        WallMemberResult {
            name,
            description,
            combination: String::new(),
            x: 0.0,
            forces: DesignForces::default(),
            max_utilization: report.max_utilization,
            report,
        }
    })
}

/// Date pentru un montant: compresiunea la capătul de sus și vântul, pe acțiuni.
pub(super) struct StudLoads<'a> {
    /// Compresiunea la partea superioară [kN, pozitiv = compresiune]
    pub n_top: &'a [f64],
    /// Încărcarea din vânt pe montant [kN/m, cu semn]
    pub q_wind: &'a [f64],
    /// Greutatea peretelui pe montant [kN/m de înălțime] pe acțiunea permanentă
    pub self_weight: Option<(usize, f64)>,
    /// Excentricitatea încărcării de sus [m]
    pub e: f64,
    /// Încărcarea prinsă la fața montantului (planșeu pe riglă de bordaj): N pe acțiuni [kN] și
    /// excentricitatea ei [m]
    pub face: Option<(&'a [f64], f64)>,
}

/// Eforturile caracteristice ale unui montant articulat la capete, de înălțime `h`, în 11 stații
/// (x de jos în sus): N(x) = −(Ntop + g·(h − x)), M(x) = q·x·(h − x)/2 + Ntop·e·x/h.
pub(super) fn stud_stations(h: f64, l: &StudLoads) -> Vec<(f64, Vec<DesignForces>)> {
    let na = l.n_top.len();
    (0..=10)
        .map(|k| {
            let x = h * k as f64 / 10.0;
            let per: Vec<DesignForces> = (0..na)
                .map(|a| {
                    let (nf, ef) = l.face.map_or((0.0, 0.0), |(f, e)| (f[a], e));
                    let mut n = l.n_top[a] + nf;
                    if let Some((g, w)) = l.self_weight {
                        if g == a {
                            n += w * (h - x);
                        }
                    }
                    let q = l.q_wind[a];
                    let m_w = q * x * (h - x) / 2.0;
                    let v_w = q * (h / 2.0 - x);
                    let m_e = (l.n_top[a] * l.e + nf * ef) * x / h;
                    let v_e = (l.n_top[a] * l.e + nf * ef) / h;
                    DesignForces {
                        n: kn(-n),
                        m_y: knm(m_w + m_e),
                        v_z: kn(v_w + v_e),
                        ..Default::default()
                    }
                })
                .collect();
            (x, per)
        })
        .collect()
}

pub(super) fn with_stability(member: &MemberDesign, l_y: f64, l_z: Option<f64>) -> MemberDesign {
    let mut m2 = member.clone();
    m2.stability = Stability {
        l_ef_y: Some(m(l_y)),
        l_ef_z: l_z.map(m),
        l_ef_ltb: None,
        ..Default::default()
    };
    m2.bearing = None;
    m2
}

/// Montantul curent; la cadrul dublu, grupul de montanți de la îmbinarea modulelor, legat sau
/// nu cu șipci de fața cealaltă.
pub(super) fn current_stud(cx: &WallCtx, out: &mut WallParts) -> Result<(), WallError> {
    let WallCtx {
        inp,
        h,
        s,
        loads,
        combos,
        g_idx,
        double,
        faces_n,
        per_face,
        e,
        wall_g,
        e_face,
        a_top,
        l_z,
        ..
    } = *cx;
    let WallCtx {
        st_g,
        n_top,
        n_face,
        q_wind,
        ..
    } = cx;
    let WallParts {
        members,
        notes,
        linked_studs,
        link_member,
        link_joint,
        ..
    } = out;
    let stud_member = with_stability(st_g, h, l_z);
    let thickness = match inp.frame {
        WallFrame::Double { thickness, .. } => thickness,
        WallFrame::Single => 0.0,
    };
    let links = inp.face_links.as_ref().filter(|_| double);
    if let Some(links) = links {
        let no_wind = vec![0.0; loads.len()];
        let face_st = stud_stations(
            h,
            &StudLoads {
                n_top,
                q_wind: &no_wind,
                self_weight: Some((g_idx, wall_g)),
                e,
                face: Some((n_face, e_face)),
            },
        );
        // ambele fețe: încărcarea de sus întreagă, planșeul de la față, greutatea la mijloc
        let n_total: Vec<f64> = loads
            .iter()
            .enumerate()
            .map(|(a, l)| {
                l.q_top * a_top
                    + l.q_face * s
                    + if a == g_idx {
                        faces_n * wall_g * h / 2.0
                    } else {
                        0.0
                    }
            })
            .collect();
        let q_total: Vec<f64> = loads.iter().map(|l| l.w * s).collect();
        let (ls, stud_r, link_r, joint) = crate::wall::links::check_linked_studs(
            links,
            st_g,
            per_face,
            thickness,
            h,
            l_z,
            combos,
            &crate::wall::links::LinkLoads {
                face_stations: &face_st,
                n_total: &n_total,
                q_total: &q_total,
            },
        )
        .map_err(WallError::Geometry)?;
        notes.push(format!(
            "Fețele modulelor sunt legate cu șipci la {:.2} m: montanții de la îmbinare (ambele \
             fețe) lucrează ca grindă Vierendeel pe grosimea peretelui, EI_ef = {:.0} kNm² (fețe \
             separate {:.0}, conlucrare completă {:.0}). Vântul se ia pe grup; flambajul ⊥ perete cu \
             zveltețea efectivă a grupului (EC5 C.2.1) sau între șipci, dacă fețele sunt \
             considerate ținute.",
            ls.spacing, ls.model.ei_eff, ls.model.ei_separate, ls.model.ei_full
        ));
        members.push(stud_r);
        *link_member = Some(link_r);
        *linked_studs = Some(ls);
        *link_joint = joint;
    } else {
        members.push(envelope(
            if double {
                format!("Montanți la îmbinarea modulelor ({per_face} pe o față)")
            } else {
                "Montant curent".into()
            },
            format!(
                "la {s:.2} m, înălțime {h:.2} m; flambaj ⊥ perete pe {h:.2} m, în planul peretelui {}",
                match l_z {
                    None => "blocat de placare".to_string(),
                    Some(l) => format!("pe {l:.2} m (între rigle)"),
                }
            ),
            &stud_member,
            combos,
            &stud_stations(
                h,
                &StudLoads {
                    n_top,
                    q_wind,
                    self_weight: Some((g_idx, wall_g)),
                    e,
                    face: Some((n_face, e_face)),
                },
            ),
        ));
    }
    Ok(())
}

/// Tălpile: încovoierea tălpii superioare între montanți și strivirea tălpilor peste / sub
/// montantul curent.
pub(super) fn plates(cx: &WallCtx, out: &mut WallParts) {
    let WallCtx {
        inp,
        h,
        s,
        actions,
        loads,
        combos,
        g_idx,
        double,
        share,
        wall_g,
        load_spacing,
        tp,
        bp,
        ..
    } = *cx;
    let WallCtx {
        st_g,
        n_top,
        n_face,
        ..
    } = cx;
    let WallParts {
        members, bearings, ..
    } = out;
    let na = actions.len();
    let layers = inp.top_plate_layers.clamp(1, 3) as f64;
    let (m_coef, v_coef, mut desc) = match load_spacing {
        _ if inp.loads_over_studs => (
            0.0,
            0.0,
            "căpriori / ferme deasupra montanților: talpa nu se încovoaie".to_string(),
        ),
        Some(a) if a >= s => (
            a * s / 4.0,
            a / 2.0,
            format!(
                "căpriori / ferme la {a:.2} m: forță q·a la mijlocul deschiderii dintre montanți"
            ),
        ),
        _ => (
            s * s / 8.0,
            s / 2.0,
            "încărcare uniformă, simplu rezemată între montanți".to_string(),
        ),
    };
    if double {
        desc.push_str(&format!(
            "; pe fața cea mai încărcată ({:.0}% din q)",
            share * 100.0
        ));
    }
    if layers > 1.0 {
        desc.push_str(&format!(
            "; {layers:.0} straturi neîncleiate, câte 1/{layers:.0} din eforturi pe fiecare"
        ));
    }
    let tp_forces: Vec<DesignForces> = loads
        .iter()
        .map(|l| DesignForces {
            m_y: knm(l.q_top * share * m_coef / layers),
            v_z: kn(l.q_top * share * v_coef / layers),
            ..Default::default()
        })
        .collect();
    let mut tp_member = tp.clone();
    tp_member.stability = Stability::default();
    tp_member.bearing = None;
    members.push(envelope(
        "Talpă superioară".into(),
        desc,
        &tp_member,
        combos,
        &[(s / 2.0, tp_forces)],
    ));

    let stud_on_plate = RectSection::new(st_g.section.h, st_g.section.b);
    let n_bottom: Vec<f64> = (0..na)
        .map(|a| -(n_top[a] + n_face[a] + if a == g_idx { wall_g * h } else { 0.0 }))
        .collect();
    bearings.extend([
        WallBearing {
            name: "Talpă superioară peste montant".into(),
            result: check_post_on_sill(
                tp,
                stud_on_plate,
                actions,
                &n_top.iter().map(|n| -n).collect::<Vec<_>>(),
                false,
            ),
        },
        WallBearing {
            name: "Talpă inferioară sub montant".into(),
            result: check_post_on_sill(bp, stud_on_plate, actions, &n_bottom, false),
        },
    ]);
}

/// Forțele concentrate (reazemele grinzilor): montanții de sub ele și strivirea tălpilor. Cele
/// de deasupra unui gol intră în calculul buiandrugului.
pub(super) fn point_loads(cx: &WallCtx, out: &mut WallParts) {
    let WallCtx {
        inp,
        h,
        actions,
        combos,
        g_idx,
        share,
        e,
        wall_g,
        l_z,
        st,
        tp,
        bp,
        point_values,
        ..
    } = *cx;
    let WallCtx { n_top, q_wind, .. } = cx;
    let WallParts {
        members,
        bearings,
        notes,
        ..
    } = out;
    let na = actions.len();
    for (pl, p) in inp.point_loads.iter().zip(point_values) {
        if let Some(k) = inp.openings.iter().position(|o| over(o, pl.x)) {
            notes.push(format!(
                "{} (x = {:.2} m) cade deasupra golului {}: forța intră în calculul \
                 buiandrugului, nu pe montanți.",
                pl.name,
                pl.x,
                k + 1
            ));
            continue;
        }
        let n = pl.studs.max(1);
        // forța pe o față (la cadrul dublu se împarte pe fețe ca restul încărcării de sus)
        let n_pt: Vec<f64> = (0..na).map(|a| p[a] * share + n_top[a]).collect();
        let group = st.widened(n);
        members.push(envelope(
            format!("Montanți sub {} (x = {:.2} m)", pl.name, pl.x),
            format!(
                "{n} bucăți pe o față: forța concentrată + încărcarea curentă de pe un interax; \
                 flambaj ca la montantul curent"
            ),
            &with_stability(&group, h, l_z),
            combos,
            &stud_stations(
                h,
                &StudLoads {
                    n_top: &n_pt,
                    q_wind,
                    self_weight: Some((g_idx, wall_g)),
                    e,
                    face: None,
                },
            ),
        ));
        let on_plate = RectSection::new(st.section.h, st.section.b * n as f64);
        bearings.push(WallBearing {
            name: format!("Talpă superioară sub {}", pl.name),
            result: check_post_on_sill(
                tp,
                on_plate,
                actions,
                &n_pt.iter().map(|x| -x).collect::<Vec<_>>(),
                false,
            ),
        });
        let n_b: Vec<f64> = (0..na)
            .map(|a| -(n_pt[a] + if a == g_idx { wall_g * h } else { 0.0 }))
            .collect();
        bearings.push(WallBearing {
            name: format!("Talpă inferioară sub {}", pl.name),
            result: check_post_on_sill(bp, on_plate, actions, &n_b, false),
        });
    }
}
