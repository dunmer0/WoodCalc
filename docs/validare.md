# Dosar de validare WoodCalc

Exemple rezolvate de mână, după normele citate la fiecare, comparate cu rezultatele programului. Fișierul este scris de testul `validation` din `woodcalc-core`: fiecare exemplu se rulează la fiecare versiune, iar o abatere peste toleranță face testele să pice. Valorile din coloana „WoodCalc” sunt cele ale versiunii curente.

14 exemple, 111 mărimi comparate. Toleranța este de 0,1% dacă exemplul nu spune altfel (valorile de mână sunt scrise cu 4 cifre).

## Cuprins

1. Stâlp comprimat centric, cu flambaj pe ambele axe
2. Grindă încovoiată: rezistență, deversare și forfecare
3. Element din lemn lamelar încleiat: întindere cu încovoiere pe două axe
4. Grindă simplu rezemată cu încărcare permanentă și utilă: eforturi, combinații și săgeți
5. Grindă continuă pe două deschideri egale (static nedeterminată)
6. Gruparea fundamentală după CR 0 și alegerea kmod după acțiunea cea mai scurtă
7. Încărcarea din zăpadă pe un acoperiș cu două ape
8. Presiunea de vârf a vântului și presiunile pe zonele unui acoperiș cu două ape
9. Îmbinare lemn-lemn cu un bulon în două planuri de forfecare (Johansen)
10. Îmbinare prin chertare cu prag frontal
11. Stâlp încastrat la bază, în modelul 3D cu bare: deplasări, eforturi și verificarea la compresiune cu încovoiere
12. Capră din doi căpriori cu coardă (grindă cu zăbrele elementară), în modelul 3D
13. Planșeu din grinzi de lemn: frecvența proprie și săgeata sub 1 kN
14. Forța seismică de bază a unei clădiri mici, metoda forțelor laterale

## 1. Stâlp comprimat centric, cu flambaj pe ambele axe

Referință: SR EN 1995-1-1, 6.1.4 și 6.3.2, relațiile (6.2), (6.21)–(6.29); kmod și γM din 2.4.1 și tabelele 2.3 și 3.1; C24 după SR EN 338  
Comanda: `check_member_forces` · fișierul exemplului: `01-stalp-flambaj.json`

**Date**

- Lemn masiv C24: fc,0,k = 21 N/mm², E0,05 = 7400 N/mm²
- Secțiune b × h = 100 × 200 mm, lungimi de flambaj Lf,y = Lf,z = 3,00 m
- N_Ed = 60 kN compresiune, clasa de serviciu 1, durată medie (kmod = 0,8), γM = 1,3

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| σc,0,d [N/mm²] | 60 000 / (100·200) | 3 | 3 | 0% |
| fc,0,d [N/mm²] | 0,8·21 / 1,3 | 12,92 | 12,92 | 0,02% |
| λy | 3000 / (200/√12) | 51,96 | 51,96 | 0% |
| λz | 3000 / (100/√12) | 103,9 | 103,9 | 0,02% |
| λrel,y | (51,96/π)·√(21/7400) | 0,8811 | 0,8811 | 0% |
| λrel,z | (103,9/π)·√(21/7400) | 1,762 | 1,762 | 0,01% |
| kc,y | ky = 0,5·(1 + 0,2·(0,8811 − 0,3) + 0,8811²) = 0,9463; kc = 1/(ky + √(ky² − λrel²)) | 0,7744 | 0,7744 | -0,01% |
| kc,z | kz = 0,5·(1 + 0,2·(1,762 − 0,3) + 1,762²) = 2,199; kc = 1/(kz + √(kz² − λrel²)) | 0,2846 | 0,2846 | -0,01% |
| Grad de utilizare, axa y | 3 / (0,7744·12,92) | 0,2998 | 0,2998 | 0% |
| Grad de utilizare, axa z | 3 / (0,2846·12,92) | 0,8158 | 0,8158 | 0% |

## 2. Grindă încovoiată: rezistență, deversare și forfecare

Referință: SR EN 1995-1-1, 6.1.6, 6.1.7 (cu kcr = 0,67 din A1:2008), 6.3.3 relațiile (6.30)–(6.34), 3.2(3) pentru kh  
Comanda: `check_member_forces` · fișierul exemplului: `02-grinda-incovoiere-deversare.json`

