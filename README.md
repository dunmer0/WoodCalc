# WoodCalc

Aplicație desktop pentru calculul elementelor structurale din lemn (șarpante, pereți
timberframe, ferme, structuri custom), cu calcule simplificate conform
SR EN 1995-1-1 + NB, NP 005-2022 și CR 0-2012.

Vezi [docs/ROADMAP.md](docs/ROADMAP.md) pentru plan.

## Structură

```
crates/
  wc-common      tipuri comune: unități (uom), clase de exploatare, durată, rezultate verificări
  wc-materials   clase de rezistență (EN 338, EN 14080), secțiuni, kmod/kdef/γM/kh
  wc-actions     acțiuni, factori ψ, combinații CR 0-2012
  wc-ec5         verificări SLU și SLS (EC5)
  wc-statics     calcul static 2D pe bare (metoda deplasărilor), modele de grinzi
  wc-loads       încărcări din norme: zăpadă CR 1-1-3/2012, vânt CR 1-1-4/2012
  wc-truss       geometria parametrică a fermelor (de acoperiș și cu tălpi paralele)
  wc-takeoff     modelul de export (piese, plăci, feronerie), extrasul de materiale și fișierul Excel
  wc-drawing     planșe: vederi cu linii ascunse, cote, mărci, cartuș; PDF (prin interfață) și DXF
  wc-ifc         export IFC4 / IFC2x3 al pieselor
  woodcalc-core  fațadă: re-exportă crate-urile și adaugă fluxurile compuse
app/src-tauri    aplicația Tauri: doar comenzi subțiri peste woodcalc-core
frontend/        interfața Svelte 5 + Vite + TypeScript (separată de Rust)
```

Toate calculele stau în crate-urile Rust; frontend-ul doar afișează și apelează comenzile Tauri.

Pentru testarea interfeței în browser fără Tauri, `cargo run -p woodcalc-core --example invoke`
execută o comandă primită ca JSON pe stdin (`{"cmd": "analyze_beam", "args": {...}}`).

## Unități și convenții

- În Rust, toate mărimile sunt tipizate cu [`uom`](https://crates.io/crates/uom) (`Force`, `Moment`,
  `Length`, `Pressure`, `LineLoad` etc., în `wc_common::units`), deci o greșeală de dimensiune nu compilează.
- La granița JSON / Tauri valorile sunt numere simple în unitățile proiectului: forțe kN, momente kNm,
  încărcări kN/m, lungimi de calcul m, secțiuni și săgeți mm, tensiuni N/mm², densități kg/m³.
- N pozitiv = întindere; `h` este înălțimea secțiunii (axa tare y-y)

## Dezvoltare

```sh
cargo test --workspace --exclude woodcalc-app   # testele nucleului
cd frontend && npm install
npm run tauri dev                               # pornește aplicația
```

Pe Linux, Tauri cere `libwebkit2gtk-4.1-dev`.

## Installer Windows

Workflow-ul `.github/workflows/build-windows.yml` construiește installerele (`.msi` și `.exe`) pe `windows-latest`:
- la cerere (Actions → Build Windows → Run workflow), installerele se descarcă din pagina rulării (artefactul `WoodCalc-windows`);
- la fiecare push pe `main` se publică Release-ul `v0.2.N` semnat; aplicația instalată se actualizează singură (secretul `TAURI_SIGNING_PRIVATE_KEY` trebuie setat).

Local: `cd app/src-tauri && node ../../frontend/node_modules/@tauri-apps/cli/tauri.js build`.
