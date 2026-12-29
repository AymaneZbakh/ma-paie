//! Écran de l'app sur iPhone : une seule fenêtre, qui affiche au besoin la page de connexion de RAM.
use crate::app::{dev, prefill, Core, SigningIn};
use crate::roster::Raw;
use crate::store::Credentials;
use crate::sync::{failure, Failure, Portal};
use std::{path::Path, sync::Mutex, time::Duration};
use tauri::{webview::PageLoadEvent, AppHandle, Builder, Manager, Theme, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};

/// Adresse qui n'existe pas : le bouton « Retour » posé sur la page de RAM y mène, et l'app l'intercepte.
const BACK: &str = "retour.ma-paie.invalid";
const BACK_BUTTON: &str = r##"(() => {
  if (document.getElementById("ma-paie-retour")) return;
  const b = document.createElement("button");
  b.id = "ma-paie-retour"; b.type = "button"; b.textContent = "Retour à Ma Paie";
  const look = { position: "fixed", left: "50%", transform: "translateX(-50%)", bottom: "calc(env(safe-area-inset-bottom, 0px) + 16px)", zIndex: 2147483647, padding: "12px 20px", border: "0", borderRadius: "14px", background: "#1b1c1e", color: "#fff", font: "600 16px system-ui", boxShadow: "0 6px 20px rgb(0 0 0 / .3)" };
  Object.assign(b.style, look);
  b.addEventListener("click", () => { location.href = "https://retour.ma-paie.invalid/"; });
  document.body.append(b);
})()"##;

fn is_app(u: &Url) -> bool {
    u.scheme() == "tauri"
}

pub fn setup(builder: Builder<Wry>) -> Builder<Wry> {
    builder
}

pub fn open(app: &AppHandle, _: &Path, _: Option<Theme>) -> tauri::Result<()> {
    let handle = app.clone();
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .on_navigation(move |u| {
            if is_app(u) {
                return true;
            }
            if handle.state::<Core>().signing_in.lock().unwrap().is_none() {
                return false;
            }
            if u.host_str() == Some(BACK) {
                go_home(&handle);
                return false;
            }
            true
        })
        .on_page_load(|w, p| if p.event() == PageLoadEvent::Finished { loaded(w, p.url().clone()) })
        .build()?;
    redraw_on_resize(&window);
    // Sur le fil principal, donc avant que la page ait pu se charger.
    let handle = app.clone();
    window.with_webview(move |w| {
        allow_system_glass(w.inner());
        crate::tabs::attach(&handle, w.inner());
    })
}

/// iPad tourné, ou app ouverte en paysage : iOS place la page à la nouvelle largeur mais ne dessine que ce que
/// montrait l'ancienne. Retirer un point à la vue web puis le lui rendre l'oblige à tout redessiner.
fn redraw_on_resize(window: &WebviewWindow) {
    let (w, last) = (window.clone(), Mutex::new(None));
    window.on_window_event(move |event| {
        let WindowEvent::Resized(size) = event else { return };
        if last.lock().unwrap().replace(*size) == Some(*size) {
            return;
        }
        let w = w.clone();
        tauri::async_runtime::spawn(async move {
            // Tout de suite, puis une fois l'animation de rotation finie.
            for wait in [60, 600] {
                tokio::time::sleep(Duration::from_millis(wait)).await;
                fit(&w, 1.0);
                tokio::time::sleep(Duration::from_millis(40)).await;
                fit(&w, 0.0);
            }
        });
    });
}

/// Étend la vue web à toute la fenêtre, moins `short` points en bas.
fn fit(w: &WebviewWindow, short: f64) {
    let _ = w.with_webview(move |w| {
        // Tauri donne ici sa vue web, vivante pendant l'appel.
        let Some(view) = (unsafe { w.inner().cast::<objc2_ui_kit::UIView>().as_ref() }) else { return };
        let Some(host) = view.superview() else { return };
        let mut frame = host.bounds();
        frame.size.height -= short;
        view.setFrame(frame);
    });
}

/// Ouvre à l'interface le vrai Liquid Glass d'iOS 26 (`-apple-visual-effect`). Réglage non documenté par Apple :
/// s'il manque, l'interface garde son propre verre.
fn allow_system_glass(webview: *mut std::ffi::c_void) {
    use objc2::{msg_send, runtime::AnyObject, sel};
    // Tauri donne ici sa vue web, vivante pendant l'appel.
    let Some(view) = (unsafe { webview.cast::<AnyObject>().as_ref() }) else { return };
    unsafe {
        if msg_send![view, respondsToSelector: sel!(_setUseSystemAppearance:)] {
            let _: () = msg_send![view, _setUseSystemAppearance: true];
        }
    }
}

