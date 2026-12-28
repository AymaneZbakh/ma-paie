//! Fenêtres de l'app sur PC.
use crate::app::{dev, prefill, Core};
use crate::roster::Raw;
use crate::store::Credentials;
use crate::sync::{failure, Failure, Portal};
use std::{path::Path, time::Duration};
use tauri::{webview::{NewWindowResponse, PageLoadEvent}, AppHandle, Builder, Manager, Theme, WebviewUrl, WebviewWindowBuilder, WindowEvent, Wry};

/// Une seule app ouverte à la fois : la relancer ramène la fenêtre existante.
pub fn setup(builder: Builder<Wry>) -> Builder<Wry> {
    if dev("MA_PAIE_DATA").is_some() {
        return builder;
    }
    builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    }))
}

pub fn open(app: &AppHandle, data: &Path, chosen: Option<Theme>) -> tauri::Result<()> {
    let test_args = dev("MA_PAIE_ARGS");
    let shown_offscreen = test_args.is_some();
    let mut window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Ma Paie")
        // La barre du haut, avec ses boutons, est dessinée par l'interface.
        .decorations(false)
        .shadow(true)
        .scroll_bar_style(tauri::webview::ScrollBarStyle::FluentOverlay)
        .inner_size(1200.0, 860.0)
        .min_inner_size(420.0, 560.0)
        .theme(chosen)
        .visible(false)
        .data_directory(data.join("webview"))
        .disable_drag_drop_handler()
        // Pas de raccourcis de navigateur (imprimer, enregistrer la page…) ; « Coller » du menu de l'app.
        .browser_accelerator_keys(false)
        .enable_clipboard_access()
        .on_navigation(|u| u.host_str() == Some("tauri.localhost") || u.scheme() == "tauri")
        .on_new_window(|_, _| NewWindowResponse::Deny)
        // Affichée une fois prête, pour éviter un éclair blanc.
        .on_page_load(|w, p| if p.event() == PageLoadEvent::Finished { let _ = w.show(); });
    if let Some(args) = &test_args {
        window = window.additional_browser_args(args);
    }
    window = if shown_offscreen { window.position(-5000.0, 0.0).focused(false) } else { window.center() };
    window.build()?;
    Ok(())
}

/// La session de la fenêtre de connexion est un dossier, effacé par `Core::close_session`.
pub fn forget_session(_: &AppHandle) {}

/// L'œil qui masque les montants n'existe que sur iPhone.
pub async fn unlock() -> bool {
    true
}

/// Windows garde ses boutons dans la barre du haut.
pub fn tabs(_: &AppHandle, _: Option<String>, _: Option<String>) {}

enum Event {
    Loaded(reqwest::Url),
    Closed,
}

/// RAM demande une étape que l'app ne connaît pas (code, nouveau mot de passe) : la personne la termine
/// dans une vraie page web, puis l'app reprend la session ouverte.
pub async fn assisted(app: &AppHandle, core: &Core, portal: &Portal, credentials: Option<&Credentials>) -> Result<Raw, Failure> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let closed = tx.clone();
    let mut builder = WebviewWindowBuilder::new(app, "connexion", WebviewUrl::External(portal.urls.roster.clone()))
        .title("Connexion Royal Air Maroc")
        .inner_size(520.0, 720.0)
        .data_directory(core.data.join("connexion"))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .on_page_load(move |_, p| if p.event() == PageLoadEvent::Finished { let _ = tx.send(Event::Loaded(p.url().clone())); });
    if let Some(args) = dev("MA_PAIE_LOGIN_ARGS") {
        builder = builder.additional_browser_args(&args).position(-5000.0, 0.0);
    }
    let Ok(window) = builder.build() else { return failure("needs-user") };
    window.on_window_event(move |e| if matches!(e, WindowEvent::Destroyed) { let _ = closed.send(Event::Closed); });

    let mut filled = false;
    let mut returns = 0;
    let work = async {
        while let Some(event) = rx.recv().await {
            let Event::Loaded(url) = event else { return failure("cancelled") };
            if portal.urls.is_login(&url) && !filled {
                if let Some(c) = credentials {
                    filled = true;
                    let _ = window.eval(prefill(&portal.urls.login, c));
                }
            } else if portal.urls.is_portal(&url) {
                // La lecture des cookies bloque si elle est faite sur le fil de la fenêtre.
                let (w, at) = (window.clone(), portal.urls.roster.clone());
                let cookies = tauri::async_runtime::spawn_blocking(move || w.cookies_for_url(at)).await;
                for c in cookies.ok().and_then(Result::ok).unwrap_or_default() {
                    portal.add_cookie(c.name(), c.value());
                }
                if let Some(raw) = portal.try_roster().await? {
                    return Ok(raw);
                }
                if url.path() != portal.urls.roster.path() && returns < 2 {
                    returns += 1;
                    let _ = window.navigate(portal.urls.roster.clone());
                }
            }
        }
        failure("cancelled")
    };
    let result = tokio::time::timeout(Duration::from_secs(300), work).await.unwrap_or_else(|_| failure("cancelled"));
    let _ = window.destroy();
    result
}