**Date**

- Lemn masiv C24: fm,k = 24 N/mm², fv,k = 4,0 N/mm², E0,05 = 7400 N/mm²
- Secțiune b × h = 80 × 220 mm, lungime efectivă de deversare Lef = 4,00 m
- M_y,Ed = 8,0 kNm, V_z,Ed = 10 kN, clasa de serviciu 2, durată scurtă (kmod = 0,9), γM = 1,3

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| σm,y,d [N/mm²] | 8·10⁶ / (80·220²/6) | 12,4 | 12,4 | -0,03% |
| fm,y,d [N/mm²] | h = 220 > 150 mm, deci kh = 1; 0,9·24 / 1,3 | 16,62 | 16,62 | -0,03% |
| fm,z,d [N/mm²] | înălțimea la încovoierea după z este 80 mm: kh = (150/80)^0,2 = 1,134; 1,134·0,9·24 / 1,3 | 18,84 | 18,84 | 0,01% |
| σm,crit [N/mm²] | 0,78·b²·E0,05 / (h·Lef) = 0,78·80²·7400 / (220·4000) | 41,98 | 41,98 | 0% |
| λrel,m | √(24 / 41,98) | 0,7561 | 0,7561 | 0% |
| kcrit | 0,75 < λrel,m ≤ 1,4: 1,56 − 0,75·0,7561 | 0,9929 | 0,9929 | 0% |
| Grad de utilizare la deversare | 12,4 / (0,9929·16,62) | 0,7514 | 0,7514 | 0% |
| τd [N/mm²] | 1,5·V / (kcr·b·h) = 1,5·10 000 / (0,67·80·220) | 1,272 | 1,272 | 0% |
| fv,d [N/mm²] | 0,9·4,0 / 1,3 | 2,769 | 2,769 | 0,01% |
| Grad de utilizare la forfecare | 1,272 / 2,769 | 0,4594 | 0,4594 | -0,01% |

## 3. Element din lemn lamelar încleiat: întindere cu încovoiere pe două axe

Referință: SR EN 1995-1-1, 6.1.2, 6.2.3 relațiile (6.17) și (6.18), 3.3(3) pentru kh, 6.1.6(2) km = 0,7; GL24h după SR EN 14080  
Comanda: `check_member_forces` · fișierul exemplului: `03-lamelar-intindere-incovoiere.json`

**Date**

- Lemn lamelar GL24h: ft,0,k = 19,2 N/mm², fm,k = 24 N/mm²
- Secțiune b × h = 120 × 240 mm, fără pericol de deversare
- N_Ed = 60 kN întindere, M_y,Ed = 9,0 kNm, M_z,Ed = 1,5 kNm
- Clasa de serviciu 1, durată permanentă (kmod = 0,6), γM = 1,25

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| σt,0,d [N/mm²] | 60 000 / (120·240) | 2,083 | 2,083 | 0,02% |
| ft,0,d [N/mm²] | kh = (600/240)^0,1 = 1,096 ≤ 1,1; 1,096·0,6·19,2 / 1,25 | 10,1 | 10,1 | 0% |
| σm,y,d [N/mm²] | 9·10⁶ / (120·240²/6) | 7,812 | 7,812 | 0,01% |
| σm,z,d [N/mm²] | 1,5·10⁶ / (240·120²/6) | 2,604 | 2,604 | 0,01% |
| fm,y,d [N/mm²] | 1,096·0,6·24 / 1,25 | 12,63 | 12,63 | -0,04% |
| fm,z,d [N/mm²] | înălțime 120 mm: (600/120)^0,1 = 1,175, limitat la kh = 1,1; 1,1·0,6·24 / 1,25 | 12,67 | 12,67 | 0,02% |
| Grad de utilizare (6.17)/(6.18) | (6.17): 0,2063 + 0,6188 + 0,7·0,2055 = 0,9689; (6.18): 0,2063 + 0,7·0,6188 + 0,2055 = 0,8449; se ia maximul | 0,9689 | 0,9689 | 0% |

## 4. Grindă simplu rezemată cu încărcare permanentă și utilă: eforturi, combinații și săgeți

