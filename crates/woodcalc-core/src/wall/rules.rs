//! Regulile de alcătuire ale peretelui (NP 005-2022 5.3.1.2, EC5 9.2.4.2 și 10.8.2).

use wc_common::units::in_mm;
use wc_common::{v, CheckResult};
use wc_connections::panel::{max_edge_spacing, MAX_PANEL_SLENDERNESS};

use super::context::{WallCtx, WallParts};

pub(super) fn detailing_rules(cx: &WallCtx, out: &mut WallParts) {
    let WallCtx {
        inp,
        s,
        st,
        tp,
        bp,
        sheathed,
        ..
    } = *cx;
    let WallParts { rules, notes, .. } = out;
    // NP 005 5.3.1.2(3) leagă distanța de dimensiunile plăcilor de pe fețe: doar la pereții placați
    if sheathed {
        rules.push(CheckResult::new(
            "NP 005 5.3.1.2(3)",
            "Distanța dintre montanți ≤ 65 cm",
            s / 0.65,
            vec![v("s", s * 100.0, "cm"), v("s,max", 65.0, "cm")],
        ));
    }
    let min_dim = [st, tp, bp]
        .iter()
        .map(|m| in_mm(m.section.b).min(in_mm(m.section.h)))
        .fold(f64::INFINITY, f64::min);
    rules.push(CheckResult::new(
        "NP 005 5.3.1.2(4)",
        "Dimensiunea minimă a montanților și tălpilor ≥ 45 mm",
        45.0 / min_dim,
        vec![v("min", min_dim, "mm")],
    ));
    if sheathed {
        let sh = &inp.sheathing;
        let b_net = s * 1000.0 - in_mm(st.section.b);
        let mut faces = vec![(sh.panel, sh.spacing)];
        if sh.sides >= 2 {
            if let Some(f2) = sh.second {
                faces.push((f2.panel, f2.spacing));
            }
        }
        let t_min = faces.iter().map(|f| f.0.t).fold(f64::INFINITY, f64::min);
        rules.push(CheckResult::new(
            "EC5 9.2.4.2(11)",
            "Voalarea plăcii din forfecare: b_net / t ≤ 100",
            b_net / t_min / MAX_PANEL_SLENDERNESS,
            vec![v("b_net", b_net, "mm"), v("t", t_min, "mm")],
        ));
        for (k, (panel, sp)) in faces.iter().enumerate() {
            let lim = max_edge_spacing(panel.fastener.kind);
            rules.push(CheckResult::new(
                "EC5 10.8.2(1)",
                format!(
                    "Distanța dintre tije pe marginile plăcii{}",
                    if faces.len() > 1 {
                        format!(" (fața {})", k + 1)
                    } else {
                        String::new()
                    }
                ),
                sp / lim,
                vec![v("s", *sp, "mm"), v("s,max", lim, "mm")],
            ));
        }
        notes.push(format!(
            "Pe montanții intermediari tijele plăcii la cel mult {:.0} mm (2·s, EC5 9.2.4.2 / 10.8.2).",
            (2.0 * sh.spacing).min(300.0)
        ));
    }
}
