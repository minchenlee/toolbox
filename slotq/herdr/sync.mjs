// Copies shared/*.js into each mod folder: a Herdr mod is one self-contained folder.
// `--check` fails when a copy differs instead of writing it.
import { readdirSync, readFileSync, writeFileSync } from "node:fs";

const here = new URL(".", import.meta.url);
const files = readdirSync(new URL("shared/", here)).filter((f) => f.endsWith(".js"));
const check = process.argv.includes("--check");
let stale = 0;
for (const mod of ["slotq", "slotq-bar"]) {
  for (const f of files) {
    const src = readFileSync(new URL(`shared/${f}`, here), "utf8");
    const dst = new URL(`mods/${mod}/${f}`, here);
    let cur = null;
    try {
      cur = readFileSync(dst, "utf8");
    } catch {}
    if (cur === src) continue;
    if (check) {
      console.error(`mods/${mod}/${f} differs from shared/${f}: run npm run sync`);
      stale++;
    } else writeFileSync(dst, src);
  }
}
process.exit(stale ? 1 : 0);