Referință: Statică elementară; CR 0-2012 (gruparea fundamentală, ψ2 = 0,3 pentru locuințe); SR EN 1995-1-1, 6.1.6, 2.2.3 și 7.2 (săgeți cu kdef din tabelul 3.2 și cu deformația din forfecare)  
Comanda: `analyze_beam` · fișierul exemplului: `04-grinda-simplu-rezemata.json`

**Date**

- Grindă simplu rezemată, deschidere L = 4,00 m, C24, secțiune 100 × 240 mm, clasa de serviciu 1 (kdef = 0,6)
- Permanentă g = 1,5 kN/m, utilă (locuințe) q = 2,0 kN/m; greutatea proprie nu se adaugă
- E0,mean = 11 000 N/mm², Gmean = 690 N/mm², I = 100·240³/12 = 115,2·10⁶ mm⁴

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| Reacțiunea din G [kN] | g·L/2 = 1,5·4/2 | 3 | 3 | 0% |
| Reacțiunea din Q [kN] | q·L/2 = 2,0·4/2 | 4 | 4 | 0% |
| M_Ed în 1,35·G + 1,5·Q [kNm] | p = 1,35·1,5 + 1,5·2,0 = 5,025 kN/m; p·L²/8 | 10,05 | 10,05 | 0% |
| Reacțiunea în 1,35·G + 1,5·Q [kN] | 5,025·4/2 | 10,05 | 10,05 | 0% |
| σm,y,d [N/mm²] | 10,05·10⁶ / (100·240²/6) | 10,47 | 10,47 | -0,01% |
| Grad de utilizare la încovoiere | durată medie: fm,d = 0,8·24/1,3 = 14,77; 10,47 / 14,77 | 0,7088 | 0,7088 | 0% |
| w_inst (G + Q) [mm] | p = 3,5 kN/m: 5·p·L⁴/(384·E·I) = 9,207; din forfecare 1,2·p·L²/(8·G·A) = 0,5072 | 9,714 | 9,714 | 0% |
| w_fin [mm] | w_G·(1 + kdef) + w_Q·(1 + ψ2·kdef) = 4,163·1,6 + 5,551·1,18 | 13,21 | 13,21 | 0,01% |
| Limita săgeții finale [mm] | L/250 = 4000/250 (planșeu cu finisaj din lemn) | 16 | 16 | 0% |

## 5. Grindă continuă pe două deschideri egale (static nedeterminată)

Referință: Metoda forțelor, cu reazemul central ca necunoscută și cu deformația din forfecare (factor de formă 1,2 pentru secțiunea dreptunghiulară)  
Comanda: `analyze_beam` · fișierul exemplului: `05-grinda-continua.json`

**Date**

- Două deschideri de 3,00 m, C24, secțiune 80 × 200 mm, încărcare permanentă uniformă p = 4,0 kN/m
- E·I = 11 000·80·200³/12 = 5,867·10¹¹ N·mm², G·A = 690·80·200 = 1,104·10⁷ N
- Fără deformația din forfecare rezultatele clasice sunt R_B = 1,25·p·L = 15,00 kN și M_B = −p·L²/8 = −4,50 kNm; forfecarea mută puțin din reazemul central spre margini

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| Reacțiunea centrală R_B [kN] | grinda de 6 m fără reazemul central: δp = 5·p·(2L)⁴/(384·EI) + 1,2·p·(2L)²/(8·GA) = 117 mm; sub R = 1 N: δ1 = (2L)³/(48·EI) + 1,2·(2L)/(4·GA) = 7,833·10⁻³ mm; R_B = δp/δ1 | 14,94 | 14,94 | -0,02% |
| Reacțiunea marginală R_A [kN] | (4,0·6 − 14,94) / 2 | 4,531 | 4,531 | 0% |
| Momentul pe reazemul central, în 1,35·G [kNm] | M_B = R_A·L − p·L²/2 = 4,531·3 − 18 = -4,406; ×1,35 | -5,949 | -5,949 | 0,01% |

Programul folosește bare Timoshenko, deci reacțiunile unei grinzi continue diferă cu 0,4% (momentul pe reazem cu 2%) față de tabelele clasice, care neglijează forfecarea. La lemn G/E ≈ 1/16, de aceea diferența se vede.

