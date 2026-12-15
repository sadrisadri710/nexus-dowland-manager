// Uzantıyı dist/ klasörüne derler. Chrome'da "Paketlenmemiş öğe yükle" ile dist/ seçilir.
import { build } from "esbuild";
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";

const brand = JSON.parse(readFileSync("../config/brand.json", "utf8"));
rmSync("dist", { recursive: true, force: true });
mkdirSync("dist", { recursive: true });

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
  outdir: "dist",
  define: { __HOST_NAME__: JSON.stringify(brand.nativeHostName), __PRODUCT__: JSON.stringify(brand.productName) },
  minify: process.argv.includes("--minify"),
});

const manifest = JSON.parse(readFileSync("manifest.json", "utf8"));
manifest.name = brand.productName;
writeFileSync("dist/manifest.json", JSON.stringify(manifest, null, 2));
cpSync("static", "dist", { recursive: true });
cpSync("icons", "dist/icons", { recursive: true });
console.log("dist/ hazır");
