// Uzantıyı dist/ klasörüne derler. Chrome'da "Paketlenmemiş öğe yükle" ile dist/ seçilir.
// `--store`: Chrome Web Mağazası paketi (dist-store/ + nexus-extension-store.zip). Mağaza kendi
// anahtarını kullandığı için manifestteki "key" çıkarılır ve kod küçültülür.
import { build } from "esbuild";
import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";

const store = process.argv.includes("--store");
const out = store ? "dist-store" : "dist";

const brand = JSON.parse(readFileSync("../config/brand.json", "utf8"));
// Her derlemenin benzersiz kimliği: tarayıcı eski arka plan betiğini çalıştırmaya devam ederse
// (paketlenmemiş eklentinin dosyaları değişince) eklenti bunu fark edip kendini yeniler.
const buildId = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
// Sürüm her derlemede artar (CI'da iş numarası, yerelde dakika sayacı).
const patch = Number(process.env.GITHUB_RUN_NUMBER) || Math.floor(Date.now() / 60000) % 60000;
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
  define: { __HOST_NAME__: JSON.stringify(brand.nativeHostName), __PRODUCT__: JSON.stringify(brand.productName), __BUILD_ID__: JSON.stringify(buildId) },
  minify: store || process.argv.includes("--minify"),
});

const manifest = JSON.parse(readFileSync("manifest.json", "utf8"));
manifest.name = brand.productName;
const [maj, min] = String(manifest.version).split(".");
manifest.version = `${maj}.${min}.${patch}`;
if (store) delete manifest.key;
writeFileSync(`${out}/manifest.json`, JSON.stringify(manifest, null, 2));
cpSync("static", out, { recursive: true });
writeFileSync(`${out}/build.json`, JSON.stringify({ id: buildId }));
cpSync("icons", `${out}/icons`, { recursive: true });
if (store) {
  rmSync("nexus-extension-store.zip", { force: true });
  execFileSync("zip", ["-qr", "../nexus-extension-store.zip", "."], { cwd: out });
  console.log("dist-store/ ve nexus-extension-store.zip hazır");
} else {
  console.log(`${out}/ hazır`);
}