pub use crate::faceid::unlock;

/// Onglet choisi dans l'interface, ou rien pour cacher la barre d'onglets.
pub fn tabs(app: &AppHandle, selected: Option<String>, theme: Option<String>) {
    crate::tabs::show(app, selected, theme);
}

fn go_home(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        *app.state::<Core>().signing_in.lock().unwrap() = None;
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.navigate("tauri://localhost".parse().expect("adresse de l'app"));
        }
    });
}

/// Efface aussi la session ouverte à la main sur la page de RAM.
pub fn forget_session(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.clear_all_browsing_data();
    }
}

/// RAM demande une étape que l'app ne connaît pas : sa page prend la place de l'interface. Au retour, l'interface
/// redémarre et sa synchronisation d'ouverture reprend la session.
pub async fn assisted(app: &AppHandle, core: &Core, portal: &Portal, _: Option<&Credentials>) -> Result<Raw, Failure> {
    if let Some(w) = app.get_webview_window("main") {
        *core.signing_in.lock().unwrap() = Some(SigningIn::default());
        if w.navigate(portal.urls.roster.clone()).is_err() {
            *core.signing_in.lock().unwrap() = None;
        }
    }
    failure("needs-user")
}

struct Cookie {
    name: String,
    value: String,
    domain: String,
    path: String,
}

/// Cookies de la vue web. Ne pas utiliser `cookies()` de Tauri : il attend la réponse en faisant tourner la boucle
/// d'événements dans elle-même, et l'app se ferme si iOS met plus de quelques millisecondes à répondre.
async fn cookies(w: &WebviewWindow) -> Vec<Cookie> {
    use objc2::{msg_send, rc::Retained, runtime::AnyObject};
    use objc2_foundation::{NSArray, NSHTTPCookie};
    let (tx, rx) = tokio::sync::oneshot::channel();
    let asked = w.with_webview(move |w| {
        // Tauri donne ici sa vue web, vivante pendant l'appel.
        let Some(view) = (unsafe { w.inner().cast::<AnyObject>().as_ref() }) else { return };
        let tx = std::cell::Cell::new(Some(tx));
        let answer = block2::RcBlock::new(move |all: std::ptr::NonNull<NSArray<NSHTTPCookie>>| {
            let all = unsafe { all.as_ref() }.to_vec();
            let all = all.iter().map(|c| Cookie { name: c.name().to_string(), value: c.value().to_string(), domain: c.domain().to_string(), path: c.path().to_string() }).collect();
            if let Some(tx) = tx.take() {
                let _ = tx.send(all);
            }
        });
        unsafe {
            let config: Retained<AnyObject> = msg_send![view, configuration];
            let data: Retained<AnyObject> = msg_send![&*config, websiteDataStore];
            let store: Retained<AnyObject> = msg_send![&*data, httpCookieStore];
            let _: () = msg_send![&*store, getAllCookies: &*answer];
        }
    });
    if asked.is_err() {
        return Vec::new();
    }
    tokio::time::timeout(Duration::from_secs(10), rx).await.ok().and_then(Result::ok).unwrap_or_default()
}

fn loaded(w: WebviewWindow, url: Url) {
    if is_app(&url) {
        // Réservé aux tests en simulateur : actions rejouées dans l'interface.
        if let Some(script) = dev("MA_PAIE_SCRIPT") {
            let _ = w.eval(script);
        }
        return;
    }
    tabs(w.app_handle(), None, None);
    let core = w.state::<Core>();
    let portal = core.portal();
    let mut signing_in = core.signing_in.lock().unwrap();
    let Some(state) = signing_in.as_mut() else { return };
    let _ = w.eval(BACK_BUTTON);
    if portal.urls.is_login(&url) {
        if let (false, Some(c)) = (std::mem::replace(&mut state.filled, true), core.store.credentials()) {
            let _ = w.eval(prefill(&portal.urls.login, &c));
        }
        return;
    }
    if !portal.urls.is_portal(&url) {
        return;
    }
    state.returns += 1;
    let returns = state.returns;
    drop(signing_in);
    let w = w.clone();
    tauri::async_runtime::spawn(async move {
        for c in cookies(&w).await.iter().filter(|c| portal.urls.takes_cookie(Some(&c.domain), Some(&c.path))) {
            portal.add_cookie(&c.name, &c.value);
        }
        if matches!(portal.try_roster().await, Ok(Some(_))) {
            go_home(w.app_handle());
        } else if url.path() != portal.urls.roster.path() && returns <= 2 {
            let _ = w.navigate(portal.urls.roster.clone());
        }
    });
}
