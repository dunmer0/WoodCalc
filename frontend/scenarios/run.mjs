// node scenarios/run.mjs [--update] [--out <dosar>] [nume…]
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";
import { scenario } from "./harness.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const update = args.includes("--update");
const outAt = args.indexOf("--out");
const out = outAt >= 0 ? path.resolve(args[outAt + 1]) : null;
const names = args.filter((a, i) => !a.startsWith("--") && (outAt < 0 || i !== outAt + 1));
const all = fs.readdirSync(path.join(here, "cases")).filter((f) => f.endsWith(".mjs")).map((f) => f.slice(0, -4)).sort();
let bad = 0;
for (const name of names.length ? names : all) {
  const { default: steps } = await import(`./cases/${name}.mjs`);
  const t0 = Date.now();
  const failed = await scenario(name, steps, { out, update });
  console.log(`${failed.length ? "NU" : "ok"}  ${name}  (${steps.length} pași, ${((Date.now() - t0) / 1000).toFixed(0)} s)`);
  for (const f of failed) console.log(`    ${f}`);
  bad += failed.length ? 1 : 0;
}
process.exit(bad ? 1 : 0);
