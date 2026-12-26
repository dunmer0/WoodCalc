//! Încărcările pe care o linie de popi le duce mai jos (pe peretele sau grinda de sub ea).

use super::*;

/// Popii penei `line` a șarpantei: forța pe acțiuni și distanța dintre ei.
pub fn post_line_loads(
    roof: &PurlinRoofInput,
    line: PostLine,
    single: f64,
) -> Result<PostLineLoads, String> {
    let r = analyze_purlin_roof(roof).map_err(|e| e.to_string())?;
    let want = match line {
        PostLine::Ridge => "Pană de coamă",
        PostLine::Intermediate => "Pană intermediară",
        PostLine::IntermediateRight => "Pană intermediară dreapta",
    };
    // la ape diferite „intermediară” = cea din stânga
    let pr = r
        .purlins
        .iter()
        .find(|p| p.name == want)
        .or_else(|| {
            (line == PostLine::Intermediate)
                .then(|| {
                    r.purlins
                        .iter()
                        .find(|p| p.name == "Pană intermediară stânga")
                })
                .flatten()
        })
        .ok_or_else(|| format!("șarpanta „{}” nu are {}", roof.name, want.to_lowercase()))?;
    if pr.posts.is_empty() {
        return Err(format!("{} nu are popi", pr.name));
    }
    // lățimea aferentă a fiecărui pop: jumătate din distanțele până la vecini
    let mut idx: Vec<usize> = (0..pr.posts.len()).collect();
    idx.sort_by(|&a, &b| pr.posts[a].x.total_cmp(&pr.posts[b].x));
    let mut trib = vec![single.max(0.1); pr.posts.len()];
    if idx.len() > 1 {
        for (k, &i) in idx.iter().enumerate() {
            let left = if k > 0 {
                pr.posts[i].x - pr.posts[idx[k - 1]].x
            } else {
                0.0
            };
            let right = idx
                .get(k + 1)
                .map_or(0.0, |&j| pr.posts[j].x - pr.posts[i].x);
            trib[i] = ((left + right) / 2.0).max(0.05);
        }
    }
    let actions = pr.analysis.actions.clone();
    // pe fiecare acțiune: forța pe metru a popului cel mai comprimat (sau, dacă toți sunt
    // întinși, a celui mai întins)
    let per_m = |k: usize| -> (f64, usize) {
        let q: Vec<f64> = pr
            .posts
            .iter()
            .zip(&trib)
            .map(|(p, t)| -p.n_per_action.get(k).copied().unwrap_or(0.0) / t)
            .collect();
        let (imax, qmax) =
            q.iter().enumerate().fold(
                (0, f64::NEG_INFINITY),
                |b, (i, &v)| if v > b.1 { (i, v) } else { b },
            );
        if qmax > 0.0 {
            (qmax, imax)
        } else {
            let (imin, qmin) =
                q.iter().enumerate().fold(
                    (0, f64::INFINITY),
                    |b, (i, &v)| if v < b.1 { (i, v) } else { b },
                );
            (qmin, imin)
        }
    };
    // distanța dintre forțele concentrate: lățimea aferentă a popului cel mai încărcat din G
    let spacing = trib[per_m(0).1];
    let p = (0..actions.len()).map(|k| per_m(k).0 * spacing).collect();
    Ok(PostLineLoads {
        label: format!("{} · popii penei „{}”", roof.name, pr.name.to_lowercase()),
        actions,
        p,
        spacing,
    })
}
