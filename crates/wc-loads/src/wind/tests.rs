use super::*;
use crate::snow::ImportanceClass;

#[test]
fn single_direction_tables() {
    use RoofZone::*;
    let c = |t, z, a| table_cpe(t, TableZone::of(z), a, 10.0);
    // Tabel 4.3a: o pantă la 15°, θ = 0° și 180° separat
    assert_eq!(c(CpeTable::Mono0, H, 15.0).cpe_pos, 0.2);
    assert_eq!(c(CpeTable::Mono180, F, 15.0).cpe_neg, -2.5);
    // Tabel 4.3b: F sus / F jos
    assert_eq!(
        table_cpe(CpeTable::Mono90, TableZone::FUp, 15.0, 10.0).cpe_neg,
        -2.4
    );
    assert_eq!(c(CpeTable::Mono90, F, 15.0).cpe_neg, -1.6);
    assert_eq!(c(CpeTable::Mono90, I, 30.0).cpe_neg, -0.8);
    // Tabel 4.4, unghi negativ
    assert!((c(CpeTable::Trough0, J, 22.5).cpe_neg + 0.75).abs() < 1e-12);
    assert_eq!(c(CpeTable::Trough90, F, 15.0).cpe_neg, -1.9);
    // aceleași valori ca funcțiile pe înfășurătoare
    assert_eq!(
        c(CpeTable::Duo0, J, 20.0),
        roof_cpe(WindRoof::Duopitch, J, 20.0, 10.0).unwrap()
    );
    assert_eq!(c(CpeTable::Hipped, L, 30.0), hipped_cpe(L, 30.0, 10.0));
}

#[test]
fn duopitch_90_table() {
    // Tabel 4.4b: α = 30°, A ≥ 10 m²: F −1,1, G −1,4, H −0,8, I −0,5; la A ≤ 1 m²: F −1,5
    let c = |z, a| duopitch_cpe_90(z, 30.0, a).unwrap().cpe_neg;
    assert_eq!(c(RoofZone::F, 10.0), -1.1);
    assert_eq!(c(RoofZone::G, 10.0), -1.4);
    assert_eq!(c(RoofZone::H, 10.0), -0.8);
    assert_eq!(c(RoofZone::I, 1.0), -0.5);
    assert_eq!(c(RoofZone::F, 1.0), -1.5);
    assert!(duopitch_cpe_90(RoofZone::J, 30.0, 10.0).is_err());
    assert_eq!(
        duopitch_cpe_90(RoofZone::H, 30.0, 10.0).unwrap().cpe_pos,
        0.0
    );
}

#[test]
fn duopitch_5deg_i_has_no_pressure() {
    // CR 1-1-4 Tabel 4.4a, α = 5°: I −0,6 (fără valoare pozitivă), J +0,2 / −0,6
    let i = roof_cpe(WindRoof::Duopitch, RoofZone::I, 5.0, 10.0).unwrap();
    assert_eq!((i.cpe_neg, i.cpe_pos), (-0.6, 0.0));
    let j = roof_cpe(WindRoof::Duopitch, RoofZone::J, 5.0, 10.0).unwrap();
    assert_eq!((j.cpe_neg, j.cpe_pos), (-0.6, 0.2));
}

#[test]
fn hipped_matches_worked_example() {
    // exemplu publicat (EN 1991-1-4, α0 = α90 = 20°): F −0,77, G −0,70, H −0,27, I −0,47,
    // J −0,90, K −0,97, L −1,40, M −0,67, N −0,27
    use RoofZone::*;
    let want = [
        (F, -0.77),
        (G, -0.70),
        (H, -0.27),
        (I, -0.47),
        (J, -0.90),
        (K, -0.97),
        (L, -1.40),
        (M, -0.67),
        (N, -0.27),
    ];
    for (z, v) in want {
        let c = hipped_cpe(z, 20.0, 10.0).cpe_neg;
        assert!((c - v).abs() < 0.005, "{z:?}: {c}");
    }
    assert_eq!(hipped_cpe(L, 30.0, 1.0).cpe_neg, -2.0);
    assert_eq!(hipped_cpe(M, 30.0, 10.0).cpe_pos, 0.0);
    assert!(roof_cpe(WindRoof::Duopitch, K, 30.0, 10.0).is_err());
}

