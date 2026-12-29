// Interface : affiche ce que calcule le code Rust et lui transmet les actions. Aucun calcul de paie ici.
import { planDays, hhmm } from "./plan.js";
import { readPdf } from "./pdf.js";
import { glass } from "./glass.js";
import { openCalendar } from "./calendar.js";
import { phone, followNotch, listMenus } from "./phone.js";
import { DOTS, veil, refuse } from "./voile.js";
if (phone) listMenus(); else import("./menu.js"); // l'iPhone a déjà son menu Couper / Copier / Coller

const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const fmt = new Intl.NumberFormat("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const money = (n) => fmt.format(n);
let locked = false; // iPhone : montants affichés d'habitude, mais Face ID pas encore passé
const masked = () => view.settings.hidden || locked;
const amount = (n) => (masked() ? DOTS : money(n));
const STALE = 60 * 60 * 1000;

let view, current = null, manual = false, signin = false, busy = false, lastTry = 0;
let session = 0; // change à chaque connexion ou déconnexion

/* ---------- État ---------- */

function adopt(next) {
  view = next;
  if (!view.months.some((m) => m.key === current)) current = (view.months.find((m) => m.key === view.today) ?? view.months.at(-1)).key;
  const { theme } = view.settings;
  if (theme === "auto") delete document.documentElement.dataset.theme; else document.documentElement.dataset.theme = theme;
}
const month = () => view.months.find((m) => m.key === current);
const hasRoster = () => view.months.some((m) => m.source);

// Les réponses peuvent se croiser pendant la frappe : seule la dernière compte.
let edits = 0;
async function save(patch, after) {
  const mine = ++edits;
  view.settings = { ...view.settings, ...patch };
  const next = await invoke("save_settings", { settings: view.settings });
  if (mine !== edits) return;
  adopt(next);
  after();
}

/* ---------- Affichage ---------- */

/** N'écrit que ce qui a changé : un réglage ne redessine pas toute la page. */
const drawn = {};
const draw = (id, html) => { if (drawn[id] !== html) $(id).innerHTML = drawn[id] = html; };

function render() {
  const welcome = signin || (!view.account && !hasRoster() && !manual);
  $("welcome").hidden = !welcome;
  $("app").hidden = welcome;
  $("months").hidden = welcome;
  $("refresh").hidden = welcome;
  $("when").hidden = welcome;
  $("manual").textContent = hasRoster() ? "Retour à ma paie" : "Calculer à la main";
  if (!welcome) { renderMonths(); renderCounters(); renderPay(); renderPlan(); }
  renderWhen();
  if (phone) syncTabs(welcome ? null : tab);
}

let shownMonths = "";
function renderMonths() {
  const options = view.months.map((m) => `<option value="${m.key}">${esc(m.label)}</option>`).join("");
  if (options !== shownMonths) $("month").innerHTML = shownMonths = options; // sans refermer un menu ouvert
  $("month").value = current;
  const i = view.months.findIndex((m) => m.key === current);
  $("prev").disabled = i <= 0;
  $("next").disabled = i >= view.months.length - 1;
}

const COUNTS = { block: "blockMin", repas: "repas", jf: "jf", conge: "conge" };
const show = (name, v) => (name === "block" ? hhmm(v) : String(v));

/** `keep` : champ en cours de frappe, à ne pas réécrire. */
function renderCounters(keep) {
  const m = month();
  for (const [name, field] of Object.entries(COUNTS)) {
    if (keep !== name) $("c-" + name).value = show(name, m.value[field]);
    $("n-" + name).textContent = m.source && m.value[field] !== m.auto[field] ? `roster : ${show(name, m.auto[field])}` : "";
  }
  $("reset-month").hidden = !m.source || Object.values(COUNTS).every((f) => m.value[f] === m.auto[f]);
  if (!keep) { $("block-error").hidden = true; $("c-block").removeAttribute("aria-invalid"); }
}

let shownNet = 0, goal = null, frame = 0, settle = 0;
function animateNet(target) {
  if (masked()) {
    cancelAnimationFrame(frame); clearTimeout(settle);
    goal = shownNet = null;
    if (!$("net-int").firstElementChild) $("net-int").innerHTML = DOTS; $("net-dec").textContent = " MAD";
    return;
  }
  if (target === goal) return; // déjà affiché, ou animation en cours vers ce montant
  goal = target;
  cancelAnimationFrame(frame);
  clearTimeout(settle);
  const from = shownNet ?? target, t0 = performance.now();
  const paint = (n) => {
    shownNet = n;
    const [int, dec] = money(n).split(",");
    $("net-int").textContent = int;
    $("net-dec").textContent = `,${dec} MAD`;
  };
  // Rien à animer si le net n'est pas à l'écran, ou s'il ressort des points (voile.js).
  if (from === target || (phone && tab !== "paie") || matchMedia("(prefers-reduced-motion: reduce)").matches || document.hidden) return paint(target);
  const tick = (now) => {
    const p = Math.min(Math.max((now - t0) / 420, 0), 1);
    paint(p === 1 ? target : from + (target - from) * (1 - (1 - p) ** 3));
    if (p < 1) frame = requestAnimationFrame(tick);
  };
  frame = requestAnimationFrame(tick);
  // Fenêtre masquée : l'animation est suspendue, mais le montant final doit être juste quand même.
  settle = setTimeout(() => { cancelAnimationFrame(frame); paint(target); }, 480);
}

function renderPay() {
  const m = month(), r = m.pay, c = m.value;
  $("eye").setAttribute("aria-pressed", masked());
  $("eye").setAttribute("aria-label", masked() ? "Afficher les montants" : "Masquer les montants");
  $("net").classList.toggle("masked", masked());
  $("net-label").textContent = `Net à percevoir, ${m.label.toLowerCase()}`;
  animateNet(r.net);

  const share = (n) => (r.brut > 0 ? (Math.max(n, 0) / r.brut) * 100 : 0);
  const parts = [["net", "Net", r.net], ["ir", "Impôt (IR)", r.ir], ["cot", "Cotisations", r.cotisations]];
  // Masquée, la barre ne dit plus rien des proportions.
  draw("bar", masked() ? '<i class="veiled"></i>' : parts.map(([k, name, n]) => `<i class="${k}" style="flex-grow:${share(n).toFixed(3)}" title="${name} : ${money(n)} MAD"></i>`).join(""));
  $("bar").setAttribute("aria-label", masked() ? "Répartition masquée" : "Répartition du brut : " + parts.map(([, name, n]) => `${name} ${share(n).toFixed(0)} %`).join(", "));
  draw("legend", [["brut", "Brut", r.brut], ...parts.slice(1)].map(([k, name, n]) =>
    `<div><dt class="${k}">${name}</dt><dd><span>${amount(n)}${k === "brut" || masked() ? "" : `<small>${share(n).toFixed(1).replace(".", ",")} %</small>`}</span></dd></div>`).join(""));

  const over = Math.max(c.blockMin - 2400, 0);
  const line = (label, n, note = "", cls = "") => `<tr class="${cls}"><th scope="row">${label}${note && `<small>${note}</small>`}</th><td><span>${amount(n)}</span></td></tr>`;
  const opt = (label, n, note) => (n ? line(label, n, note) : "");
  draw("slip",
    `<tbody>${line("Salaire de base", r.base)}${opt("Ancienneté", r.anciennete)}` +
    line("Prime de vol", r.primeVol, over ? `${hhmm(over)} au-delà de 40 h` : "à partir de 40 h de block") +
    opt("Jours fériés travaillés", r.baseJF, `${c.jf} j`) + opt("Prime de congé", r.primeConge, `${c.conge} j`) +
    opt("Prime spéciale", r.primeSpeciale) + opt("Frais de représentation", r.frais) +
    opt("Paniers repas", r.repas, `${c.repas} × ${m.longHaul ? 600 : 400}`) + line("Brut", r.brut, "", "sum") + "</tbody>" +
    `<tbody>${line("CNSS", -r.cnss)}${line("AMO", -r.amo)}${line("CIMR", -r.cimr)}${line("Assurances", -r.assurances)}${line("IR", -r.ir)}` +
    line("Retenues", -r.retenues, "", "sum") + "</tbody>" +
    `<tbody>${r.repas ? line("Net sans paniers repas", r.net - r.repas) : ""}${line("Net à percevoir", r.net, "", "total")}</tbody>`);
  $("edit-profile").textContent = `${m.role}, ${m.longHaul ? "long" : "moyen"}-courrier`;
  $("edit-profile").title = "Modifier le profil et la rémunération";
}

function renderPlan() {
  const m = month(), days = planDays(m.activities);
  $("plan").hidden = !days.length;
  $("plan-empty").hidden = Boolean(days.length);
  $("plan-empty").textContent = busy ? "Récupération de votre roster…"
    : view.account ? "Aucun roster pour l'instant. Cliquez sur Actualiser, ou importez un fichier."
    : "Importez un roster, ou saisissez vos heures à gauche.";
  const today = new Date().toISOString().slice(0, 10);
  draw("plan", days.map((d) => `<li class="day${d.from <= today && today <= d.to ? " today" : ""}"><span class="date">${esc(d.label)}</span><ul>${d.items.map((i) =>
    `<li class="item ${i.kind}"><span class="kind" title="${i.kindName}"></span><span class="what"><b>${i.route ? i.route.map(esc).join('<i aria-label="vers">→</i>') : esc(i.title)}</b><small>${esc([i.route ? i.title : "", i.note].filter(Boolean).join(", "))}</small></span>` +
    `<span class="hours">${i.allDay ? "" : `${i.start}${i.end ? ` à ${i.end}` : ""}`}</span><span class="credit">${esc(i.credit)}${i.holiday ? "<small>férié</small>" : ""}</span></li>`).join("")}</ul></li>`).join(""));

  // Le portail peut ne donner qu'une partie du mois : mieux vaut le dire que d'afficher un net trop bas.
  const first = days[0] && Number(days[0].from.slice(8));
  const partial = m.source === "portal" && view.months[0].key === m.key && first > 3;
  $("partial").hidden = !partial;
  if (partial) $("partial").textContent = `Le roster reçu commence le ${first}. S'il manque des jours avant, importez le PDF du mois.`;
}

/** Masquer est immédiat ; réafficher demande Face ID. */
const toggleEye = () => (masked() ? reveal() : veil(true, () => { save({ hidden: true }, render); renderPay(); }));

let asking = false, left = false; // `left` : l'app a été quittée pendant la demande, qu'iOS a donc annulée
async function reveal() {
  if (asking) return;
  asking = $("eye").disabled = true; left = false;
  const ok = await invoke("unlock").catch(() => false);
  asking = $("eye").disabled = false;
  if (left) { if (locked && !document.hidden) reveal(); return; }
  if (!ok) return refuse();
  const show = () => { locked = false; if (view.settings.hidden) save({ hidden: false }, render); renderPay(); };
  if (tab === "paie") veil(false, show); else show();
}

/** Montants laissés visibles : Face ID est demandé à l'ouverture, et à chaque retour dans l'app. */
function lock() { left = true; locked = !view.settings.hidden && !$("app").hidden; if (locked) renderPay(); }
const unlockOnReturn = () => { if (locked && !document.hidden) reveal(); };

const rel = new Intl.RelativeTimeFormat("fr", { numeric: "auto" });
function ago(at) {
  const min = Math.round((Date.now() - at) / 60000);
  return min < 1 ? "à l'instant" : min < 60 ? rel.format(-min, "minute") : min < 1440 ? rel.format(-Math.round(min / 60), "hour") : rel.format(-Math.round(min / 1440), "day");
}

// iPhone : une coche remplace un instant la flèche quand l'actualisation a abouti. Un échec s'explique dans le bandeau.
let doneTimer = 0;
/** La flèche ralentit et termine son tour, au lieu de s'arrêter net là où elle en est. */
function endTurn() {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const turn = $("refresh").querySelector(".turn"), { a, b } = new DOMMatrix(getComputedStyle(turn).transform);
  const from = (Math.atan2(b, a) * 180 / Math.PI + 360) % 360, to = from < 315 ? 360 : 720;
  turn.animate([{ transform: `rotate(${from}deg)` }, { transform: `rotate(${to}deg)` }], { duration: (to - from) * 4.2, easing: "cubic-bezier(.33, .5, .6, 1)" }); // part à la vitesse du tour en cours
}
function showDone(done) {
  clearTimeout(doneTimer);
  $("refresh").classList.toggle("done", done && phone);
  if (done) doneTimer = setTimeout(showDone, 2000, false);
}

function renderWhen() {
  const at = view.syncedAt;
  if (phone && !busy && $("refresh").classList.contains("busy")) endTurn();
  $("refresh").classList.toggle("busy", busy);
  $("refresh").disabled = busy;
  $("refresh").querySelector("span").textContent = busy ? "Actualisation" : "Actualiser";
  if (!at) { $("when").textContent = ""; return; }
  $("when").textContent = "Roster reçu " + ago(at);
  $("when").title = new Date(at).toLocaleString("fr-FR");
}

/* ---------- Messages ---------- */

let bannerAction = null;
function banner(text, label, action) {
  $("banner").hidden = !text;
  $("banner-text").textContent = text ?? "";
  $("banner-action").hidden = !label;
  $("banner-action").textContent = label ?? "";
  bannerAction = action ?? null;
}

const retry = () => sync(true);
const PROBLEMS = {
  "no-credentials": ["Connectez-vous pour recevoir votre roster.", "Se connecter", signIn],
  "bad-credentials": ["Royal Air Maroc a refusé votre identifiant ou votre mot de passe. L'app ne réessaiera pas avant que vous les corrigiez.", "Corriger", signIn],
  "needs-user": ["Royal Air Maroc demande une étape de plus pour vous connecter.", "Continuer la connexion", retry],
  offline: ["Portail injoignable. Vérifiez votre connexion internet.", "Réessayer", retry],
  unavailable: ["Le portail est en panne pour l'instant.", "Réessayer", retry],
  timeout: ["Le portail n'a pas répondu à temps.", "Réessayer", retry],
  "bad-data": ["Le portail a répondu, mais sans roster lisible.", "Réessayer", retry],
  empty: ["Le portail n'a renvoyé aucune activité.", "Réessayer", retry],
  cancelled: ["Connexion interrompue avant la réception du roster.", "Réessayer", retry]
};

function report(reason, detail) {
  const [text, label, action] = PROBLEMS[reason] ?? ["La synchronisation a échoué.", "Réessayer", retry];
  const kept = hasRoster() && !["no-credentials", "bad-credentials", "needs-user"].includes(reason) ? " Votre dernier roster reste affiché." : "";
  banner(text + (detail ? ` Message de RAM : « ${detail} »` : "") + kept, label, action);
}

/* ---------- Synchronisation et import ---------- */

/** `interactive` : demandée par un appui. `keep` : garder tout de même les corrections (nouvelle connexion). */
async function sync(interactive, keep = !interactive) {
  if (busy) return;
  if (!view.account) return report("no-credentials");
  if (view.account.rejected) return report("bad-credentials");
  const mine = session;
  busy = true; lastTry = Date.now();
  showDone(false); banner(); render();
  const result = await invoke("sync", { interactive }).catch(() => null);
  busy = false;
  if (result) adopt(result.view);
  render();
  if (mine !== session) return view.account ? sync(true, true) : undefined;
  if (!result?.ok) return report(result?.reason, result?.detail);
  if (!keep) resetEntries();
  if (interactive) showDone(true);
  if (result.newCrew) banner("Nouveau compte : l'ancienneté et les corrections du précédent ont été effacées. Vérifiez votre profil.", "Réglages", () => openSettings());
}

/** Après un appui sur Actualiser, les mois venus du portail reprennent les valeurs du roster. */
function resetEntries() {
  const all = Object.entries(view.settings.months), kept = all.filter(([key]) => view.months.find((m) => m.key === key)?.source !== "portal");
  if (kept.length < all.length) save({ months: Object.fromEntries(kept) }, render);
}

async function importFile(file) {
  if (!file) return;
  let result = null;
  try {
    if (/\.pdf$/i.test(file.name)) result = await invoke("import_pdf", { words: await readPdf(file) });
    else if (/\.json$/i.test(file.name)) result = await invoke("import_json", { content: await file.text() });
    else return banner("Choisissez un fichier PDF ou JSON.");
  } catch { /* fichier illisible : message ci-dessous */ }
  if (!result?.ok) return banner("Ce fichier ne contient pas de roster lisible. Vos données n'ont pas changé.");
  signin = false;
  if (result.month) current = result.month;
  adopt(result.view);
  banner(); render();
}

/* ---------- Réglages ---------- */

const PANELS = { settings: "open-settings", feries: "open-feries" }; // panneau -> bouton qui l'ouvre
const closePanels = () => { for (const id in PANELS) $(id).close(); };
function openPanel(id) {
  if ($(id).open) return;
  closePanels();
  // La barre reste au-dessus du panneau : la fenêtre se déplace et se ferme toujours, le reste est figé.
  $("scrim").hidden = false;
  $("scroll").inert = true;
  $(id).show();
  $(id).focus(); // le panneau lui-même, sinon la croix s'affiche encadrée
}
for (const [id, opener] of Object.entries(PANELS)) $(id).addEventListener("close", () => {
  if (Object.keys(PANELS).some((p) => $(p).open)) return; // l'autre panneau a pris la place
  $("scrim").hidden = true; $("scroll").inert = false;
  if (PANEL_OF[tab]) return showTab("paie");
  if (!signin) $(opener).focus();
});
/** Menu déroulant, calendrier ou menu du clic droit ouvert. Safari ne connaît pas toujours `select:open`. */
const popupOpen = () => { try { return document.querySelector("select:open, :popover-open"); } catch { return document.querySelector(":popover-open"); } };
// Échap ferme d'abord le menu ou le calendrier ouvert, puis le panneau.
addEventListener("keydown", (e) => { if (e.key === "Escape" && !popupOpen()) closePanels(); }, true);
const openSettings = () => { if (phone) return showTab("reglages"); renderSettings(); openPanel("settings"); };

/* ---------- Onglets de l'iPhone ---------- */

// La barre du bas est celle d'iOS (tabs.rs) : elle appelle `maPaieTab`, et l'interface lui dit quoi montrer.
const PANEL_OF = { feries: "feries", reglages: "settings" }; // onglet -> panneau, affiché en page entière
const scrolled = {};
let tab = "paie", sentTabs = "";
if (phone) { document.documentElement.dataset.tab = tab; window.maPaieTab = showTab; }

function showTab(name) {
  if (name === tab) return ($(PANEL_OF[tab]) ?? $("scroll")).scrollTo({ top: 0, behavior: "smooth" });
  scrolled[tab] = $("scroll").scrollTop;
  document.documentElement.dataset.tab = tab = name;
  if (name === "reglages") { renderSettings(); openPanel("settings"); }
  else if (name === "feries") openFeries();
  else { closePanels(); $("scroll").scrollTop = scrolled[name] ?? 0; }
  syncTabs(name);
}

function syncTabs(selected) {
  const args = { selected, theme: view.settings.theme }, now = JSON.stringify(args);
  if (now !== sentTabs) { sentTabs = now; invoke("tabs", args).catch(() => {}); }
}

/** `keep` : identifiant du champ en cours de frappe, à ne pas réécrire. */
function renderSettings(keep) {
  const m = month(), s = view.settings;
  const check = (name, value) => { const menu = document.querySelector(`select[data-seg=${name}]`); if (menu) menu.value = String(value ?? "auto"); for (const el of document.querySelectorAll(`input[name=${name}]`)) el.checked = el.value === String(value ?? "auto"); };
  check("role", s.role); check("longHaul", s.longHaul); check("theme", s.theme);
  $("s-anc").value = s.anc;
  $("s-poste").value = s.poste[m.role];
  $("l-poste").textContent = `Ancienneté au poste ${m.role}`;
  const put = (id, value, usual) => { if (id !== keep) $(id).value = value ?? ""; $(id).placeholder = usual; };
  put("s-rate", s.rate[m.role], m.usualRate);
  put("s-special", s.special[m.role], m.usualSpecial);
  put("s-frais", s.frais, view.usualFrais);
  $("who").textContent = view.account?.username ?? "Non connecté";
  $("session").textContent = view.account ? "Se déconnecter" : "Se connecter";
  $("session-hint").hidden = !view.account;
}

const renderAll = (keep) => { renderSettings(keep); render(); };

/* ---------- Jours fériés ---------- */

const dayName = new Intl.DateTimeFormat("fr-FR", { weekday: "short", day: "numeric", month: "long", timeZone: "UTC" });
const nice = (date) => dayName.format(new Date(`${date}T00:00Z`));
const STATES = { sure: "", expected: "date prévue", own: "corrigée par vous" };
let year = null, checking = false, checked = ""; // `checked` : résultat de la dernière vérification

function renderFeries() {
  const years = [...new Set(view.holidays.map((h) => h.year))];
  if (!years.includes(year)) year = years.find((y) => current.startsWith(y)) ?? Number(view.today.slice(0, 4));
  $("fer-years").innerHTML = years.map((y) => `<label><input type="radio" name="fer-year" value="${y}"${y === year ? " checked" : ""}>${y}</label>`).join("");
  $("fer-list").innerHTML = view.holidays.filter((h) => h.year === year).map((h) =>
    `<li><span class="date">${nice(h.date)}</span><span>${esc(h.name)}${STATES[h.state] && `<small>${STATES[h.state]}</small>`}</span>` +
    (h.state === "own" ? `<button type="button" class="link" data-restore="${h.key}">Rétablir</button>` : "") +
    (h.key ? `<input type="hidden" data-holiday="${h.key}" value="${h.date}"><button type="button" class="icon" data-pick aria-label="Corriger la date : ${esc(h.name)}" title="Corriger la date"><svg viewBox="0 0 20 20"><path d="M4 16l.8-3.4L13 4.4a1.8 1.8 0 0 1 2.6 2.6L7.4 15.2z"/></svg></button>` : "") + "</li>").join("");
  const diffs = view.differences.filter((d) => d.year === year);
  $("fer-diff").hidden = !diffs.length;
  $("fer-diffs").innerHTML = diffs.map((d) => `<li><b>${nice(d.date)}</b> ${esc(d.name)} : ${d.counted ? "compté par l'app, absent de l'agenda." : "dans l'agenda, pas compté par l'app."}</li>`).join("");
  renderCheck();
}

function renderCheck() {
  $("fer-check").disabled = checking;
  const n = view.differences.filter((d) => d.year === year).length;
  $("fer-status").textContent = checking ? "Vérification en ligne…" : (checked || (view.checkedAt ? `Vérifié en ligne ${ago(view.checkedAt)}.` : "Dates enregistrées dans l'app.")) +
    (n ? ` ${n} ${n > 1 ? "différences" : "différence"} en ${year}, en bas de la liste.` : "");
}

const CHECK_PROBLEMS = { offline: "Pas de connexion internet.", timeout: "L'agenda en ligne n'a pas répondu à temps." };
async function checkFeries() {
  if (checking) return;
  checking = true; renderCheck();
  const before = new Map(view.holidays.map((h) => [h.key, h]));
  const result = await invoke("check_holidays").catch(() => null);
  checking = false;
  if (result) adopt(result.view);
  if (result?.ok) {
    const moved = view.holidays.filter((h) => h.key && before.has(h.key) && before.get(h.key).date !== h.date);
    checked = "Vérifié en ligne à l'instant. " + (moved.length ? `Nouvelles dates : ${moved.map((h) => `${h.name}, ${nice(h.date)} ${h.year}`).join(" ; ")}.` : "Aucune date n'a changé.");
  } else checked = `${CHECK_PROBLEMS[result?.reason] ?? "L'agenda en ligne n'est pas lisible pour l'instant."} Les dates ci-dessous sont celles déjà enregistrées.`;
  renderFeries(); render();
}

function openFeries() {
  year = null; checked = "";
  renderFeries(); openPanel("feries");
  checkFeries();
}

function correct(key, date) {
  const { [key]: _, ...rest } = view.settings.holidays;
  checked = "";
  save({ holidays: date ? { ...rest, [key]: date } : rest }, () => {
    renderFeries(); render();
    $("fer-list").querySelector(`[data-holiday="${key}"] + button`)?.focus();
  });
}

/* ---------- Compte ---------- */

function signIn() {
  signin = true;
  if (phone) showTab("paie");
  closePanels();
  $("scrim").hidden = true; $("scroll").inert = false;
  banner(); render();
  $("w-user").value = view.account?.username ?? "";
  $("w-pass").value = "";
  $("scroll").scrollTop = 0;
  $(view.account ? "w-pass" : "w-user").focus();
}

async function saveAccount(username, password) {
  try { adopt(await invoke("save_account", { username, password })); }
  catch { return banner(`${phone ? "L'iPhone n'a pas pu protéger" : "Windows n'a pas pu chiffrer"} vos identifiants. Ils n'ont pas été enregistrés.`); }
  session++; signin = false;
  banner(); render();
  $("scroll").scrollTop = 0; // la page d'accueil a pu défiler sur un petit écran
  sync(true, true);
}

async function signOut() {
  try { adopt(await invoke("forget_account")); }
  catch { $("settings").close(); return banner("Vos identifiants n'ont pas pu être effacés. Réessayez."); }
  session++;
  signIn();
}

/* ---------- Événements ---------- */

const on = (id, type, fn) => $(id).addEventListener(type, fn);
const go = (step) => { const m = view.months[view.months.findIndex((x) => x.key === current) + step]; if (m) { current = m.key; render(); } };

on("month", "change", (e) => { current = e.target.value; render(); });
on("prev", "click", () => go(-1));
on("next", "click", () => go(1));
on("refresh", "click", () => sync(true));
addEventListener("keydown", (e) => { if (e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r")) { e.preventDefault(); if (!$("refresh").hidden && !$("refresh").disabled) sync(true); } });
on("open-settings", "click", () => ($("settings").open ? $("settings").close() : openSettings()));
on("edit-profile", "click", () => openSettings());
on("close-settings", "click", () => $("settings").close());
on("scrim", "click", closePanels);
on("open-feries", "click", () => ($("feries").open ? $("feries").close() : openFeries()));
on("close-feries", "click", () => $("feries").close());
on("fer-check", "click", checkFeries);
on("fer-years", "change", (e) => { year = Number(e.target.value); renderFeries(); $("fer-years").querySelector(":checked").focus(); });
on("banner-close", "click", () => banner());
on("banner-action", "click", () => { const run = bannerAction; banner(); run?.(); });
on("manual", "click", () => { manual = true; signin = false; render(); });
on("welcome-form", "submit", (e) => { e.preventDefault(); const p = $("w-pass").value; $("w-pass").value = ""; saveAccount($("w-user").value, p); });
on("session", "click", () => (view.account ? signOut() : signIn()));

for (const el of document.querySelectorAll("[data-import]")) el.addEventListener("click", () => $("file").click());
on("file", "change", async (e) => { const f = e.target.files[0]; await importFile(f); e.target.value = ""; });
addEventListener("dragover", (e) => e.preventDefault());
addEventListener("drop", (e) => { e.preventDefault(); importFile(e.dataTransfer.files[0]); });

const readBlock = (t) => { const m = /^(\d{1,3}):([0-5]\d)$/.exec(t); return m ? Number(m[1]) * 60 + Number(m[2]) : null; };
on("counters", "input", (e) => {
  const name = e.target.dataset.count;
  // Le clavier à chiffres de l'iPhone n'a pas de « : » ; on le place pendant la frappe.
  if (phone && name === "block") e.target.value = e.target.value.replace(/\D/g, "").replace(/(\d{2})$/, (m, d, at) => (at ? ":" : "") + d);
  const raw = e.target.value.trim();
  const value = name === "block" ? readBlock(raw) : /^\d{1,3}$/.test(raw) ? Number(raw) : null;
  const wrong = value === null && raw !== "";
  if (name === "block") { $("block-error").hidden = !wrong; e.target.toggleAttribute("aria-invalid", wrong); }
  if (wrong) return;
  const own = { ...view.settings.months[current], [name]: value === month().auto[COUNTS[name]] ? null : value };
  save({ months: { ...view.settings.months, [current]: own } }, () => { renderCounters(name); renderPay(); });
});
on("counters", "focusout", () => renderCounters());
on("reset-month", "click", () => { const { [current]: _, ...months } = view.settings.months; save({ months }, () => { renderCounters(); renderPay(); }); });

for (const seg of document.querySelectorAll("[data-seg]")) seg.addEventListener("change", (e) => {
  const name = seg.dataset.seg, v = e.target.value;
  save({ [name]: name === "theme" ? v : v === "auto" ? null : name === "longHaul" ? v === "true" : v }, () => renderAll());
});
on("s-anc", "change", (e) => save({ anc: Number(e.target.value) }, () => renderAll()));
on("s-poste", "change", (e) => save({ poste: { ...view.settings.poste, [month().role]: Number(e.target.value) } }, () => renderAll()));
for (const el of document.querySelectorAll("[data-pay]")) el.addEventListener("input", () => {
  if (el.validity.badInput || el.validity.rangeUnderflow) return;
  const name = el.dataset.pay, n = el.value === "" ? null : Number(el.value);
  save(name === "frais" ? { frais: n } : { [name]: { ...view.settings[name], [month().role]: n } }, () => renderAll(el.id));
});
on("fer-list", "click", (e) => {
  const b = e.target.closest("button");
  if (b?.dataset.restore) correct(b.dataset.restore, null);
  else if (b) openCalendar(b.previousElementSibling, b);
});
on("fer-list", "change", (e) => correct(e.target.dataset.holiday, e.target.value));

if (phone) {
  $("w-kept").textContent = "protégés par le Trousseau de cet iPhone";
  $("eye").hidden = false;
  $("reset-month").textContent = "Restaurer";
  on("eye", "click", toggleEye);
  document.addEventListener("visibilitychange", () => { if (document.hidden) lock(); else unlockOnReturn(); });
} else windowButtons();

function windowButtons() {
  const win = window.__TAURI__.window.getCurrentWindow();
  on("win-min", "click", () => win.minimize());
  on("win-max", "click", () => win.toggleMaximize());
  on("win-close", "click", () => win.close());
  async function showMaximized() {
    const max = await win.isMaximized();
    document.body.classList.toggle("maximized", max);
    $("win-max").title = max ? "Rétablir" : "Agrandir";
    $("win-max").setAttribute("aria-label", $("win-max").title);
  }
  win.onResized(showMaximized);
  showMaximized();
}

setInterval(() => { renderWhen(); if (!$("feries").open) return; checked = checked.replace(/^Vérifié en ligne à l'instant\. Aucune date n'a changé\.$/, ""); renderCheck(); }, 30_000);
// Fenêtre restée ouverte : on actualise quand on y revient, au plus une fois par heure.
const comeBack = () => { if (view.account && !view.account.rejected && Date.now() - Math.max(lastTry, view.syncedAt ?? 0) > STALE) sync(false); };
addEventListener("focus", comeBack);
document.addEventListener("visibilitychange", () => { if (!document.hidden) comeBack(); });

const measureBar = glass(document.querySelector(".bar-top"));
adopt(await invoke("load"));
locked = phone && !view.settings.hidden && Boolean(view.account || hasRoster()); // avant le premier affichage : rien ne doit apparaître
render();
if (phone) { followNotch(measureBar); unlockOnReturn(); }
if (view.account) sync(false);
