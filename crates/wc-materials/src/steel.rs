//! Oțelul de construcții (SR EN 1993-1-1 3.2.6 și 6.1, cu anexa națională): valorile folosite
//! de grinzile de oțel, plăcile și tijele nodurilor, ancorele și conectorii.

/// Modulul de elasticitate E [N/mm²]
pub const E_STEEL: f64 = 210_000.0;
/// Modulul de forfecare G [N/mm²]
pub const G_STEEL: f64 = 81_000.0;
/// Coeficientul lui Poisson ν
pub const NU_STEEL: f64 = 0.3;
/// γM0: rezistența secțiunilor (NA:2008, 6.1(1))
pub const GAMMA_M0: f64 = 1.0;
/// γM1: stabilitatea barelor (NA:2008, 6.1(1))
pub const GAMMA_M1: f64 = 1.0;
/// γM2: ruperea secțiunii nete și a tijelor (SR EN 1993-1-8, Tabel 2.1)
pub const GAMMA_M2: f64 = 1.25;
