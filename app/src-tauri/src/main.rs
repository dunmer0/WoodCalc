// Fără consolă în build-ul de release pe Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    woodcalc_app_lib::run()
}
