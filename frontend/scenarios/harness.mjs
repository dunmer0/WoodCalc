// Pornește aplicația construită (frontend/dist) într-un Chromium fără fereastră și trimite
// cererile de calcul la programul `invoke` din woodcalc-core, exact ca aplicația de birou.
// Ține jurnalul cererilor (comanda + amprenta datelor trimise): tot ce face o unealtă în model
// ajunge în datele trimise la calcul, deci jurnalul arată dacă un scenariu dă același model.
import { createRequire } from "module";
import { createHash } from "crypto";
import { spawnSync } from "child_process";
import http from "http";
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const here = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(here, "../..");
const DIST = path.join(ROOT, "frontend/dist");
const BIN = path.join(ROOT, "target/release/examples", process.platform === "win32" ? "invoke.exe" : "invoke");
const MIME = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".wasm": "application/wasm", ".png": "image/png", ".json": "application/json" };

function playwright() {
  const require = createRequire(import.meta.url);
  try {
    return require("playwright");
  } catch {
    const global = spawnSync("npm", ["root", "-g"], { shell: true }).stdout.toString().trim();
    return createRequire(path.join(global, "x.js"))("playwright");
  }
}

function serve() {
  const server = http.createServer((req, res) => {
    let p = path.join(DIST, decodeURIComponent(req.url.split("?")[0]));
    if (!p.startsWith(DIST) || !fs.existsSync(p) || fs.statSync(p).isDirectory()) p = path.join(DIST, "index.html");
    res.writeHead(200, { "content-type": MIME[path.extname(p)] || "application/octet-stream" });
    fs.createReadStream(p).pipe(res);
  });
  return new Promise((done) => server.listen(0, "127.0.0.1", () => done(server)));
}

const short = (x) => createHash("sha256").update(JSON.stringify(x ?? null)).digest("hex").slice(0, 16);

export async function open() {
  for (const [what, p, how] of [["frontend-ul construit", path.join(DIST, "index.html"), "npm run build"], ["programul invoke", BIN, "cargo build --release -p woodcalc-core --example invoke"]]) {
    if (!fs.existsSync(p)) throw new Error(`Lipsește ${what} (${p}). Rulează: ${how}`);
  }
  const server = await serve();
  const browser = await playwright().chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1500, height: 950 }, deviceScaleFactor: 1 });
  /** Jurnalul cererilor: comanda și amprenta datelor */
  const requests = [];
  /** Datele ultimei cereri din fiecare comandă */
  const last = {};
  const errors = [];
  let pending = 0;
  await page.exposeFunction("__ipc", (cmd, args) => {
    if (cmd !== "command") return "null";
    if (args.cmd === "cancel") return "null";
    pending += 1;
    requests.push(`${args.cmd} ${short(args.args)}`);
    last[args.cmd] = args.args;
    const r = spawnSync(BIN, { input: JSON.stringify({ cmd: args.cmd, args: args.args }), maxBuffer: 1 << 30 });
    pending -= 1;
    return r.stdout.toString() || "null";
  });
  await page.addInitScript(() => {
    window.__TAURI_INTERNALS__ = {
      invoke: async (cmd, args) => {
        const out = JSON.parse(await window.__ipc(cmd, args));
        if (out && typeof out === "object" && !Array.isArray(out) && "error" in out && Object.keys(out).length === 1) throw out.error;
        return out;
      },
      transformCallback: () => 0,
      metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
    };
  });
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.waitForTimeout(1500);

  /** Așteaptă până când nu mai pleacă cereri (recalcularea pornește cu întârziere după o modificare) */
  async function settle(quiet = 1200) {
    let seen = -1;
    while (seen !== requests.length || pending > 0) {
      seen = requests.length;
      await page.waitForTimeout(quiet);
    }
  }
  return { page, requests, last, errors, settle, close: async () => { await browser.close(); server.close(); } };
}

/** Un scenariu: pași cu nume; după fiecare pas se așteaptă liniștea, se face o captură și se notează câte cereri au plecat. */
export async function scenario(name, steps, { out, update }) {
  const app = await open();
  const marks = [];
  const failed = [];
  try {
    let k = 0;
    for (const [title, run] of steps) {
      k += 1;
      try {
        await run(app);
      } catch (e) {
        failed.push(`${title}: ${String(e.message ?? e).split("\n")[0]}`);
      }
      await app.settle();
      marks.push(`# ${title}`, ...app.requests.splice(0));
      if (out) {
        fs.mkdirSync(path.join(out, name), { recursive: true });
        await app.page.screenshot({ path: path.join(out, name, `${String(k).padStart(2, "0")}-${title.replace(/[^a-z0-9]+/gi, "-")}.png`) });
      }
    }
  } finally {
    await app.close();
  }
  const text = marks.join("\n") + "\n";
  const file = path.join(here, "expected", `${name}.txt`);
  if (out) fs.writeFileSync(path.join(out, name, "requests.txt"), text);
  if (out) fs.writeFileSync(path.join(out, name, "last.json"), JSON.stringify(app.last, null, 1));
  let same = fs.existsSync(file) && fs.readFileSync(file, "utf8") === text;
  if (update && !failed.length && !app.errors.length) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, text);
    same = true;
  }
  if (!same && fs.existsSync(file)) {
    const want = fs.readFileSync(file, "utf8").split("\n");
    const got = text.split("\n");
    const at = got.findIndex((l, i) => l !== want[i]);
    const step = got.slice(0, at + 1).reverse().find((l) => l.startsWith("#")) ?? "";
    failed.push(`cererile diferă de cele înregistrate, prima diferență la pasul „${step.slice(2)}” (rândul ${at + 1})`);
  } else if (!same) failed.push("nu există cereri înregistrate; rulează cu --update");
  for (const e of app.errors) failed.push(`eroare în pagină: ${e}`);
  return failed;
}
