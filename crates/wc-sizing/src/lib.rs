//! Alegerea automată a secțiunilor dreptunghiulare.
//!
//! Crate generic: nu știe ce se calculează. Primește grupele de secțiuni (fiecare cu lista ei de
//! variante) și o funcție care, pentru un set de secțiuni, întoarce utilizarea fiecărei grupe
//! (adică o rulare completă a calculului). Caută, pentru fiecare grupă, secțiunea cu aria cea mai
//! mică la care utilizarea rămâne sub prag.
//!
//! Metoda: toate grupele urcă deodată, o rulare de calcul la fiecare pas. Fiecare rezultat elimină
//! și variantele despre care se știe deja că nu trec: cu aceleași eforturi, utilizarea nu poate
//! scădea mai mult decât crește cea mai favorabilă caracteristică a secțiunii (A, W, I). La sfârșit
//! se încearcă din nou variantele mai mici, pentru că la structurile static nedeterminate
//! eforturile se schimbă odată cu rigiditățile.

const EPS: f64 = 1e-9;

/// Secțiune dreptunghiulară [mm].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub b: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(b: f64, h: f64) -> Self {
        Self { b, h }
    }
    pub fn area(&self) -> f64 {
        self.b * self.h
    }
    /// A, Wy, Wz, Iy, Iz (fără factorii numerici)
    fn properties(&self) -> [f64; 5] {
        let (b, h) = (self.b, self.h);
        [b * h, b * h * h, h * b * b, b * h * h * h, h * b * b * b]
    }
}

/// O grupă de secțiuni: secțiunea de acum și variantele (gol = nu se schimbă).
#[derive(Debug, Clone)]
pub struct Group {
    pub current: Rect,
    pub candidates: Vec<Rect>,
}

/// Limitele laturilor la generarea variantelor.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub b_min: f64,
    /// Raportul maxim h / b
    pub ratio_max: f64,
}