## 6. Gruparea fundamentală după CR 0 și alegerea kmod după acțiunea cea mai scurtă

Referință: CR 0-2012, gruparea fundamentală, cu γG = 1,35, γQ = 1,5 și ψ0 = 0,7; SR EN 1995-1-1, 3.1.3(2): kmod al acțiunii cu durata cea mai scurtă din combinație  
Comanda: `check_element_with_actions` · fișierul exemplului: `06-combinatii-cr0.json`

**Date**

- Momente caracteristice pe acțiuni: G = 2,0 kNm, utilă Q = 3,0 kNm, zăpadă S = 1,5 kNm, vânt W = 1,0 kNm
- C24, secțiune 100 × 200 mm (W = 666 667 mm³), clasa de serviciu 1
- kmod: permanentă 0,6, utilă (medie) 0,8, zăpadă (scurtă) 0,9, vânt (instantanee) 1,1

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| M_Ed în 1,35·G [kNm] | 1,35·2,0 | 2,7 | 2,7 | 0% |
| M_Ed cu Q predominantă și S [kNm] | 1,35·2,0 + 1,5·3,0 + 1,5·0,7·1,5 | 8,775 | 8,775 | 0% |
| kmod în aceeași combinație | cea mai scurtă acțiune este zăpada: 0,9 | 0,9 | 0,9 | 0% |
| Grad de utilizare în aceeași combinație | σ = 8,775·10⁶/666 667 = 13,16; fm,d = 0,9·24/1,3 = 16,62 | 0,7922 | 0,7922 | 0% |
| M_Ed cu S predominantă, Q și W [kNm] | 1,35·2,0 + 1,05·3,0 + 1,5·1,5 + 1,05·1,0 | 9,15 | 9,15 | 0% |
| M_Ed cu Q predominantă, S și W [kNm] | 1,35·2,0 + 1,5·3,0 + 1,05·1,5 + 1,05·1,0 | 9,825 | 9,825 | 0% |
| Grad de utilizare cu vânt (kmod = 1,1) | σ = 14,74; fm,d = 1,1·24/1,3 = 20,31 | 0,7257 | 0,7257 | 0% |
| Indexul combinației determinante | cel mai mare grad de utilizare îl dă 1,35·G + 1,5·Q + 1,05·S (a șasea din listă), nu combinația cu cel mai mare moment | 5 | 5 | 0% |

Combinația cu momentul cel mai mare (cu vânt, 9,825 kNm) nu este determinantă, fiindcă vântul ridică kmod la 1,1. De aceea programul verifică fiecare combinație cu propriul kmod.

## 7. Încărcarea din zăpadă pe un acoperiș cu două ape

Referință: CR 1-1-3/2012, cap. 4 și 5: s = γIs·μi·Ce·Ct·sk, coeficientul de formă μ1 în funcție de pantă și cazurile de încărcare neaglomerată și aglomerată la acoperișuri cu două ape; γIs = 1,10 pentru clasa de importanță II  
Comanda: `roof_snow` · fișierul exemplului: `07-zapada-acoperis.json`

**Date**

- sk = 2,0 kN/m², clasa de importanță II (γIs = 1,10), expunere normală (Ce = 1,0), Ct = 1,0
- Acoperiș cu două ape: 40° pe stânga, 20° pe dreapta, fără parazăpezi

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| μ1 la 40° | 30° < α < 60°: 0,8·(60 − 40)/30 | 0,5333 | 0,5333 | 0,01% |
| μ1 la 20° | α ≤ 30°: 0,8 | 0,8 | 0,8 | 0% |
| s pe apa de 40°, neaglomerată [kN/m²] | 1,10·0,5333·1,0·1,0·2,0 | 1,173 | 1,173 | 0,03% |
| s pe apa de 20°, neaglomerată [kN/m²] | 1,10·0,8·1,0·1,0·2,0 | 1,76 | 1,76 | 0% |
| s pe apa de 40°, cazul (ii) [kN/m²] | 0,5·μ1: 1,10·0,5·0,5333·2,0 | 0,5867 | 0,5867 | -0,01% |
| s pe apa de 20°, cazul (iii) [kN/m²] | 0,5·μ1: 1,10·0,4·2,0 | 0,88 | 0,88 | 0% |

