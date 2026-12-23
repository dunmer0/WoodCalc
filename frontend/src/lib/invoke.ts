// Apelul comenzilor Rust. O verificare imposibilă (mecanism, piesă fără tije) are utilizarea
// infinită, pe care JSON o trimite ca `null`; aici redevine infinit, altfel ar arăta „0%, trece”.
import { invoke as call } from "@tauri-apps/api/core";

function restoreInfinity(x: unknown): void {
  if (Array.isArray(x)) {
    // listele de numere (rețele, câmpuri de tensiuni) nu au ce repara
    if (typeof x[0] === "number") return;
    for (const v of x) if (v !== null && typeof v === "object") restoreInfinity(v);
  } else if (x !== null && typeof x === "object") {
    const o = x as Record<string, unknown>;
    for (const k in o) {
      const v = o[k];
      if (v === null) {
        if (k.endsWith("utilization")) o[k] = Infinity;
      } else if (typeof v === "object") restoreInfinity(v);
    }
  }
}

export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const r = await call<T>(cmd, args);
  restoreInfinity(r);
  return r;
}
