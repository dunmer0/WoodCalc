// Sigla din Setări ca rastru mic în culorile AutoCAD: DXF R12 nu poate purta imagini.
import type { Bitmap } from "./types";

/** Paleta AutoCAD (ACI) aproximată: 24 de nuanțe × 5 luminozități × 2 saturații și griurile */
const PALETTE: [number, number, number, number][] = (() => {
  const out: [number, number, number, number][] = [];
  const V = [1, 0.65, 0.5, 0.3, 0.15];
  for (let i = 10; i < 250; i++) {
    const hue = (Math.floor(i / 10) - 1) * 15, v = V[Math.floor((i % 10) / 2)], half = i % 2 === 1;
    const ch = (n: number) => {
      const k = (n + hue / 60) % 6, c = 1 - Math.max(0, Math.min(1, Math.min(k, 4 - k)));
      return Math.round(255 * v * (half ? 0.5 + c / 2 : c));
    };
    out.push([i, ch(5), ch(3), ch(1)]);
  }
  [51, 91, 132, 173, 214].forEach((g, k) => out.push([250 + k, g, g, g]));
  return out;
})();

const nearest = new Map<number, number>();
function aci(r: number, g: number, b: number): number {
  // 4 biți pe canal ajung pentru o siglă și fac dreptunghiuri mai mari
  const q = (x: number) => Math.min(255, Math.round(x / 17) * 17);
  [r, g, b] = [q(r), q(g), q(b)];
  const key = (r << 16) | (g << 8) | b;
  let c = nearest.get(key);
  if (c === undefined) {
    let best = Infinity;
    c = 7;
    for (const [i, pr, pg, pb] of PALETTE) {
      const d = 2 * (pr - r) ** 2 + 4 * (pg - g) ** 2 + 3 * (pb - b) ** 2;
      if (d < best) { best = d; c = i; }
    }
    nearest.set(key, c);
  }
  return c;
}

let last: { src: string; bmp: Bitmap | null } | null = null;
/** Cel mult `max` pixeli pe latura mare; albul și transparentul rămân goale */
export async function logoBitmap(src: string, max = 200): Promise<Bitmap | null> {
  if (!src) return null;
  if (last?.src === src) return last.bmp;
  const img = new Image();
  img.src = src;
  const ok = await img.decode().then(() => true, () => false);
  let bmp: Bitmap | null = null;
  if (ok && img.width && img.height) {
    const k = max / Math.max(img.width, img.height);
    const w = Math.max(1, Math.round(img.width * k)), h = Math.max(1, Math.round(img.height * k));
    const c = document.createElement("canvas");
    c.width = w; c.height = h;
    const g = c.getContext("2d")!;
    g.imageSmoothingQuality = "high";
    g.drawImage(img, 0, 0, w, h);
    const d = g.getImageData(0, 0, w, h).data;
    const px = Array.from({ length: w * h }, (_, i) => {
      const [r, gr, b, a] = d.subarray(4 * i, 4 * i + 4);
      return a < 128 || Math.min(r, gr, b) > 235 ? 0 : aci(r, gr, b);
    });
    bmp = { w, h, px };
  }
  last = { src, bmp };
  return bmp;
}
