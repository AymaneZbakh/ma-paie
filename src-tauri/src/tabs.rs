//! Barre d'onglets d'iOS, posée par-dessus l'interface : c'est elle, et non une imitation, qui apporte le Liquid Glass
//! et sa loupe sous le doigt. L'interface dit quel onglet est choisi ; un appui appelle `maPaieTab` dans l'interface.
use crate::app::dev;
use block2::RcBlock;
use objc2::{define_class, msg_send, rc::Retained, runtime::ProtocolObject, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString};
use objc2_ui_kit::{NSLayoutConstraint, UIColor, UIDevice, UIImage, UIImageSymbolConfiguration, UIMutableTraits, UITabBar, UITabBarDelegate, UITabBarItem, UITraitCollection, UIUserInterfaceIdiom, UIUserInterfaceSizeClass, UIUserInterfaceStyle, UIView};
use std::{cell::RefCell, ptr::NonNull};
use tauri::{AppHandle, Manager};

/// Nom dans l'interface, titre, symbole d'Apple.
const TABS: [(&str, &str, &str); 4] = [
    ("paie", "Paie", "banknote.fill"),
    ("planning", "Planning", "airplane"),
    ("feries", "Fériés", "calendar"),
    ("reglages", "Réglages", "gearshape.fill"),
];

define_class!(
    // SAFETY: NSObject n'impose rien à ses sous-classes, et `Taps` n'a pas de Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = AppHandle]
    struct Taps;

    unsafe impl NSObjectProtocol for Taps {}

    unsafe impl UITabBarDelegate for Taps {
        #[unsafe(method(tabBar:didSelectItem:))]
        fn tapped(&self, _: &UITabBar, item: &UITabBarItem) {
            let tab = usize::try_from(item.tag()).ok().and_then(|i| TABS.get(i));
            if let (Some((name, ..)), Some(w)) = (tab, self.ivars().get_webview_window("main")) {
                let _ = w.eval(format!("maPaieTab('{name}')"));
            }
        }
    }
);

struct Bar {
    view: Retained<UITabBar>,
    host: Retained<UIView>,
    taps: Retained<Taps>,
}

thread_local! { static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) }; }

/// Le rouge de l'app, plus clair en mode sombre.
fn red() -> Retained<UIColor> {
    let pick = RcBlock::new(|traits: NonNull<UITraitCollection>| {
        let dark = unsafe { traits.as_ref().userInterfaceStyle() } == UIUserInterfaceStyle::Dark;
        let (r, g, b) = if dark { (229.0, 72.0, 93.0) } else { (200.0, 16.0, 46.0) };
        let color = UIColor::colorWithRed_green_blue_alpha(r / 255.0, g / 255.0, b / 255.0, 1.0);
        NonNull::new(Retained::autorelease_ptr(color)).expect("couleur")
    });
    unsafe { UIColor::colorWithDynamicProvider(&pick) }
}