## 8. Presiunea de vârf a vântului și presiunile pe zonele unui acoperiș cu două ape

Referință: CR 1-1-4/2012, cap. 2: factorul de rugozitate cr(z) cu kr(z0), intensitatea turbulenței Iv(z) cu factorul β, factorul de rafală cpq = 1 + 7·Iv, factorul de expunere ce și presiunea de vârf qp; cap. 4: coeficienții cpe,10 pentru acoperișuri cu două ape (direcția θ = 0°, panta 30°)  
Comanda: `roof_wind_zones` · fișierul exemplului: `08-vant-presiune-de-varf.json`

**Date**

- qb = 0,5 kPa, categoria de teren III (z0 = 0,3 m, zmin = 5 m), înălțimea de referință ze = 10 m
- Clasa de importanță III (γIw = 1,0), fără presiune interioară
- Acoperiș cu două ape, panta 30°, clădire 12 × 10 m, arie de referință 10 m²

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| cr²(z) | kr = 0,189·(0,3/0,05)^0,07 = 0,2143; cr² = kr²·ln²(10/0,3) = 0,0459·3,507² | 0,5645 | 0,5645 | -0,01% |
| Iv(z) | √β = √(4,5 − 0,856·ln 0,3) = 2,352; Iv = √β / (2,5·ln(z/z0)) = 2,352/(2,5·3,507) | 0,2683 | 0,2683 | -0,01% |
| cpq(z) | 1 + 7·Iv = 1 + 7·0,2683 | 2,878 | 2,878 | 0% |
| ce(z) | cpq·cr² = 2,878·0,5645 | 1,624 | 1,624 | 0,03% |
| qp(z) [kPa] | ce·qb = 1,624·0,5 | 0,8122 | 0,8122 | 0% |
| Presiune pe zona F [kPa] | cpe,10 = +0,7: 0,7·0,8122 | 0,5685 | 0,5685 | 0,01% |
| Sucțiune pe zona F [kPa] | cpe,10 = −0,5: −0,5·0,8122 | -0,4061 | -0,4061 | 0% |
| Presiune pe zona H [kPa] | cpe,10 = +0,4: 0,4·0,8122 | 0,3249 | 0,3249 | -0,01% |
| Sucțiune pe zona I [kPa] | cpe,10 = −0,4: −0,4·0,8122 | -0,3249 | -0,3249 | 0,01% |
| Sucțiune pe zona J [kPa] | cpe,10 = −0,5: −0,5·0,8122 | -0,4061 | -0,4061 | 0% |

## 9. Îmbinare lemn-lemn cu un bulon în două planuri de forfecare (Johansen)

Referință: SR EN 1995-1-1, 8.2.2 relația (8.7) modurile g, h, j, k, cu efectul de frânghie limitat la 25% pentru buloane; 8.5.1.1 relațiile (8.30) și (8.32); 8.5.2(2) capacitatea șaibei; 7.1 pentru Kser  
Comanda: `analyze_joint` · fișierul exemplului: `09-imbinare-bulon-johansen.json`

**Date**

