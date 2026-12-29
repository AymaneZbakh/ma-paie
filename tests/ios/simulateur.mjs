// Sur le Mac de GitHub : installe l'app de test dans un simulateur d'iPhone, la relie au faux portail et vérifie
// la connexion, la mémoire du compte et l'étape supplémentaire de RAM. Usage : node simulateur.mjs "Ma Paie.app"
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { cpus, homedir } from "node:os";
import { join } from "node:path";
import { fakePortal } from "../e2e/fake-portal.js";
import { makeRoster } from "../fixtures/roster.js";

const APP = process.argv[2], ID = "ma.paie.app", OUT = "captures", PASS = `bon "mot' de\\passe`;
mkdirSync(OUT, { recursive: true });
const simctl = (args, env = {}) => execFileSync("xcrun", ["simctl", ...args], { encoding: "utf8", env: { ...process.env, ...env } });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const shot = (name) => simctl(["io", "booted", "screenshot", join(OUT, `${name}.png`)]);
async function until(fn, what, ms = 60000) {
  for (const end = Date.now() + ms; Date.now() < end; await wait(300)) if (await fn()) return;
  shot("echec"); throw new Error("Délai dépassé : " + what);
}

const models = Object.entries(JSON.parse(simctl(["list", "devices", "available", "-j"])).devices).filter(([k]) => k.includes("iOS")).sort(([a], [b]) => a.localeCompare(b, "en", { numeric: true })).at(-1)[1];
const phone = models.find((d) => /^iPhone \d+$/.test(d.name)) ?? models.find((d) => d.name.startsWith("iPhone"));
const tablet = models.find((d) => /^iPad Air 11/.test(d.name)) ?? models.find((d) => d.name.startsWith("iPad"));
function start(device) {
  console.log("Simulateur :", device.name);
  if (device.state !== "Booted") simctl(["boot", device.udid]);
  simctl(["bootstatus", device.udid]);
  simctl(["install", "booted", APP]);
}
start(phone);

const now = new Date(), web = await fakePortal(makeRoster(now.getUTCFullYear(), now.getUTCMonth() + 1)), { st } = web;
web.env.MA_PAIE_SANS_FACE_ID = "1"; // sauf à l'étape 7
const launch = (script = "") => {
  try { simctl(["terminate", "booted", ID]); } catch { /* pas ouverte */ }
  const env = { ...web.env, MA_PAIE_SCRIPT: script };
  simctl(["launch", "booted", ID], Object.fromEntries(Object.entries(env).map(([k, v]) => ["SIMCTL_CHILD_" + k, v])));
};
let data = simctl(["get_app_container", "booted", ID, "data"]).trim();
const file = (name) => join(data, "Library/Application Support", ID, name);
const when = (test, action) => `(() => { const t = setInterval(() => { if (${test}) { clearInterval(t); ${action} } }, 200); })()`;
const SIGN_IN = when(`!document.querySelector("#welcome").hidden`, `setTimeout(() => { const set = (id, v) => { document.getElementById(id).value = v; }; set("w-user", "pilote@exemple.test"); set("w-pass", ${JSON.stringify(PASS)}); document.getElementById("welcome-form").requestSubmit(); }, 6000);`);
const MENU = (item) => `tell application "System Events" to tell process "Simulator" to click menu item "${item}" of menu "Device" of menu bar 1`;
/** Tourne l'iPad par le menu du simulateur ; si le Mac le refuse, par ses réglages, au prix d'un redémarrage. */
async function rotate(way) {
  const flat = way === "Rotate Left";
  try {
    execFileSync("osascript", ["-e", 'tell application "Simulator" to activate', "-e", "delay 1", "-e", MENU(way)], { encoding: "utf8", timeout: 60000 });
    return console.log("Tourné :", way);
  } catch (e) { console.log("Rotation refusée :", String(e.stderr ?? e.message).trim()); }
  try { execFileSync("killall", ["Simulator"]); } catch { /* pas ouvert */ }
  await wait(3000);
  execFileSync("defaults", ["write", "com.apple.iphonesimulator", "DevicePreferences", "-dict-add", tablet.udid,
    `<dict><key>SimulatorWindowOrientation</key><string>${flat ? "LandscapeLeft" : "Portrait"}</string><key>SimulatorWindowRotationAngle</key><real>${flat ? 90 : 0}</real></dict>`]);
  try { simctl(["boot", tablet.udid]); } catch { /* encore allumé */ }
  simctl(["bootstatus", tablet.udid]); execFileSync("open", ["-a", "Simulator"]); await wait(8000); launch(); await wait(6000);
}
const syncedAt = () => (existsSync(file("roster.json")) ? JSON.parse(readFileSync(file("roster.json"))).portal?.synced_at ?? 0 : 0);

