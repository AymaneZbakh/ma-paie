//! Commandes appelées par l'interface. Les fenêtres sont dans `pc.rs` et `iphone.rs`.
use crate::holidays::Holidays;
use crate::library::{main_month, merge, months, now_ms, Library, PdfCopy, PortalCopy};
use crate::online::{self, Online};
use crate::pdf::{parse_pdf, Word};
use crate::roster::{read_portal, Raw};
use crate::store::{Credentials, Store};
use crate::sync::{failure, Failure, Portal, Urls};
use crate::view::{build, Account, Settings, View};
use serde::Serialize;
use std::{path::PathBuf, sync::{Arc, Mutex}};
use tauri::{AppHandle, Manager, State, Theme, WebviewWindow};

#[cfg(target_os = "ios")]
use crate::iphone as screen;
#[cfg(not(target_os = "ios"))]
use crate::pc as screen;

pub(crate) struct Core {
    pub(crate) store: Store,
    /// Recréé quand le compte change, pour repartir sans l'ancienne session RAM.
    portal: Mutex<Arc<Portal>>,
    /// Une seule synchronisation à la fois.
    syncing: tokio::sync::Mutex<()>,
    pub(crate) data: PathBuf,
    /// iPhone : connexion en cours sur la page de RAM, dans la seule fenêtre de l'app.
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    pub(crate) signing_in: Mutex<Option<SigningIn>>,
}

#[derive(Default)]
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) struct SigningIn {
    pub filled: bool,
    pub returns: u8,
}

/// Réglages réservés aux tests, absents de l'app installée.
pub(crate) fn dev(name: &str) -> Option<String> {
    if cfg!(debug_assertions) { std::env::var(name).ok() } else { None }
}

fn urls() -> Urls {
    match (dev("MA_PAIE_ROSTER"), dev("MA_PAIE_LOGIN")) {
        (Some(r), Some(l)) => Urls { roster: r.parse().expect("MA_PAIE_ROSTER"), login: l.parse().expect("MA_PAIE_LOGIN") },
        // iOS peut rouvrir seul l'app de test, sans ses réglages : elle ne doit jamais joindre le vrai portail.
        _ if cfg!(all(debug_assertions, target_os = "ios")) => Urls { roster: "http://127.0.0.1:9/roster".parse().unwrap(), login: "http://127.0.0.1:9/".parse().unwrap() },
        _ => Urls::production(),
    }
}

