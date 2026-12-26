// Relațiile de verificare afișate în breviar, după referința din normă a fiecărei verificări.
// Indicii se scriu ca în LaTeX (σ_{m,y,d}, k_m); `symHtml` îi transformă în HTML.

const F: [RegExp, string[]][] = [
  [/\(C\.10\)/, ["λ_{ef} = √(λ² + η · n / 2 · λ_1²);  λ = L_{f,z} · √(A_{tot} / I_{tot});  λ_1 = √12 · ℓ_1 / b ≥ 30", "σ_{c,0,d} / (k_{c,z} · f_{c,0,d}) + k_m · σ_{m,y,d} / f_{m,y,d} + σ_{m,z,d} / f_{m,z,d} ≤ 1,  k_{c,z} din λ_{ef} (6.3.2)"]],
  [/\(C\.3\)/, ["λ_{ef} = L_{f,z} · √(A_{tot} / I_{ef});  I_{ef} = Σ(I_i + γ_i · A_i · a_i²),  γ_i din lunecarea tijelor: K_u / s, pe lungimea L_{f,z} (Anexa B)", "K_u = 2 / 3 · K_{ser};  în timp: E / (1 + ψ_2 · k_{def}), K_u / (1 + 2 · ψ_2 · k_{def}) (2.3.2.2(3))", "σ_{c,0,d} / (k_{c,z} · f_{c,0,d}) + k_m · σ_{m,y,d} / f_{m,y,d} + σ_{m,z,d} / f_{m,z,d} ≤ 1,  k_{c,z} din λ_{ef} (6.3.2)"]],
  [/\(B\.10\)/, ["F_1 = γ_1 · E_1 · A_1 · a_1 · s / (EI)_{ef} · (V_d + V_y) ≤ F_{v,Rd}", "V_d = F_{c,d} / (120 · k_c) (λ_{ef} < 30);  F_{c,d} · λ_{ef} / (3600 · k_c) (λ_{ef} < 60);  F_{c,d} / (60 · k_c) (λ_{ef} ≥ 60)"]],
  [/\(C\.13\)/, ["V_d = F_{c,d} / (120 · k_c) (λ_{ef} < 30);  F_{c,d} · λ_{ef} / (3600 · k_c) (λ_{ef} < 60);  F_{c,d} / (60 · k_c) (λ_{ef} ≥ 60)", "T_d = (V_d + V_y) · ℓ_1 / a_1;  T = T_d (2 piese), 0,5 · T_d (3), 0,4 · T_d (4)", "τ_d = 1,5 · T / (k_{cr} · h · ℓ_2) ≤ f_{v,d}"]],
  [/\(6\.23\).*pe o piesă/, ["(σ_{Mz,d} − σ_{N,d}) / (k_c · f_{c,0,d}) + σ_{m,y,d} / f_{m,y,d} și σ_{m,z,d} / f_{m,z,d} (cu k_m = 0,7 pe una din ele) ≤ 1;  k_c = k_{c,y} pe toată lungimea, k_{c,1} între prinderi", "cu fururi: σ_{Mz,d} = M_z · z_1 / I_{tot};  σ_{m,z,d} = M_z · b / (2 · I_{tot}) + V_y · ℓ_1 / (2 · n · W_z)", "alăturate, cu tije (B.7, B.8): σ_{Mz,d} = γ_1 · a_1 · M_z / I_{ef};  σ_{m,z,d} = 0,5 · b · M_z / I_{ef}"]],
  [/\(6\.17\).*pe o piesă/, ["(σ_{Mz,d} + σ_{N,d}) / f_{t,0,d} + σ_{m,y,d} / f_{m,y,d} și σ_{m,z,d} / f_{m,z,d} (cu k_m = 0,7 pe una din ele) ≤ 1", "cu fururi: σ_{Mz,d} = M_z · z_1 / I_{tot};  σ_{m,z,d} = M_z · b / (2 · I_{tot}) + V_y · ℓ_1 / (2 · n · W_z)", "alăturate, cu tije (B.7, B.8): σ_{Mz,d} = γ_1 · a_1 · M_z / I_{ef};  σ_{m,z,d} = 0,5 · b · M_z / I_{ef}"]],
  [/EC5-1-2 4\.2\.2 \(4\.1\)/, ["d_{char,n} = β_n · t;  d_{ef} = d_{char,n} + k_0 · d_0,  d_0 = 7 mm,  k_0 = min(t / 20; 1)", "b_{fi} = b − n_b · d_{ef};  h_{fi} = h − n_h · d_{ef}  (n = numărul fețelor expuse pe direcția respectivă)"]],
  [/\(6\.14\)/, ["τ_{tor,d} ≤ k_{shape} · f_{v,d};  k_{shape} = min(1 + 0,05 · h / b;  1,3)  (A2:2014)"]],
  [/\(6\.1\)/, ["σ_{t,0,d} = N_d / A ≤ f_{t,0,d}"]],
  [/\(6\.2\)/, ["σ_{c,0,d} = N_d / A ≤ f_{c,0,d}"]],
  [/6\.1\.5/, ["σ_{c,90,d} = F_{c,90,d} / A_{ef} ≤ k_{c,90} · f_{c,90,d}"]],
  [/\(6\.11\)/, ["σ_{m,y,d} / f_{m,y,d} + k_m · σ_{m,z,d} / f_{m,z,d} ≤ 1", "k_m · σ_{m,y,d} / f_{m,y,d} + σ_{m,z,d} / f_{m,z,d} ≤ 1   (k_m = 0,7)"]],
  [/6\.1\.7 \(combinare/, ["(τ_{y,d} / f_{v,d})² + (τ_{z,d} / f_{v,d})² ≤ 1"]],
  [/\(6\.13\)/, ["τ_d = 1,5 · V_d / (k_{cr} · b · h) ≤ f_{v,d}"]],
  [/\(6\.16\)/, ["σ_{c,α,d} ≤ f_{c,α,d} = f_{c,0,d} / (f_{c,0,d} / (k_{c,90} · f_{c,90,d}) · sin²α + cos²α)"]],
  [/\(6\.60\)/, ["τ_d = 1,5 · V / (b_{ef} · h_{ef}) ≤ k_v · f_{v,d}", "k_v = min(1;  k_n · (1 + 1,1 · i^{1,5} / √h) / (√h · (√(α · (1 − α)) + 0,8 · x / h · √(1/α − α²)))),  α = h_{ef} / h"]],
  [/\(6\.17\)/, ["σ_{t,0,d} / f_{t,0,d} + σ_{m,y,d} / f_{m,y,d} + k_m · σ_{m,z,d} / f_{m,z,d} ≤ 1", "σ_{t,0,d} / f_{t,0,d} + k_m · σ_{m,y,d} / f_{m,y,d} + σ_{m,z,d} / f_{m,z,d} ≤ 1"]],
  [/\(6\.19\)/, ["(σ_{c,0,d} / f_{c,0,d})² + σ_{m,y,d} / f_{m,y,d} + k_m · σ_{m,z,d} / f_{m,z,d} ≤ 1", "(σ_{c,0,d} / f_{c,0,d})² + k_m · σ_{m,y,d} / f_{m,y,d} + σ_{m,z,d} / f_{m,z,d} ≤ 1"]],
  [/\(6\.23\)/, ["σ_{c,0,d} / (k_{c,y} · f_{c,0,d}) + σ_{m,y,d} / f_{m,y,d} + k_m · σ_{m,z,d} / f_{m,z,d} ≤ 1", "λ_{rel,y} = λ_y / π · √(f_{c,0,k} / E_{0,05});  k_{c,y} = 1 / (k_y + √(k_y² − λ_{rel,y}²))"]],
  [/\(6\.24\)/, ["σ_{c,0,d} / (k_{c,z} · f_{c,0,d}) + k_m · σ_{m,y,d} / f_{m,y,d} + σ_{m,z,d} / f_{m,z,d} ≤ 1", "k_z = 0,5 · (1 + β_c · (λ_{rel,z} − 0,3) + λ_{rel,z}²),  β_c = 0,2 (masiv) / 0,1 (încleiat)"]],
  [/\(6\.33\)/, ["σ_{m,d} ≤ k_{crit} · f_{m,d}", "λ_{rel,m} = √(f_{m,k} / σ_{m,crit});  σ_{m,crit} = 0,78 · b² · E_{0,05} / (h · L_{ef})"]],
  [/\(6\.35\)/, ["(σ_{m,d} / (k_{crit} · f_{m,d}))² + σ_{c,d} / (k_{c,z} · f_{c,0,d}) ≤ 1"]],
  [/7\.2, NB/, ["w_{inst} ≤ l / 300 (consolă: 2l / 300)"]],
  [/2\.3\.2\.2/, [
    "w_{fin} = w_{inst,G}·(1 + k_{def}) + w_{inst,Q1}·(1 + ψ_{2,1}·k_{def}) + Σ w_{inst,Qi}·(ψ_{0,i} + ψ_{2,i}·k_{def})",
    "w_{net,fin} = w_{fin} − w_c ≤ w_{lim}",
  ]],
  [/8\.1\.4/, ["F_{90,Rk} = 14 · b · w · √(h_e / (1 − h_e / h));  F_{v,Ed} ≤ k_{mod} · F_{90,Rk} / γ_M"]],
  [/EC5 Anexa A/, ["F_{bs,Rk} = max(1,5 · A_{net,t} · f_{t,0,k};  0,7 · A_{net,v} · f_{v,k});  N ≤ k_{mod} · F_{bs,Rk} / γ_M", "A_{net,t} = L_{net,t} · t_1;  A_{net,v} = L_{net,v} · t_1 (modurile c, f, j/l, k, m) sau L_{net,v} / 2 · (L_{net,t} + 2 · t_{ef})"]],
  [/\(8\.18\)/, ["F_{v,Rd} = k_{mod} · F_{v,Rk} / γ_M;  F_{v,ef,Rk} = n_{ef} · F_{v,Rk}"]],
  [/\(8\.23\)|\(8\.24\)/, ["F_{ax,Rk} = min(f_{ax,k} · d · t_{pen};  f_{ax,k} · d · t + f_{head,k} · d_h²)"]],
  [/\(8\.28\)/, ["F_{ax,Ed} / F_{ax,Rd} + F_{v,Ed} / F_{v,Rd} ≤ 1"]],
  [/\(8\.29\)/, ["(F_{ax,Ed} / F_{ax,Rd})² + (F_{v,Ed} / F_{v,Rd})² ≤ 1"]],
  [/8\.5\.2/, ["F_{ax,Rk} = 3 · f_{c,90,k} · A_{șaibă} (strivirea lemnului sub șaibă)"]],
  [/\(8\.38\)/, ["F_{ax,α,Rk} = n_{ef} · f_{ax,k} · d · l_{ef} · k_d / (1,2 · cos²α + sin²α)"]],
  [/^EC5 8\.6$|^EC5 8\.2 \(/, ["F_{v,Rd} = k_{mod} · F_{v,Rk} / γ_M;  F_{v,Rk} = min(modurile Johansen);  F_{v,Ed} ≤ n_{ef} · F_{v,Rd}"]],
  [/9\.2\.4\.2 \(9\.20\)/, ["F_{v,Rd} = Σ F_{i,v,Rd};  F_{i,v,Rd} = F_{f,Rd} · b_i · c_i / s;  c_i = 1 (b_i ≥ b_0) sau b_i / b_0"]],
  [/1993-1-1 6\.2\.5/, ["M_{Ed} ≤ M_{c,Rd} = W_y · f_y / γ_{M0}   (W_{pl,y} la clasele 1, 2; W_{el,y} la clasa 3)"]],
  [/1993-1-1 6\.2\.6/, ["V_{Ed} ≤ V_{pl,Rd} = A_v · (f_y / √3) / γ_{M0}"]],
  [/1993-1-1 6\.2\.8/, ["V_{Ed} > 0,5 · V_{pl,Rd}:  M_{y,V,Rd} = (W_{pl,y} − ρ · A_w² / (4 · t_w)) · f_y / γ_{M0};  ρ = (2 · V_{Ed} / V_{pl,Rd} − 1)²"]],
  [/1993-1-1 6\.3\.2\.3/, [
    "M_{Ed} ≤ M_{b,Rd} = χ_{LT,mod} · W_y · f_y / γ_{M1}",
    "λ̄_{LT} = √(W_y · f_y / M_{cr});  Φ_{LT} = 0,5 · [1 + α_{LT} · (λ̄_{LT} − 0,4) + 0,75 · λ̄_{LT}²];  χ_{LT} = 1 / (Φ_{LT} + √(Φ_{LT}² − 0,75 · λ̄_{LT}²))",
    "χ_{LT,mod} = χ_{LT} / f ≤ 1;  f = 1 − 0,5 · (1 − k_c) · [1 − 2 · (λ̄_{LT} − 0,8)²];  k_c = 1 / √C_1",
    "M_{cr} = C_1 · π² · E · I_z / L² · [√(I_w / I_z + L² · G · I_t / (π² · E · I_z) + (C_2 · z_g)²) − C_2 · z_g]",
  ]],
  [/1993-1-1 6\.3\.2\.2/, [
    "M_{Ed} ≤ M_{b,Rd} = χ_{LT} · W_y · f_y / γ_{M1}",
    "λ̄_{LT} = √(W_y · f_y / M_{cr});  Φ_{LT} = 0,5 · [1 + α_{LT} · (λ̄_{LT} − 0,2) + λ̄_{LT}²];  χ_{LT} = 1 / (Φ_{LT} + √(Φ_{LT}² − λ̄_{LT}²))",
    "M_{cr} = C_1 · π² · E · I_z / L² · [√(I_w / I_z + L² · G · I_t / (π² · E · I_z) + (C_2 · z_g)²) − C_2 · z_g]",
  ]],
  [/1993-1-1 6\.2\.1\(7\)/, ["M_{y,Ed} / M_{Rd} + M_{fl,Ed} / M_{fl,Rd} ≤ 1;  M_{fl,Ed} = B_{Ed} / (h − t_f);  M_{fl,Rd} = t_f · b² / 4 · f_y / γ_{M0}", "B_{Ed} = m_T · a² · (1 − 1 / cosh(L / 2a));  a = √(E · I_w / (G · I_t));  m_T = q · e"]],
  [/1993-1-1 6\.2\.7\(9\)/, ["V_{Ed} ≤ V_{pl,T,Rd} = √(1 − τ_{t,Ed} / (1,25 · (f_y / √3) / γ_{M0})) · V_{pl,Rd};  τ_{t,Ed} = T_{Ed} · t / I_t"]],
  [/1993-1-5 6\./, ["F_{Ed} ≤ F_{Rd} = f_{yw} · L_{eff} · t_w / γ_{M1};  L_{eff} = χ_F · ℓ_y;  χ_F = 0,5 / λ̄_F ≤ 1", "λ̄_F = √(ℓ_y · t_w · f_{yw} / F_{cr});  F_{cr} = 0,9 · k_F · E · t_w³ / h_w", "ℓ_y = s_s + 2·t_f·(1 + √(m_1 + m_2));  m_1 = f_{yf}·b_f / (f_{yw}·t_w);  m_2 = 0,02·(h_w / t_f)² (0 dacă λ̄_F ≤ 0,5);  la capăt ℓ_y = min(ℓ_e + t_f·√(m_1/2 + (ℓ_e/t_f)² + m_2); ℓ_e + t_f·√(m_1 + m_2))"]],
  [/1993-1-5 7\.2/, ["F_{Ed} / F_{Rd} + 0,8 · M_{Ed} / M_{Rd} ≤ 1,4"]],
  [/EN 1990 A1\.4/, ["w ≤ L / limita stabilită pe proiect (SR EN 1993-1-1/NA 7.2.1 → EN 1990 A1.4)"]],
  [/1993-1-1 6\.2\.3/, ["N_{t,Ed} ≤ N_{u,Rd} = 0,9 · A_{net} · f_u / γ_{M2}"]],
  [/NP 005-2022 4\.5\.1/, ["R_{d,fragil} ≥ γ_{Rd} · R_{d,ductil},  γ_{Rd} = 1,2"]],
];

/** Relațiile pentru o referință, sau o listă goală dacă nu avem una în bibliotecă. */
export function formulasFor(reference: string): string[] {
  for (const [re, f] of F) if (re.test(reference)) return f;
  return [];
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** Formatează o relație scrisă cu indici în stil LaTeX (σ_{m,y,d}, k_m) ca HTML. */
export function symHtml(text: string): string {
  return esc(text).replace(/_\{([^}]*)\}|_([A-Za-z0-9]+)/g, (_m, a: string | undefined, b: string | undefined) => `<sub>${a ?? b}</sub>`);
}

/** Un singur simbol din lista de valori (fără ambiguitate): prima literă + indice. */
export function symbolHtml(symbol: string): string {
  if (/[\s/()]/.test(symbol) || symbol.length < 2) return esc(symbol);
  const i = symbol.indexOf("_");
  if (i > 0) return `${esc(symbol.slice(0, i))}<sub>${esc(symbol.slice(i + 1))}</sub>`;
  const chars = [...symbol];
  return `${esc(chars[0])}<sub>${esc(chars.slice(1).join(""))}</sub>`;
}