- Bulon Ø12, fu,k = 400 N/mm², șaibe Ø36 (3d) cu gaură de 13 mm
- Piese laterale t1 = 50 mm, piesă centrală t2 = 100 mm, toate C24 (ρk = 350 kg/m³, ρmean = 420 kg/m³, fc,90,k = 2,5 N/mm²)
- Forța paralelă cu fibrele în toate piesele (α = 0), F_Ed = 10 kN, clasa de serviciu 1, durată medie

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| fh,0,k [N/mm²] | 0,082·(1 − 0,01·12)·350 | 25,26 | 25,26 | -0,02% |
| My,Rk [N·m] | 0,3·fu,k·d^2,6 = 0,3·400·12^2,6 N·mm | 76,75 | 76,75 | -0,01% |
| Fax,Rk (șaiba) [kN] | 3·fc,90,k·A șaibă = 3·2,5·π/4·(36² − 13²) | 6,639 | 6,639 | -0,01% |
| Modul (g) [kN] | fh,1,k·t1·d = 25,26·50·12 | 15,15 | 15,15 | 0,02% |
| Modul (h) [kN] | 0,5·fh,2,k·t2·d = 0,5·25,26·100·12 | 15,15 | 15,15 | 0,02% |
| Modul (j) [kN] | β = 1: 1,05·fh·t1·d/3·[√(4 + 12·My/(fh·d·t1²)) − 1] = 6,809; + min(Fax/4 = 1,66; 25% = 1,702) | 8,468 | 8,468 | 0% |
| Modul (k) [kN] | 1,15·√(2·My·fh·d) = 7,844; + min(Fax/4 = 1,66; 25% = 1,961) | 9,503 | 9,503 | 0% |
| Fv,Rk pe îmbinare [kN] | minimul modurilor × 2 planuri = 2·8,468 | 16,94 | 16,94 | -0,02% |
| Fv,Rd [kN] | 0,8·16,94 / 1,3 | 10,42 | 10,42 | 0,02% |
| Grad de utilizare | 10 / 10,42 | 0,9595 | 0,9595 | 0% |
| Kser pe plan de forfecare [N/mm] | ρm^1,5·d/23 = 420^1,5·12/23 | 4491 | 4491 | 0% |

## 10. Îmbinare prin chertare cu prag frontal

Referință: SR EN 1995-1-1, 6.2.2 relația (6.16) (compresiune sub unghi față de fibre, cu kc,90 = 1) și 6.1.7 (forfecare cu kcr = 0,67); regulile de alcătuire din DIN EN 1995-1-1/NA, NCI NA.12.1 (fața pragului pe bisectoare, t_v ≤ h/4 pentru α ≤ 50°)  
Comanda: `analyze_notch` · fișierul exemplului: `10-prag-frontal.json`

**Date**

- Contrafișă și talpă din C24, lățime b = 100 mm, înălțimea tălpii 200 mm, unghi α = 45°
- Adâncimea pragului t_v = 40 mm, lungimea de forfecare din fața pragului l_v = 300 mm
- N_Ed = 20 kN în contrafișă, clasa de serviciu 2, durată scurtă (kmod = 0,9)

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| σc,α,d pe fața pragului [N/mm²] | fața pragului este pe bisectoare, la α/2 = 22,5° de fibre: N·cos²(α/2)/(b·t_v) = 20 000·cos²22,5°/(100·40) | 4,268 | 4,268 | -0,01% |
| fc,α,d [N/mm²] | fc,0,d = 0,9·21/1,3 = 14,54; fc,90,d = 0,9·2,5/1,3 = 1,731; fc,0,d / (fc,0,d/fc,90,d·sin²22,5° + cos²22,5°) | 6,977 | 6,977 | 0% |
| Grad de utilizare la compresiune | 4,268 / 6,977 | 0,6117 | 0,6117 | 0% |
| τd în fața pragului [N/mm²] | N·cos α / (kcr·b·l_v) = 20 000·cos 45° / (0,67·100·300) | 0,7036 | 0,7036 | 0% |
| Grad de utilizare la forfecare | fv,d = 0,9·4,0/1,3 = 2,769; 0,7036 / 2,769 | 0,2541 | 0,2541 | -0,01% |
| Adâncimea maximă a pragului [mm] | h/4 = 200/4 | 50 | 50 | 0% |

## 11. Stâlp încastrat la bază, în modelul 3D cu bare: deplasări, eforturi și verificarea la compresiune cu încovoiere

Referință: Rezistența materialelor (consolă cu forță la vârf, cu deformația din forfecare); SR EN 1995-1-1, 6.3.2 relația (6.23) și 6.3.3 relația (6.35), cu lungimea de flambaj 2·L a consolei  
Comanda: `analyze_structure3d` · fișierul exemplului: `11-stalp-consola-3d.json`

**Date**

