# Scenarii automate pentru interfață

Scenariile deschid aplicația construită într-un Chromium fără fereastră, apasă pe unelte ca un
om și trimit cererile de calcul la programul `invoke` din `woodcalc-core`, la fel ca aplicația
de birou. După fiecare pas se notează ce cereri au plecat și amprenta datelor trimise. Orice
schimbare făcută de o unealtă în model ajunge în datele trimise la calcul, deci dacă jurnalul e
același cu cel înregistrat în `expected/`, uneltele au construit același model.

Sunt de rulat înainte și după o schimbare în fila Model 3D (împărțirea unei componente, mutarea
stării), când nimic nu trebuie să se schimbe pentru cel care folosește aplicația.

## Rulare

```
cargo build --release -p woodcalc-core --example invoke
cd frontend
npm run build
npm run scenarios                       # toate scenariile
npm run scenarios -- model3d-unelte     # doar unul
npm run scenarios -- --out /tmp/capturi # și capturi de ecran după fiecare pas
npm run scenarios -- --update           # acceptă o schimbare dorită
```

E nevoie de Playwright cu Chromium (`npm i -g playwright && npx playwright install chromium`);
nu e trecut în `package.json`, ca să nu îngreuneze construirea aplicației.

Pentru o schimbare care nu trebuie să se vadă: rulează cu `--out` înainte și după și compară
capturile. Desenul 3D iese identic la pixel; marginile rotunjite din HTML pot diferi puțin
între două rulări.

## Un scenariu nou

Un fișier în `cases/` care exportă o listă de pași `[nume, funcție]`. Gesturile comune (garaj
nou, click pe desen în fracțiuni din lățime și înălțime, taste, meniul din dreapta) sunt în
`steps.mjs`. Pozițiile de click țin de fereastra de 1500 × 950 și de vederea de pornire.
