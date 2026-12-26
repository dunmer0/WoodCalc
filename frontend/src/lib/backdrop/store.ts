// Geometria fundalurilor: în memorie cât e deschis proiectul, în IndexedDB între sesiuni (salvarea
// automată din localStorage nu încape modele IFC) și, comprimată, în fișierul .woodcalc.json.
import type { StructureState } from "../structure/structure3d";
import { decodeGeo, encodeGeo, type BackdropGeo } from "./types";

const DB = "woodcalc-backdrops", TABLE = "geo";
const cache = new Map<string, BackdropGeo>();

function db(): Promise<IDBDatabase> {
  return new Promise((ok, bad) => {
    const r = indexedDB.open(DB, 1);
    r.onupgradeneeded = () => r.result.createObjectStore(TABLE);
    r.onsuccess = () => ok(r.result);
    r.onerror = () => bad(r.error);
  });
}
async function tx<T>(mode: IDBTransactionMode, f: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const d = await db();
  try {
    return await new Promise<T>((ok, bad) => {
      const t = d.transaction(TABLE, mode), r = f(t.objectStore(TABLE));
      t.oncomplete = () => ok(r.result);
      t.onerror = t.onabort = () => bad(t.error);
    });
  } finally {
    d.close();
  }
}

/** Păstrează geometria și întoarce cheia ei. `false` = a rămas doar în memorie (fără spațiu pe disc). */
export async function putGeo(g: BackdropGeo): Promise<{ key: string; kept: boolean }> {
  const key = crypto.randomUUID();
  cache.set(key, g);
  return { key, kept: await keepGeo(key, encodeGeo(g)) };
}
async function keepGeo(key: string, b: Uint8Array): Promise<boolean> {
  try { await tx("readwrite", (s) => s.put(b, key)); return true; } catch { return false; }
}
export async function getGeo(key: string): Promise<BackdropGeo | null> {
  const c = cache.get(key);
  if (c) return c;
  try {
    const b = await tx<Uint8Array | undefined>("readonly", (s) => s.get(key));
    if (!b) return null;
    const g = decodeGeo(b);
    cache.set(key, g);
    return g;
  } catch {
    return null;
  }
}

const keysOf = (list: StructureState[] | undefined) => new Set((list ?? []).flatMap((s) => (s.backdrops ?? []).map((b) => b.data)));

const pipe = async (b: BlobPart, s: ReadableWritablePair<Uint8Array<ArrayBuffer>, BufferSource>) => new Uint8Array(await new Response(new Blob([b]).stream().pipeThrough(s)).arrayBuffer());
/** Pentru fișierul proiectului: cheie → base64 (gzip) */
export async function packGeos(list: StructureState[] | undefined): Promise<Record<string, string> | undefined> {
  const out: Record<string, string> = {};
  for (const k of keysOf(list)) {
    const g = await getGeo(k);
    if (!g) continue;
    const z = await pipe(encodeGeo(g), new CompressionStream("gzip"));
    let s = "";
    for (let i = 0; i < z.length; i += 0x8000) s += String.fromCharCode(...z.subarray(i, i + 0x8000));
    out[k] = btoa(s);
  }
  return Object.keys(out).length ? out : undefined;
}
export async function unpackGeos(d: Record<string, string> | undefined) {
  for (const [k, s] of Object.entries(d ?? {})) {
    const raw = await pipe(Uint8Array.from(atob(s), (c) => c.charCodeAt(0)), new DecompressionStream("gzip"));
    cache.set(k, decodeGeo(raw));
    await keepGeo(k, raw);
  }
}

/** La pornire: șterge geometria pe care n-o mai folosește niciun proiect păstrat pe calculator */
export async function sweepGeos(used: (StructureState[] | undefined)[]) {
  try {
    const keep = new Set(used.flatMap((l) => [...keysOf(l)]));
    for (const k of await tx("readonly", (s) => s.getAllKeys())) if (!keep.has(String(k))) await tx("readwrite", (s) => s.delete(k));
  } catch {
    /* fără IndexedDB */
  }
}
