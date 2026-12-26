# WoodCalc

Aplicație desktop pentru calculul elementelor structurale din lemn (șarpante, pereți
timberframe, ferme, structuri custom), cu calcule simplificate conform
SR EN 1995-1-1 + NB, NP 005-2022 și CR 0-2012.

Vezi [docs/ROADMAP.md](docs/ROADMAP.md) pentru plan.

## Structură

```
crates/
  wc-common       tipuri comune: unități (uom), clase de exploatare, durată, rezultate verificări, geometrie
  wc-materials    clase de rezistență (EN 338, EN 14080), secțiuni, kmod/kdef/γM/kh, oțel
  wc-section      secțiuni compuse (poligon, secțiune transformată, Anexa B)
  wc-actions      acțiuni, factori ψ, combinații CR 0-2012, căutarea acțiunilor (lookup)
  wc-loads        încărcări din norme: zăpadă CR 1-1-3/2012, vânt CR 1-1-4/2012, seism
  wc-statics      calcul static 2D pe bare (metoda deplasărilor), modele de grinzi
  wc-frame3d      calcul static 3D pe bare (ordinul 1 și 2, diafragme)
  wc-ec5          verificări SLU și SLS (EC5)
  wc-connections  îmbinări cu tije (EC5 cap. 8), conectori, rezemări, chertări
  wc-nodes        noduri cu plăci metalice: resorturi pe tije, plăci și lemn în element finit
  wc-steel        grinzi de oțel (EC3)
  wc-truss        geometria parametrică a fermelor (de acoperiș și cu tălpi paralele)
  wc-roofgen      acoperișuri pe contur (schelet drept, pante diferite)
  wc-building     clădirea pe niveluri: descărcarea pereților și planșeelor
  wc-sizing       dimensionarea automată a secțiunilor și compararea variantelor
  wc-takeoff      modelul de export (piese, plăci, feronerie), extrasul de materiale și fișierul Excel
  wc-drawing      planșe: vederi cu linii ascunse, cote, mărci, cartuș; PDF (prin interfață) și DXF
  wc-ifc          export IFC4 / IFC2x3 al pieselor
  woodcalc-core   fațadă: re-exportă crate-urile și adaugă fluxurile compuse, pe domenii:
                  beam_analysis, roof, truss, wall, floor, building, joints, structure3d, sizing;
                  ipc.rs = singura poartă a comenzilor (o comandă nouă = un braț în `dispatch`)
app/src-tauri     aplicația Tauri: o singură comandă subțire peste woodcalc-core::ipc
frontend/         interfața Svelte 5 + Vite + TypeScript (separată de Rust)
  src/lib/        api, invoke, types, util, project, ui (starea comună) și un dosar pe domeniu:
                  ui (piese generale), app, element, design, roof, truss, wall, floor, building,
                  joints, nodes, structure, model, backdrop, export, report
```

Cum e scris un calcul: fișierul domeniului (de exemplu `roof.rs`) ține funcția principală, scurtă,
care cheamă pe rând pașii numiți din dosarul cu același nume (`roof/rafters.rs`, `roof/purlins.rs`,
`roof/plates.rs`…). Tipurile de date stau în `types.rs`, testele în `tests.rs`.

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

Versiunea de Rust este fixată în `rust-toolchain.toml`; `rustup` o instalează singur.

Testele includ o verificare de regresie pe rezultate: cererile din
`crates/woodcalc-core/tests/golden/cases` sunt rulate, iar răspunsurile se compară cu cele
păstrate. Când o schimbare de rezultate este dorită, vezi
[README-ul testelor](crates/woodcalc-core/tests/golden/README.md).

## Installer Windows

Workflow-ul `.github/workflows/build-windows.yml` construiește installerele (`.msi` și `.exe`) pe `windows-latest`:
- la cerere (Actions → Build Windows → Run workflow), installerele se descarcă din pagina rulării (artefactul `WoodCalc-windows`);
- la fiecare push pe `main` se publică Release-ul `v0.2.N` semnat; aplicația instalată se actualizează singură (secretul `TAURI_SIGNING_PRIVATE_KEY` trebuie setat).

Local: `cd app/src-tauri && node ../../frontend/node_modules/@tauri-apps/cli/tauri.js build`.