#[test]
fn terrain_factors_match_tables() {
    // Tabel 2.2: kr = 0,155 / 0,169 / 0,189 / 0,214 / 0,233
    let kr: Vec<f64> = [
        TerrainCategory::Zero,
        TerrainCategory::I,
        TerrainCategory::II,
        TerrainCategory::III,
        TerrainCategory::IV,
    ]
    .iter()
    .map(|t| (t.k_r() * 1000.0).round() / 1000.0)
    .collect();
    assert_eq!(kr, vec![0.155, 0.169, 0.189, 0.214, 0.233]);
    // Tabel 2.3: kI = 2,74 / 2,74 / 2,66 / 2,35 / 2,12
    let ki: Vec<f64> = [
        TerrainCategory::Zero,
        TerrainCategory::I,
        TerrainCategory::II,
        TerrainCategory::III,
        TerrainCategory::IV,
    ]
    .iter()
    .map(|t| (t.k_i() * 100.0).round() / 100.0)
    .collect();
    assert_eq!(ki, vec![2.74, 2.74, 2.66, 2.35, 2.12]);
}

#[test]
fn profile_category_ii_10m() {
    let p = wind_profile(0.5, TerrainCategory::II, 10.0);
    let ln = (10.0_f64 / 0.05).ln();
    let kr = 0.189;
    assert!((p.cr2 - (kr * ln).powi(2)).abs() < 1e-9);
    let iv = (4.5 - 0.856 * 0.05_f64.ln()).sqrt() / (2.5 * ln);
    assert!((p.iv - iv).abs() < 1e-12);
    assert!((p.ce - (1.0 + 7.0 * iv) * p.cr2).abs() < 1e-12);
    assert!((p.qp - 0.5 * p.ce).abs() < 1e-12);
    // sub zmin se folosește zmin
    let low = wind_profile(0.5, TerrainCategory::IV, 4.0);
    let at_min = wind_profile(0.5, TerrainCategory::IV, 10.0);
    assert_eq!(low.qp, at_min.qp);
}

#[test]
fn duopitch_interpolation() {
    // 35° zona H: între 30° (−0,2 / +0,4) și 45° (0,0 / +0,6)
    let c = roof_cpe(WindRoof::Duopitch, RoofZone::H, 35.0, 20.0).unwrap();
    assert!((c.cpe_neg - (-0.2 + (0.2) * 5.0 / 15.0)).abs() < 1e-12);
    assert!((c.cpe_pos - (0.4 + 0.2 * 5.0 / 15.0)).abs() < 1e-12);
    // 15° zona F, A = 1 m²: cpe,1
    let f = roof_cpe(WindRoof::Duopitch, RoofZone::F, 15.0, 1.0).unwrap();
    assert_eq!(f.cpe_neg, -2.0);
    // A = 3,16 m² ≈ jumătate în log: −2,0 − (−2,0 + 0,9)·0,5
    let a = roof_cpe(WindRoof::Duopitch, RoofZone::F, 15.0, 10f64.sqrt()).unwrap();
    assert!((a.cpe_neg - (-1.45)).abs() < 1e-12);
}

#[test]
fn monopitch_envelope_and_zones() {
    // 15° zona H: θ=0 −0,3/+0,2, θ=180 −0,9 → înfășurătoare −0,9 / +0,2
    let c = roof_cpe(WindRoof::Monopitch, RoofZone::H, 15.0, 10.0).unwrap();
    assert_eq!((c.cpe_neg, c.cpe_pos), (-0.9, 0.2));
    assert_eq!(
        roof_cpe(WindRoof::Monopitch, RoofZone::I, 15.0, 10.0),
        Err(WindError::ZoneNotOnRoof)
    );
}

#[test]
fn net_pressures_with_internal() {
    let site = WindSite {
        q_b: 0.5,
        terrain: TerrainCategory::III,
        z_e: 8.0,
        importance: ImportanceClass::II,
        internal_pressure: true,
        building: None,
    };
    let w = roof_wind(&site, WindRoof::Duopitch, RoofZone::H, 30.0, 10.0).unwrap();
    let qp = site.profile().qp;
    assert!((w.w_pressure - 1.15 * qp * (0.4 + 0.3)).abs() < 1e-12);
    assert!((w.w_suction - 1.15 * qp * (-0.2 - 0.2)).abs() < 1e-12);
}