try {
  // 1. Premier lancement et connexion.
  launch(SIGN_IN);
  // Une image vide pèse environ 75 ko : on attend que l'accueil soit dessiné. Le moteur web démarre à froid, et
  // certains Mac de GitHub sont très lents : 11 s d'ordinaire, plus de 30 s déjà vu.
  const opened = Date.now(), drawn = () => { shot("1-connexion"); return statSync(join(OUT, "1-connexion.png")).size > 110000; };
  await until(drawn, "écran d'accueil", 150000); await wait(3500); drawn(); // une notification d'iOS peut passer devant
  console.log(`Accueil affiché en ${((Date.now() - opened) / 1000).toFixed(1)} s`);
  await until(() => syncedAt() > 0, "premier roster"); await wait(1500); shot("2-paie");
  assert.deepEqual(st.attempts, [["pilote@exemple.test", PASS]]);
  assert.ok(!readFileSync(file("compte.json"), "utf8").includes("pilote")); // rien de lisible dans le fichier

  // 2. Relancée : le compte est retrouvé dans le Trousseau, le roster arrive seul.
  let last = syncedAt(); st.sessions.clear();
  launch(when(`!document.querySelector("#app").hidden`, `setTimeout(() => maPaieTab("feries"), 2500);`));
  await until(() => syncedAt() > last, "roster à la réouverture"); assert.equal(st.attempts.length, 2);
  await until(() => st.checks.length > 0, "jours fériés à l'écran", 90000); await wait(3000); shot("3-feries"); assert.equal(st.checks.length, 1);

  // 3. RAM demande un code : sa page s'ouvre dans l'app, puis l'interface revient avec le roster.
  last = syncedAt(); st.sessions.clear(); st.mode = "code"; st.auto = 5000;
  launch(when(`!document.querySelector("#banner").hidden && !document.querySelector("#banner-action").hidden`, `document.querySelector("#banner-action").click();`));
  await until(() => st.attempts.length >= 5, "page de RAM"); await wait(1500); shot("4-code");
  await until(() => syncedAt() > last, "roster après le code"); await wait(1500); shot("5-retour");

  // 3 bis. Même étape, répétée sur un Mac chargé : iOS répond alors lentement, ce qui fermait l'app jusqu'à la 1.9.4.
  const load = cpus().flatMap(() => [0, 1]).map(() => spawn("yes", { stdio: "ignore" }));
  try {
    for (let i = 1; i <= 6; i++) {
      last = syncedAt(); st.sessions.clear(); st.auto = 1500;
      launch(when(`!document.querySelector("#banner").hidden && !document.querySelector("#banner-action").hidden`, `document.querySelector("#banner-action").click();`));
      await until(() => syncedAt() > last, `roster après le code, essai ${i} sur Mac chargé`, 120000); console.log(`Mac chargé, essai ${i} : roster reçu`);
    }
  } finally { for (const p of load) p.kill(); }
  st.auto = 5000;

  // 4. Les quatre onglets, page défilée comprise, puis le mode sombre.
  st.mode = "ok";
  launch(when(`!document.querySelector("#app").hidden`, `setTimeout(() => { document.querySelector("#scroll").scrollTop = 110; }, 2500); setTimeout(() => maPaieTab("feries"), 9000); setTimeout(() => maPaieTab("reglages"), 25000);`));
  await wait(7000); shot("6-paie"); await wait(10000); shot("7-feries"); await wait(16000); shot("8-reglages");
  simctl(["ui", "booted", "appearance", "dark"]); await wait(2500); shot("9-sombre"); simctl(["ui", "booted", "appearance", "light"]);

  // La flèche et la coche à mi-chemin, puis la coche.
  launch(when(`!document.querySelector("#app").hidden && !document.querySelector("#refresh").disabled`, `setTimeout(() => { const b = document.querySelector("#refresh"); b.click(); const t = setInterval(() => { if (!b.classList.contains("done")) return; clearInterval(t); for (const a of b.getAnimations({ subtree: true })) { a.pause(); a.currentTime = 150; } }, 5); }, 3000);`));
  await wait(12000); shot("16-fleche-coche");

  // 5. Appui sur « Planning » transmis par la barre d'iOS elle-même.
  web.env.MA_PAIE_TAP = "1"; launch(); await wait(6000); shot("10-planning");

  // 6. Hauteur de l'encoche connue après le premier affichage, comme sur un vrai iPhone : barre, verre et page suivent.
  delete web.env.MA_PAIE_TAP;
  launch(`document.documentElement.style.setProperty("--safe-top", "0px"); ` + when(`!document.querySelector("#app").hidden`, `setTimeout(() => document.documentElement.style.removeProperty("--safe-top"), 1500);`));
  await wait(6000); shot("11-encoche");

  // 7. Montants laissés visibles : Face ID est demandé à l'ouverture, puis le simulateur répond « visage reconnu ». Ensuite, l'œil masque.
  simctl(["spawn", "booted", "notifyutil", "-s", "com.apple.BiometricKit.enrollmentChanged", "1"]);
  simctl(["spawn", "booted", "notifyutil", "-p", "com.apple.BiometricKit.enrollmentChanged"]);
  delete web.env.MA_PAIE_SANS_FACE_ID; launch(); await wait(7000); shot("12-face-id-ouverture"); // demandé tout seul
  simctl(["spawn", "booted", "notifyutil", "-p", "com.apple.BiometricKit_Sim.pearl.match"]); await wait(4000); shot("13-face-id-reconnu");
  web.env.MA_PAIE_SANS_FACE_ID = "1"; launch(when(`!document.querySelector("#app").hidden`, `setTimeout(() => document.querySelector("#eye").click(), 2500);`)); await wait(6000); shot("15-masque");
  assert.equal(JSON.parse(readFileSync(file("reglages.json"))).hidden, true);

  // 8. Montants à mi-chemin des points : l'animation est arrêtée en route pour la photo.
  const settings = JSON.parse(readFileSync(file("reglages.json"))); try { simctl(["terminate", "booted", ID]); } catch { /* fermée */ }
  writeFileSync(file("reglages.json"), JSON.stringify({ ...settings, hidden: false }));
  launch(when(`!document.querySelector("#app").hidden`, `setTimeout(() => { const real = setTimeout; window.setTimeout = (f, ms) => real(f, ms > 200 && ms < 1500 ? 60000 : ms); document.querySelector("#eye").click(); for (const a of document.getAnimations()) { a.pause(); a.currentTime = 260; } }, 2500);`));
  await wait(10000); shot("14-vers-points");

  // 9. iPad : ouvert en portrait puis tourné, ouvert en paysage, et chaque onglet.
  simctl(["shutdown", phone.udid]); start(tablet); data = simctl(["get_app_container", "booted", ID, "data"]).trim();
  execFileSync("open", ["-a", "Simulator"]); st.sessions.clear();
  launch(SIGN_IN); await until(() => syncedAt() > 0, "roster sur iPad", 150000); await wait(2500); shot("20-ipad-portrait");
  await rotate("Rotate Left"); await wait(4000); shot("21-ipad-tourne");
  launch(); await wait(8000); shot("22-ipad-paysage");
  launch(when(`!document.querySelector("#app").hidden`, `setTimeout(() => maPaieTab("feries"), 1500); setTimeout(() => maPaieTab("reglages"), 10500);`));
  await wait(9000); shot("23-ipad-feries"); await wait(8000); shot("24-ipad-reglages");
  console.log("Simulateur : tout est bon.");
} catch (e) {
  console.log("Demandes reçues :", st.attempts.map(([u]) => u), "roster :", st.hits, "agenda :", st.checks.length);
  try { console.log(simctl(["spawn", "booted", "log", "show", "--last", "3m", "--style", "compact", "--predicate", 'process == "Ma Paie" OR process BEGINSWITH "com.apple.WebKit"']).split("\n").filter((l) => /error|fault|panic|denied|keychain|SecItem/i.test(l)).slice(-60).join("\n")); } catch { /* journal indisponible */ }
  try {
    await wait(5000); const dir = join(homedir(), "Library/Logs/DiagnosticReports"), all = readdirSync(dir).filter((f) => /^Ma Paie|^ma-paie/i.test(f));
    console.log("Rapports de plantage :", all.length);
    for (const f of all.slice(-1)) writeFileSync(join(OUT, "plantage.txt"), readFileSync(join(dir, f)));
  } catch (x) { console.log("Rapports illisibles :", x.message); }
  throw e;
} finally { web.close(); }