- Stâlp vertical de 3,00 m, încastrat la bază, liber la vârf, C24, secțiune 200 × 200 mm
- La vârf, din acțiunea permanentă: forță orizontală H = 1,5 kN și forță verticală P = 20 kN
- Fără greutate proprie, calcul de ordinul I, coeficient de flambaj β = 2 pe ambele axe
- E·I = 11 000·200⁴/12 = 1,467·10¹² N·mm², G·A = 690·200² = 2,76·10⁷ N

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| Deplasarea orizontală a vârfului [mm] | H·L³/(3·EI) + 1,2·H·L/(GA) = 9,205 + 0,1957 | 9,4 | 9,4 | 0% |
| Scurtarea stâlpului [mm] | −P·L/(E·A) = −20 000·3000/(11 000·200²) | -0,1364 | -0,1364 | 0,03% |
| Rotirea vârfului [rad] | H·L²/(2·EI) | 0,004602 | 0,004602 | 0,01% |
| Momentul din încastrare (reacțiune) [kNm] | H·L = 1,5·3,0 | 4,5 | 4,5 | 0% |
| Reacțiunea verticală [kN] | P | 20 | 20 | 0% |
| N_Ed în 1,35·G [kN] | −1,35·20 | -27 | -27 | 0% |
| M_y,Ed în 1,35·G [kNm] | 1,35·1,5·3,0 | 6,075 | 6,075 | 0% |
| λ | Lf = 2·3,00 = 6,00 m; 6000/(200/√12) | 103,9 | 103,9 | 0,02% |
| kc | λrel = 1,762; k = 2,199 | 0,2846 | 0,2846 | -0,01% |
| Grad de utilizare (6.23) | σc = 0,675, σm = 4,556; fc,0,d = 9,692, fm,d = 11,08 (kmod = 0,6); 0,675/(0,2846·9,692) + 4,556/11,08 | 0,6561 | 0,6561 | -0,01% |
| Grad de utilizare (6.35) | kcrit = 1 (secțiune pătrată); (4,556/11,08)² + 0,675/(0,2846·9,692) | 0,4139 | 0,4139 | 0,01% |

## 12. Capră din doi căpriori cu coardă (grindă cu zăbrele elementară), în modelul 3D

Referință: Metoda izolării nodurilor pentru eforturi; lucrul mecanic virtual (Maxwell–Mohr) pentru deplasări; SR EN 1995-1-1, 6.1.2 și 6.3.2; C24: ft,0,k = 14,5 N/mm²  
Comanda: `analyze_structure3d` · fișierul exemplului: `12-capra-cu-coarda-3d.json`

**Date**

- Deschidere 4,00 m, înălțime la coamă 1,50 m (căpriori de 2,50 m, sin α = 0,6, cos α = 0,8)
- Toate barele C24, 100 × 100 mm, articulate la capete; reazem fix în stânga, mobil pe orizontală în dreapta
- Forță verticală permanentă la coamă P = 12 kN; fără greutate proprie; E·A = 11 000·100² = 1,1·10⁸ N

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| N în căpriori [kN] | nodul de la coamă: −P/(2·sin α) = −12/(2·0,6) | -10 | -10 | 0% |
| N în coardă [kN] | nodul de reazem: 10·cos α = 10·0,8 | 8 | 8 | 0% |
| Reacțiunea verticală [kN] | P/2 | 6 | 6 | 0% |
| Deplasarea reazemului mobil [mm] | alungirea corzii: N·L/(EA) = 8000·4000/(1,1·10⁸) | 0,2909 | 0,2909 | 0% |
| Săgeata la coamă [mm] | Σ N·n·L/(EA), cu n din forța unitate la coamă (n = −0,8333 în căpriori, +0,6667 în coardă): [2·10 000·0,8333·2500 + 8000·0,6667·4000]/(1,1·10⁸) | -0,5727 | -0,5727 | 0% |
| N_Ed în căprior, 1,35·G [kN] | −1,35·10 | -13,5 | -13,5 | 0% |
| Grad de utilizare la flambaj, căprior | λ = 2500/(100/√12) = 86,6; λrel = 1,469; kc = 0,3934; σ = 1,35 N/mm²; fc,0,d = 0,6·21/1,3 = 9,692 | 0,354 | 0,354 | 0,01% |
| Grad de utilizare la întindere, coardă | σ = 10 800/10 000 = 1,08; kh = (150/100)^0,2 = 1,084; ft,0,d = 1,084·0,6·14,5/1,3 = 7,258 | 0,1488 | 0,1488 | 0,01% |