type Reply<T> = Result<T, String>;
fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Core {
    fn settings(&self) -> Settings {
        self.store.read("reglages.json").unwrap_or_default()
    }
    fn library(&self) -> Library {
        self.store.read("roster.json").unwrap_or_default()
    }
    fn view(&self) -> View {
        let account = self.store.credentials().map(|c| Account { username: c.username, rejected: c.rejected });
        build(self.settings(), &self.library(), account, self.online().as_ref())
    }
    fn online(&self) -> Option<Online> {
        self.store.read("feries.json")
    }
    pub(crate) fn portal(&self) -> Arc<Portal> {
        self.portal.lock().unwrap().clone()
    }
    fn close_session(&self) {
        *self.portal.lock().unwrap() = Arc::new(Portal::new(urls()));
        let _ = std::fs::remove_dir_all(self.data.join("connexion"));
    }
    /// Autre pilote : ancienneté, corrections et PDF du précédent fausseraient sa paie. Fêtes et apparence restent.
    fn start_crew(&self, raw: &Raw) -> Reply<bool> {
        let mut lib = self.library();
        let other = lib.portal.as_ref().is_some_and(|p| !p.raw.crew_id.is_empty() && !raw.crew_id.is_empty() && p.raw.crew_id != raw.crew_id);
        if other {
            let old = self.settings();
            self.store.write("reglages.json", &Settings { holidays: old.holidays, theme: old.theme, hidden: old.hidden, ..Settings::default() }).map_err(text)?;
            lib.pdfs.clear();
            self.store.write("roster.json", &lib).map_err(text)?;
        }
        Ok(other)
    }
    fn add_raw(&self, raw: Raw, keep_after: bool) -> Reply<()> {
        let mut lib = self.library();
        let raw = merge(lib.portal.as_ref().map(|p| &p.raw), raw, keep_after);
        lib.portal = Some(PortalCopy { raw, synced_at: now_ms() });
        self.store.write("roster.json", &lib).map_err(text)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Outcome {
    ok: bool,
    /// Le roster reçu est celui d'un autre pilote que le précédent.
    new_crew: bool,
    reason: Option<&'static str>,
    detail: Option<String>,
    month: Option<String>,
    view: View,
}
impl Outcome {
    fn new(core: &Core, result: Result<Option<String>, Failure>) -> Self {
        let view = core.view();
        match result {
            Ok(month) => Self { ok: true, new_crew: false, reason: None, detail: None, month, view },
            Err(f) => Self { ok: false, new_crew: false, reason: Some(f.reason), detail: f.detail, month: None, view },
        }
    }
}

#[tauri::command]
fn load(core: State<Core>) -> View {
    core.view()
}

fn theme(name: &str) -> Option<Theme> {
    match name { "light" => Some(Theme::Light), "dark" => Some(Theme::Dark), _ => None }
}

#[tauri::command]
fn save_settings(window: WebviewWindow, core: State<Core>, settings: Settings) -> Reply<View> {
    core.store.write("reglages.json", &settings).map_err(text)?;
    window.set_theme(theme(&settings.theme)).map_err(text)?;
    Ok(core.view())
}

#[tauri::command]
fn save_account(app: AppHandle, core: State<Core>, username: String, password: String) -> Reply<View> {
    core.store.set_credentials(&Credentials { username: username.trim().into(), password, rejected: false }).map_err(text)?;
    core.close_session();
    screen::forget_session(&app);
    Ok(core.view())
}

#[tauri::command]
fn forget_account(app: AppHandle, core: State<Core>) -> Reply<View> {
    core.store.forget_credentials().map_err(text)?;
    core.close_session();
    screen::forget_session(&app);
    Ok(core.view())
}

#[tauri::command]
async fn sync(app: AppHandle, core: State<'_, Core>, interactive: bool) -> Reply<Outcome> {
    let _one = core.syncing.lock().await;
    let portal = core.portal();
    let credentials = core.store.credentials();
    let mut result = portal.run(credentials.as_ref()).await;
    if interactive && matches!(&result, Err(f) if f.reason == "needs-user") {
        result = screen::assisted(&app, &core, &portal, credentials.as_ref()).await;
    }
    // Déconnexion ou autre compte pendant l'échange : la réponse ne concerne plus personne.
    let id = |c: Option<&Credentials>| c.map(|c| (c.username.clone(), c.password.clone()));
    if id(core.store.credentials().as_ref()) != id(credentials.as_ref()) {
        return Ok(Outcome::new(&core, Ok(None)));
    }
    if let (Err(Failure { reason: "bad-credentials", .. }), Some(c)) = (&result, credentials) {
        core.store.set_credentials(&Credentials { rejected: true, ..c }).map_err(text)?;
    }
    let raw = match result {
        Ok(raw) => raw,
        Err(f) => return Ok(Outcome::new(&core, Err(f))),
    };
    let new_crew = core.start_crew(&raw)?;
    core.add_raw(raw, false)?;
    Ok(Outcome { new_crew, ..Outcome::new(&core, Ok(None)) })
}

#[tauri::command]
async fn check_holidays(core: State<'_, Core>) -> Reply<Outcome> {
    let url = dev("MA_PAIE_FERIES").unwrap_or_else(|| online::CALENDAR.into());
    let result = online::fetch(&url).await;
    if let Ok(o) = &result {
        core.store.write("feries.json", o).map_err(text)?;
    }
    Ok(Outcome::new(&core, result.map(|_| None)))
}

#[tauri::command]
fn import_json(core: State<Core>, content: String) -> Reply<Outcome> {
    let raw = serde_json::from_str(content.trim_start_matches('\u{feff}')).ok().and_then(|j| read_portal(&j)).filter(|r| !r.leaves.is_empty());
    let Some(raw) = raw else { return Ok(Outcome::new(&core, failure("bad-data"))) };
    core.add_raw(raw, true)?;
    Ok(Outcome::new(&core, Ok(None)))
}

#[tauri::command]
fn import_pdf(core: State<Core>, words: Vec<Word>) -> Reply<Outcome> {
    let h = Holidays::with(&core.settings().holidays, core.online().as_ref());
    let main = |w: &[Word]| parse_pdf(w, &h).and_then(main_month);
    let Some(month) = main(&words) else { return Ok(Outcome::new(&core, failure("bad-data"))) };
    let mut lib = core.library();
    lib.pdfs.retain(|p| main(&p.words).as_ref() != Some(&month));
    lib.pdfs.push(PdfCopy { words, imported_at: now_ms() });
    debug_assert!(months(&lib, &h).iter().any(|m| m.key == month));
    core.store.write("roster.json", &lib).map_err(text)?;
    Ok(Outcome::new(&core, Ok(Some(month))))
}

/* ---------- Connexion terminée par la personne ---------- */

/// Remplit le formulaire sans l'envoyer. Le script vérifie lui-même qu'il est bien sur la page RAM.
pub(crate) fn prefill(login: &reqwest::Url, c: &Credentials) -> String {
    let js = |s: &str| serde_json::to_string(s).unwrap();
    format!(
        "(() => {{ if (location.origin !== {}) return; const set = (id, v) => {{ const e = document.getElementById(id); if (e) e.value = v; }}; set('userNameInput', {}); set('passwordInput', {}); }})()",
        js(&login.origin().ascii_serialization()), js(&c.username), js(&c.password)
    )
}

/// Barre d'onglets native de l'iPhone ; sans effet sur Windows.
#[tauri::command]
fn tabs(app: AppHandle, selected: Option<String>, theme: Option<String>) {
    screen::tabs(&app, selected, theme);
}

/// Face ID avant de réafficher les montants.
#[tauri::command]
async fn unlock() -> bool {
    screen::unlock().await
}

/* ---------- Démarrage ---------- */

#[cfg_attr(target_os = "ios", tauri::mobile_entry_point)]
pub fn run() {
    screen::setup(tauri::Builder::default())
        .invoke_handler(tauri::generate_handler![load, save_settings, save_account, forget_account, sync, check_holidays, import_json, import_pdf, tabs, unlock])
        .setup(|app| {
            let data = match dev("MA_PAIE_DATA") { Some(d) => d.into(), None => app.path().app_data_dir()? };
            let core = Core { store: Store::new(data.clone())?, portal: Mutex::new(Arc::new(Portal::new(urls()))), syncing: Default::default(), data: data.clone(), signing_in: Default::default() };
            let chosen = theme(&core.settings().theme);
            app.manage(core);
            screen::open(app.handle(), &data, chosen)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("démarrage de l'app");
}