/// Toate secțiunile b × h din liste, cu h ≥ b, în limitele date.
pub fn rectangles(widths: &[f64], heights: &[f64], lim: Limits) -> Vec<Rect> {
    let mut out = Vec::new();
    for &b in widths.iter().filter(|b| **b > 0.0 && **b >= lim.b_min) {
        for &h in heights {
            if h >= b && h <= b * lim.ratio_max {
                out.push(Rect::new(b, h));
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub sections: Vec<Rect>,
    /// Utilizarea fiecărei grupe cu secțiunile alese
    pub utilization: Vec<f64>,
    /// Grupele la care nicio variantă din listă nu trece
    pub failed: Vec<usize>,
    /// Numărul de rulări ale calculului
    pub runs: usize,
    /// S-a oprit la limita de rulări
    pub truncated: bool,
}

/// Utilizarea minimă posibilă a secțiunii `c`, dacă `s` are utilizarea `u` la aceleași eforturi.
fn lower_bound(s: Rect, u: f64, c: Rect) -> f64 {
    let (p, q) = (s.properties(), c.properties());
    p.iter()
        .zip(&q)
        .map(|(a, b)| a / b)
        .fold(f64::INFINITY, f64::min)
        * u
}

struct Search<'a, E, F: FnMut(&[Rect]) -> Result<Vec<f64>, E>> {
    eval: &'a mut F,
    runs: usize,
    /// Seturile calculate, cu utilizările lor
    seen: Vec<(Vec<Rect>, Vec<f64>)>,
}

impl<E, F: FnMut(&[Rect]) -> Result<Vec<f64>, E>> Search<'_, E, F> {
    fn run(&mut self, cfg: &[Rect]) -> Result<Vec<f64>, E> {
        if let Some((_, u)) = self.seen.iter().find(|(c, _)| c == cfg) {
            return Ok(u.clone());
        }
        self.runs += 1;
        let u: Vec<f64> = (self.eval)(cfg)?
            .into_iter()
            .map(|x| if x.is_finite() { x } else { f64::MAX })
            .collect();
        self.seen.push((cfg.to_vec(), u.clone()));
        Ok(u)
    }
}

/// Alege secțiunile: utilizarea fiecărei grupe ≤ `target`, cu aria minimă. `eval` întoarce
/// utilizările în ordinea grupelor. Cel mult `max_runs` rulări.
pub fn size<E, F>(groups: &[Group], target: f64, max_runs: usize, mut eval: F) -> Result<Outcome, E>
where
    F: FnMut(&[Rect]) -> Result<Vec<f64>, E>,
{
    // variantele în ordinea ariei; la arii egale întâi cea mai înaltă
    let cands: Vec<Vec<Rect>> = groups
        .iter()
        .map(|g| {
            let mut c = g.candidates.clone();
            c.sort_by(|a, b| a.area().total_cmp(&b.area()).then(b.h.total_cmp(&a.h)));
            c.dedup();
            c
        })
        .collect();
    let passes = |u: f64| u <= target + EPS;
    let mut s = Search {
        eval: &mut eval,
        runs: 0,
        seen: Vec::new(),
    };
    let mut cfg: Vec<Rect> = groups.iter().map(|g| g.current).collect();
    let mut util = s.run(&cfg)?;
    let mut known: Vec<Vec<(Rect, f64)>> =
        cfg.iter().zip(&util).map(|(c, u)| vec![(*c, *u)]).collect();
    let next = |g: usize, known: &[(Rect, f64)]| -> Option<Rect> {
        cands[g].iter().copied().find(|c| {
            !known.iter().any(|(r, u)| {
                (r == c && !passes(*u))
                    || lower_bound(*r, *u, *c) > target + EPS
                    || (!passes(*u) && c.b <= r.b + EPS && c.h <= r.h + EPS)
            })
        })
    };
    let mut failed = vec![false; groups.len()];
    // cea mai bună variantă încercată sau, dacă a mai rămas ceva neîncercat, cea mai mare
    let give_up = |g: usize, known: &[(Rect, f64)]| -> Rect {
        let largest = cands[g].last().copied();
        match largest {
            Some(l) if !known.iter().any(|(r, _)| *r == l) => l,
            _ => known
                .iter()
                .filter(|(r, _)| cands[g].contains(r))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(groups[g].current, |x| x.0),
        }
    };

    // urcarea: pornind de la cea mai mică variantă care ar putea trece
    let mut truncated = false;
    let mut first = true;
    loop {
        let mut changed = false;
        for g in 0..groups.len() {
            if cands[g].is_empty() || failed[g] || (!first && passes(util[g])) {
                continue;
            }
            let c = next(g, &known[g]).unwrap_or_else(|| {
                let c = give_up(g, &known[g]);
                // varianta cea mai mare e deja calculată: grupa nu mai are ce încerca
                failed[g] = known[g].iter().any(|(r, _)| *r == c);
                c
            });
            changed |= c != cfg[g];
            cfg[g] = c;
        }
        first = false;
        if !changed {
            break;
        }
        if s.runs >= max_runs {
            truncated = true;
            util = s.run(&cfg)?;
            break;
        }
        util = s.run(&cfg)?;
        for g in 0..groups.len() {
            known[g].push((cfg[g], util[g]));
        }
    }

    // coborârea: cu celelalte grupe la valorile finale, variantele mai mici se încearcă din nou
    let free_ok = |u: &[f64]| (0..groups.len()).all(|g| cands[g].is_empty() || passes(u[g]));
    if free_ok(&util) && !truncated {
        let mut order: Vec<usize> = (0..groups.len())
            .filter(|g| !cands[*g].is_empty())
            .collect();
        order.sort_by(|a, b| cfg[*b].area().total_cmp(&cfg[*a].area()));
        'groups: for g in order {
            let (now, u) = (cfg[g], util[g]);
            for &c in cands[g].iter().filter(|c| c.area() < now.area() - EPS) {
                if lower_bound(now, u, c) > target + EPS {
                    continue;
                }
                if s.runs >= max_runs {
                    truncated = true;
                    break 'groups;
                }
                let mut t = cfg.clone();
                t[g] = c;
                let ut = s.run(&t)?;
                if free_ok(&ut) {
                    cfg = t;
                    util = ut;
                    break;
                }
            }
        }
    }
    let failed = (0..groups.len())
        .filter(|&g| !cands[g].is_empty() && !passes(util[g]))
        .collect();
    Ok(Outcome {
        sections: cfg,
        utilization: util,
        failed,
        runs: s.runs,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: [f64; 6] = [50.0, 80.0, 100.0, 120.0, 150.0, 200.0];
    const H: [f64; 9] = [80.0, 100.0, 120.0, 150.0, 160.0, 180.0, 200.0, 240.0, 300.0];
    const LIM: Limits = Limits {
        b_min: 50.0,
        ratio_max: 4.0,
    };

    fn group(b: f64, h: f64) -> Group {
        Group {
            current: Rect::new(b, h),
            candidates: rectangles(&W, &H, LIM),
        }
    }

    /// Grindă încovoiată cu verificarea săgeții: utilizarea exactă din W și I.
    fn beam(r: Rect, m_knm: f64, k_defl: f64) -> f64 {
        let w = r.b * r.h * r.h / 6.0;
        let i = r.b * r.h.powi(3) / 12.0;
        (m_knm * 1e6 / w / 14.0).max(k_defl / i)
    }

    #[test]
    fn finds_the_smallest_area_like_an_exhaustive_search() {
        for (m, k) in [(1.0, 1e6), (3.5, 2e7), (6.0, 1e8), (12.0, 3e8)] {
            for target in [0.7, 0.85, 1.0] {
                let g = group(100.0, 200.0);
                let best = g
                    .candidates
                    .iter()
                    .filter(|c| beam(**c, m, k) <= target)
                    .map(|c| c.area())
                    .fold(f64::INFINITY, f64::min);
                let o = size::<(), _>(&[g], target, 200, |c| Ok(vec![beam(c[0], m, k)])).unwrap();
                if best.is_finite() {
                    assert!(o.failed.is_empty());
                    assert_eq!(o.sections[0].area(), best, "m={m} k={k} target={target}");
                    assert!(o.utilization[0] <= target + 1e-9);
                } else {
                    assert_eq!(o.failed, vec![0]);
                }
                assert!(o.runs < 30, "{} rulări", o.runs);
            }
        }
    }

    #[test]
    fn stiffness_interaction_still_ends_below_target() {
        // două grinzi care își împart momentul după rigiditate (static nedeterminat)
        let share = |c: &[Rect]| {
            let i: Vec<f64> = c.iter().map(|r| r.b * r.h.powi(3)).collect();
            let m = 14.0;
            let t = i[0] + 0.5 * i[1];
            vec![
                beam(c[0], m * i[0] / t, 0.0),
                beam(c[1], m * 0.5 * i[1] / t, 0.0),
            ]
        };
        let o = size::<(), _>(&[group(200.0, 300.0), group(50.0, 80.0)], 0.85, 200, |c| {
            Ok(share(c))
        })
        .unwrap();
        assert!(o.failed.is_empty());
        assert!(o.utilization.iter().all(|u| *u <= 0.85 + 1e-9), "{o:?}");
        // mai mică decât punctul de plecare
        assert!(o.sections[0].area() < 60_000.0);
    }

    #[test]
    fn fixed_groups_stay_and_are_not_reported_as_failed() {
        let fixed = Group {
            current: Rect::new(60.0, 60.0),
            candidates: vec![],
        };
        let o = size::<(), _>(&[fixed, group(200.0, 200.0)], 0.85, 100, |c| {
            Ok(vec![3.0, beam(c[1], 3.5, 0.0)])
        })
        .unwrap();
        assert_eq!(o.sections[0], Rect::new(60.0, 60.0));
        assert!(o.failed.is_empty());
        assert!(o.utilization[1] <= 0.85);
    }

    #[test]
    fn impossible_group_reports_failure_with_the_best_section() {
        let o = size::<(), _>(&[group(100.0, 100.0)], 0.85, 100, |c| {
            Ok(vec![beam(c[0], 500.0, 0.0)])
        })
        .unwrap();
        assert_eq!(o.failed, vec![0]);
        assert_eq!(o.sections[0], Rect::new(200.0, 300.0));
    }

    #[test]
    fn run_limit_is_respected() {
        let gs = vec![group(100.0, 200.0); 6];
        let o = size::<(), _>(&gs, 0.85, 3, |c| {
            Ok(c.iter()
                .enumerate()
                .map(|(k, r)| beam(*r, 2.0 + k as f64, 0.0) + 20.0 / r.b)
                .collect())
        })
        .unwrap();
        assert!(o.runs <= 4);
    }
}
