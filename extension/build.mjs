// Uzantıyı dist/ klasörüne derler. Chrome'da "Paketlenmemiş öğe yükle" ile dist/ seçilir.
// `--store`: Chrome Web Mağazası paketi (dist-store/ + nexus-extension-store.zip). Mağaza kendi
// anahtarını kullandığı için manifestteki "key" çıkarılır ve kod küçültülür.
import { build } from "esbuild";
import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";

const store = process.argv.includes("--store");
const out = store ? "dist-store" : "dist";

const brand = JSON.parse(readFileSync("../config/brand.json", "utf8"));
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

await build({
  entryPoints: {
    background: "src/background.ts",
    content: "src/content.ts",
    popup: "src/popup.ts",
    options: "src/options.ts",
    confirm: "src/confirm.ts",
  },
  bundle: true,
  format: "esm",
  target: "chrome116",
  outdir: out,
  define: { __HOST_NAME__: JSON.stringify(brand.nativeHostName), __PRODUCT__: JSON.stringify(brand.productName) },
  minify: store || process.argv.includes("--minify"),
});

const manifest = JSON.parse(readFileSync("manifest.json", "utf8"));
manifest.name = brand.productName;
if (store) delete manifest.key;
writeFileSync(`${out}/manifest.json`, JSON.stringify(manifest, null, 2));
cpSync("static", out, { recursive: true });
cpSync("icons", `${out}/icons`, { recursive: true });
if (store) {
  rmSync("nexus-extension-store.zip", { force: true });
  execFileSync("zip", ["-qr", "../nexus-extension-store.zip", "."], { cwd: out });
  console.log("dist-store/ ve nexus-extension-store.zip hazır");
} else {
  console.log(`${out}/ hazır`);
}