## 13. Planșeu din grinzi de lemn: frecvența proprie și săgeata sub 1 kN

Referință: SR EN 1995-1-1, 7.3.3: relația (7.5) pentru f1 și criteriul (7.3) w/F ≤ a; repartiția transversală a forței de 1 kN (k_dist) nu este dată de EN, programul folosește expresia din anexa națională britanică, cu limita inferioară 0,30  
Comanda: `analyze_floor` · fișierul exemplului: `13-planseu-vibratii.json`

**Date**

- Grinzi C24 de 50 × 200 mm la 0,60 m interax, deschidere 4,00 m, simplu rezemate
- Încărcare permanentă 1,0 kN/m² (plus greutatea grinzilor, cu ρmean = 420 kg/m³), utilă 2,0 kN/m²
- Lățimea planșeului 5,0 m, rigiditatea podinei (EI)_b = 4300 N·m²/m, a = 1,5 mm/kN

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| (EI)_l [kN·m²/m] | E·I/interax = 11 000·50·200³/12 / 0,6 (N·mm² pe metru, apoi în kN·m²) | 611,1 | 611,1 | 0% |
| Masa m [kg/m²] | 1000/9,81 + 420·0,05·0,20/0,6 = 101,9 + 7,0 | 108,9 | 108,9 | 0,03% |
| f1 [Hz] | π/(2·ℓ²)·√((EI)_l/m) = π/32·√(611100/108,9) | 7,353 | 7,353 | 0% |
| w/F [mm/kN] | o grindă singură: F·ℓ³/(48·E·I) = 3,636 mm; ×k_dist = 0,30 | 1,091 | 1,091 | -0,01% |

Frecvența iese sub 8 Hz, deci exemplul arată și cazul în care programul cere investigații speciale (7.3.3(1)).

## 14. Forța seismică de bază a unei clădiri mici, metoda forțelor laterale

Referință: P100-1/2013, metoda forțelor seismice statice echivalente: F_b = γI·a_g·β0·λ/q · G_total pe palierul spectrului (T1 < T_C), perioada T1 = C_t·H^(3/4) cu C_t = 0,05; masa din G + Σψ2·Q cu ψ2 din CR 0-2012 (0,3 utilă de locuințe, 0,4 zăpadă)  
Comanda: `analyze_building_seismic` · fișierul exemplului: `14-seism-forta-de-baza.json`

**Date**

- a_g = 0,20 g, clasa de importanță III (γI = 1,0), β0 = 2,5, λ = 1,0, factor de comportare q = 2,0, T_C = 0,7 s
- Planșeu: G = 90 kN, utilă Q = 60 kN; acoperiș: G = 40 kN, zăpadă S = 80 kN
- Înălțimea clădirii 5,60 m; rigiditatea laterală a pereților 20 kN/mm pe X și 12 kN/mm pe Y
- Câte doi pereți egali pe fiecare direcție (10 m pe X, 6 m pe Y)

**Calcul de mână și comparație**

| Mărime | Calcul de mână | De mână | WoodCalc | Abatere |
|---|---|---:|---:|---:|
| Greutatea planșeului la seism [kN] | G + ψ2·Q = 90 + 0,3·60 | 108 | 108 | 0% |
| Greutatea acoperișului la seism [kN] | G + ψ2·S = 40 + 0,4·80 | 72 | 72 | 0% |
| Coeficientul seismic | γI·a_g·β0·λ/q = 1,0·0,20·2,5·1,0/2,0 | 0,25 | 0,25 | 0% |
| Forța de bază F_b [kN] | 0,25·(108 + 72) | 45 | 45 | 0% |
| T1 empiric [s] | 0,05·5,6^0,75 | 0,182 | 0,182 | 0,01% |
| T1 pe X din rigiditate [s] | m = 180/9,81 = 18,35 t; 2π·√(m/K) = 2π·√(18,35/20 000) | 0,1903 | 0,1903 | 0,01% |
| T1 pe Y din rigiditate [s] | 2π·√(18,35/12 000) | 0,2457 | 0,2457 | 0% |
| Forța pe un perete de pe X [kN] | doi pereți de aceeași lungime: F_b/2 | 22,5 | 22,5 | 0% |
