//! Export SAF (Structural Analysis Format), versiunea 2.0.0.
//!
//! SAF este un fișier Excel cu foi și coloane fixe, descris la <https://www.saf.guide>, pe care îl
//! citesc SCIA Engineer, AxisVM, FEM-Design (de la versiunea 21, cu încărcări și combinații; de
//! la 22 și secțiunile dreptunghiulare de lemn), Dlubal RFEM, SOFiSTiK și altele. Aici se scrie
//! doar ce are un model de bare: materiale, secțiuni, noduri, bare, reazeme, articulații, cazuri
//! de încărcare, combinații și încărcări pe bare și în noduri.
//!
//! [`Model`] este modelul neutru (nume, nu indici), [`check`] îi verifică legăturile, iar
//! [`workbook`] îl scrie. Numele foilor și ale coloanelor sunt în [`sheets`], luate din fișierul
//! de exemplu oficial al versiunii 2.0.0; testul `headers` le compară cu acela.
//!
//! Convenții: Z în sus, axele secțiunii „ZYX” (z local pe înălțimea H a dreptunghiului), unități
//! metrice (m, mm la secțiuni, kN, MN/m la arcuri).

mod model;
pub mod sheets;
mod xlsx;

pub use model::*;
pub use xlsx::workbook;

/// Versiunea de SAF scrisă.
pub const VERSION: &str = "2.0.0";
