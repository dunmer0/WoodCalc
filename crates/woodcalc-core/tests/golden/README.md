# Teste de regresie pe rezultate

`cargo test -p woodcalc-core --test golden` rulează fiecare cerere din `cases/` și compară
răspunsul cu rezumatul păstrat în `expected/`. Dacă o schimbare de cod mută o cifră, testul
pică și arată calea din răspuns, valoarea veche și cea nouă.

## Ce conțin

- `cases/<comandă>-<nr>.json`: o cerere `{"cmd": ..., "args": ...}`, exact cum o trimite
  interfața către `woodcalc_core::ipc::run`. Cele mai multe sunt înregistrate parcurgând
  paginile aplicației cu exemplele ei implicite (căprior, șarpantă, fermă, perete, planșeu,
  structuri 3D din șabloane, îmbinări, noduri metalice); câteva sunt scrise de mână.
  Sunt date inventate: aici nu se pun proiecte reale.
  Fiecare comandă din `ipc.rs` are cel puțin un caz, cu trei excepții, care întorc fișiere și
  au teste ce le deschid: `export_xlsx` (poartă ora scrierii) și `export_dxf` (text cu
  coordonate rotunjite, a cărui amprentă diferă de la un procesor la altul) în
  `tests/export_files.rs`, `export_saf` în `tests/saf.rs`. O comandă nouă primește un caz aici.
- `expected/<același nume>.json`: rezumatul răspunsului, o cale pe rând. Grupurile de cel mult
  32 de numere se păstrează întregi; la cele mai mari se păstrează numărul de valori, suma,
  suma modulelor, minimul și maximul. Textele multe sau lungi se păstrează ca număr și amprentă.

## Când pică

1. Schimbarea nu era dorită: mesajul testului spune ce valoare s-a mutat și în ce caz.
2. Schimbarea este dorită (o corecție de calcul, o verificare nouă):

   ```text
   UPDATE_GOLDEN=1 cargo test -p woodcalc-core --test golden
   ```

   rescrie `expected/`. `git diff` arată apoi exact ce s-a schimbat; diferențele se trec în
   descrierea PR-ului.
3. Testul trece pe calculatorul de lucru și pică doar în verificările automate (sau invers):
   o alegere din calcul depinde de ultimele cifre ale unui număr, iar acestea diferă de la un
   procesor și de la o bibliotecă de matematică la alta. Așa a fost la piesa metalică cu toate
   ipotezele la aceeași utilizare: ipoteza determinantă ieșea alta. Se repară alegerea (valorile
   egale până la zgomotul de calcul sunt egale, câștigă prima), nu rezumatul păstrat.

## Un caz nou

Se salvează cererea în `cases/` (un fișier JSON cu `cmd` și `args`) și se rulează comanda de
mai sus. Cazurile lente se evită: testul rulează fără optimizări, iar toate cazurile împreună
trebuie să rămână sub un minut.

Valorile sunt înregistrate pe Linux x86-64, ca în verificările automate, și comparate cu o
toleranță relativă de 1e-9.

## Legătura cu dosarul de validare

Testele de aici păzesc rezultatele de schimbări nedorite, dar nu spun dacă sunt corecte: valorile
păstrate vin tot din program. Corectitudinea o arată `tests/validation.rs`, cu exemple rezolvate
de mână (`docs/validare.md`).