/// À appeler une fois, sur le fil principal. La barre reste cachée tant que l'interface ne la demande pas.
pub fn attach(app: &AppHandle, webview: *mut std::ffi::c_void) {
    let Some(main) = MainThreadMarker::new() else { return };
    // Tauri donne ici sa vue web, vivante pendant l'appel.
    let Some(host) = (unsafe { webview.cast::<UIView>().as_ref() }).and_then(|v| v.superview()) else { return };
    // Un peu plus grandes que d'ordinaire.
    let large = UIImageSymbolConfiguration::configurationWithPointSize(22.0);
    let items: Vec<_> = TABS.iter().enumerate().map(|(i, (_, title, symbol))| {
        let image = UIImage::systemImageNamed(&NSString::from_str(symbol)).and_then(|i| i.imageByApplyingSymbolConfiguration(&large));
        UITabBarItem::initWithTitle_image_tag(UITabBarItem::alloc(main), Some(&NSString::from_str(title)), image.as_deref(), i as isize)
    }).collect();
    let taps: Retained<Taps> = unsafe { msg_send![super(Taps::alloc(main).set_ivars(app.clone())), init] };
    let view = UITabBar::new(main);
    view.setItems(Some(&NSArray::from_retained_slice(&items)));
    view.setDelegate(Some(ProtocolObject::from_ref(&*taps)));
    unsafe { view.setTintColor(Some(&red())) };
    // Sur iPad, iOS mettrait le texte à côté des icônes : on lui demande la présentation de l'iPhone, texte dessous.
    view.traitOverrides().setHorizontalSizeClass(UIUserInterfaceSizeClass::Compact);
    let ipad = UIDevice::currentDevice(main).userInterfaceIdiom() == UIUserInterfaceIdiom::Pad;
    // Réservé aux tests en simulateur : autres façons d'obtenir la barre de l'iPhone, pour les comparer.
    let way = dev("MA_PAIE_BARRE").unwrap_or_default();
    if ipad && way.contains("iphone") { view.traitOverrides().setUserInterfaceIdiom(UIUserInterfaceIdiom::Phone); }
    view.setHidden(true);
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    host.addSubview(&view);
    // Toute la largeur d'un iPhone, mais pas celle d'un iPad.
    let full = view.widthAnchor().constraintEqualToAnchor(&host.widthAnchor());
    full.setPriority(999.0);
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        full,
        view.widthAnchor().constraintLessThanOrEqualToConstant(480.0),
        view.centerXAnchor().constraintEqualToAnchor(&host.centerXAnchor()),
        view.bottomAnchor().constraintEqualToAnchor(&host.bottomAnchor()),
    ]), main);
    // iOS garde sur iPad la hauteur prévue pour un texte à côté des icônes : dessous, il les recouvrirait.
    if ipad && !way.contains("libre") {
        view.topAnchor().constraintEqualToAnchor_constant(&host.safeAreaLayoutGuide().bottomAnchor(), -62.0).setActive(true);
    }
    BAR.set(Some(Bar { view, host, taps }));
}

/// `selected` : onglet affiché, ou rien pour cacher la barre. `theme` : celui des réglages, pour la barre et le verre.
pub fn show(app: &AppHandle, selected: Option<String>, theme: Option<String>) {
    let _ = app.run_on_main_thread(move || BAR.with_borrow(|bar| {
        let Some(bar) = bar else { return };
        if let Some(theme) = theme {
            bar.host.setOverrideUserInterfaceStyle(match theme.as_str() { "light" => UIUserInterfaceStyle::Light, "dark" => UIUserInterfaceStyle::Dark, _ => UIUserInterfaceStyle::Unspecified });
        }
        let at = selected.and_then(|s| TABS.iter().position(|(name, ..)| *name == s));
        bar.view.setHidden(at.is_none());
        let item = at.and_then(|i| bar.view.items().map(|all| all.objectAtIndex(i)));
        // Après un appui, iOS a déjà choisi l'onglet : ne pas couper son animation.
        if bar.view.selectedItem().map(|i| i.tag()) != item.as_ref().map(|i| i.tag()) {
            bar.view.setSelectedItem(item.as_deref());
        }
        // Réservé aux tests : le détail de la barre, telle qu'iOS l'a placée.
        #[cfg(debug_assertions)]
        if let Some(path) = dev("MA_PAIE_PLAN") {
            bar.host.layoutIfNeeded();
            let text: Retained<NSString> = unsafe { msg_send![&*bar.view, recursiveDescription] };
            let _ = std::fs::write(path, text.to_string());
        }
        // Réservé aux tests en simulateur, qui ne savent pas toucher l'écran : appui sur « Planning ».
        if at == Some(0) && dev("MA_PAIE_TAP").is_some() {
            if let Some(item) = bar.view.items().map(|all| all.objectAtIndex(1)) { unsafe { let _: () = msg_send![&*bar.taps, tabBar: &*bar.view, didSelectItem: &*item]; } }
        }
    }));
}
