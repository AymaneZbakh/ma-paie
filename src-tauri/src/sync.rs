//! Connexion au portail équipage et téléchargement du roster, directement en HTTPS.
//! Le portail renvoie vers la page de connexion Royal Air Maroc par une suite de formulaires (SAML) que
//! l'app remplit et suit comme le ferait un navigateur.
use crate::roster::{read_portal, Raw};
use crate::store::Credentials;
use reqwest::{cookie::Jar, redirect::Policy, Client, Url};
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use std::{sync::Arc, time::Duration};

#[derive(Clone)]
pub struct Urls {
    pub roster: Url,
    pub login: Url,
}

impl Urls {
    pub fn production() -> Self {
        Self {
            roster: Url::parse("https://crewaccess.ram.jepphost.com/access/rs/crew/roster/v1").unwrap(),
            login: Url::parse("https://adfs.royalairmaroc.com/").unwrap(),
        }
    }
    pub fn is_portal(&self, u: &Url) -> bool {
        u.origin() == self.roster.origin()
    }
    /// Ce cookie du navigateur accompagne-t-il une demande de roster ? Il peut viser le site ou son domaine parent.
    #[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
    pub fn takes_cookie(&self, domain: Option<&str>, path: Option<&str>) -> bool {
        let (Some(host), Some(domain)) = (self.roster.host_str(), domain) else { return false };
        let domain = domain.trim_start_matches('.').to_ascii_lowercase();
        let path = path.unwrap_or("/");
        let site = host == domain || (self.roster.domain().is_some() && !domain.is_empty() && host.ends_with(&format!(".{domain}")));
        let rest = self.roster.path().strip_prefix(path);
        site && rest.is_some_and(|r| r.is_empty() || path.ends_with('/') || r.starts_with('/'))
    }
    pub fn is_login(&self, u: &Url) -> bool {
        u.origin() == self.login.origin()
    }
    fn trusts(&self, u: &Url) -> bool {
        self.is_portal(u) || self.is_login(u)
    }
}

/// Raison d'un échec, telle que l'interface la reçoit, avec le message de RAM s'il y en a un.
#[derive(Debug, PartialEq)]
pub struct Failure {
    pub reason: &'static str,
    pub detail: Option<String>,
}
pub fn failure<T>(reason: &'static str) -> Result<T, Failure> {
    Err(Failure { reason, detail: None })
}

impl From<reqwest::Error> for Failure {
    fn from(e: reqwest::Error) -> Self {
        Failure { reason: if e.is_timeout() { "timeout" } else { "offline" }, detail: None }
    }
}

struct Page {
    url: Url,
    body: String,
}

#[derive(Debug, PartialEq)]
struct Form {
    action: Url,
    fields: Vec<(String, String)>,
}

#[derive(Debug, PartialEq)]
enum Step {
    /// Formulaire de passage entre le portail et la page de connexion.
    Relay(Form),
    Login { form: Form, error: Option<String> },
    Other,
}

fn read_page(page: &Page) -> Step {
    let doc = Html::parse_document(&page.body);
    let sel = |s: &str| Selector::parse(s).unwrap();
    let (input, form_sel) = (sel("input[name]"), sel("form"));
    let form = |el: ElementRef, keep: &dyn Fn(&str) -> bool| {
        Some(Form {
            action: page.url.join(el.value().attr("action").unwrap_or("")).ok()?,
            fields: el.select(&input).filter(|i| i.value().attr("type").is_some_and(|t| t.eq_ignore_ascii_case("hidden")))
                .filter_map(|i| Some((i.value().attr("name")?.to_string(), i.value().attr("value").unwrap_or("").to_string())))
                .filter(|(n, _)| keep(n)).collect(),
        })
    };
    for el in doc.select(&form_sel) {
        let has = |name: &str| el.select(&input).any(|i| i.value().attr("name") == Some(name));
        if has("SAMLRequest") || has("SAMLResponse") {
            return form(el, &|_| true).map_or(Step::Other, Step::Relay);
        }
        if has("UserName") && has("Password") {
            let error = doc.select(&sel("#errorText")).next().map(|e| e.text().collect::<String>().trim().chars().take(200).collect::<String>());
            return form(el, &|n| n != "UserName" && n != "Password")
                .map_or(Step::Other, |form| Step::Login { form, error: error.filter(|e| !e.is_empty()) });
        }
    }
    Step::Other
}

fn json(body: &str) -> Option<Value> {
    let t = body.trim_start_matches('\u{feff}').trim();
    t.starts_with(['{', '[']).then(|| serde_json::from_str(t).ok())?
}

pub struct Portal {
    pub urls: Urls,
    client: Client,
    jar: Arc<Jar>,
}

impl Portal {
    pub fn new(urls: Urls) -> Self {
        let jar = Arc::new(Jar::default());
        let allowed = urls.clone();
        let client = Client::builder()
            .cookie_provider(jar.clone())
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("MaPaie/", env!("CARGO_PKG_VERSION")))
            // Aucune redirection hors du portail et de la page de connexion : le mot de passe ne peut pas partir ailleurs.
            .redirect(Policy::custom(move |a| if a.previous().len() < 10 && allowed.trusts(a.url()) { a.follow() } else { a.stop() }))
            .build().expect("client HTTPS");
        Self { urls, client, jar }
    }

    /// Reprend la session ouverte à la main dans la fenêtre de connexion.
    pub fn add_cookie(&self, name: &str, value: &str) {
        self.jar.add_cookie_str(&format!("{name}={value}; Path=/"), &self.urls.roster);
    }

    async fn send(&self, req: reqwest::RequestBuilder) -> Result<Page, Failure> {
        let res = req.header("Accept", "text/html,application/xhtml+xml,application/json;q=0.9,*/*;q=0.8").send().await?;
        if res.status().is_server_error() {
            return failure("unavailable");
        }
        Ok(Page { url: res.url().clone(), body: res.text().await? })
    }

    async fn roster_page(&self) -> Result<Page, Failure> {
        self.send(self.client.get(self.urls.roster.clone())).await
    }

    /// Le roster, si la session est déjà ouverte.
    pub async fn try_roster(&self) -> Result<Option<Raw>, Failure> {
        let page = self.roster_page().await?;
        if self.urls.is_portal(&page.url) { json(&page.body).map(|j| accept(&j)).transpose() } else { Ok(None) }
    }

    pub async fn run(&self, credentials: Option<&Credentials>) -> Result<Raw, Failure> {
        let mut page = self.roster_page().await?;
        let (mut submitted, mut returns) = (false, 0);
        for _ in 0..12 {
            if self.urls.is_portal(&page.url) {
                if let Some(j) = json(&page.body) {
                    return accept(&j);
                }
            }
            page = match read_page(&page) {
                Step::Relay(f) if self.urls.trusts(&f.action) => self.send(self.client.post(f.action).form(&f.fields)).await?,
                Step::Login { form, error } if self.urls.is_login(&page.url) && self.urls.is_login(&form.action) => {
                    // Une seule tentative : insister avec un mauvais mot de passe pourrait bloquer le compte RAM.
                    if submitted {
                        return Err(Failure { reason: "bad-credentials", detail: error });
                    }
                    let Some(c) = credentials else { return failure("no-credentials") };
                    if c.rejected {
                        return failure("bad-credentials");
                    }
                    submitted = true;
                    let mut fields = form.fields;
                    fields.push(("UserName".into(), c.username.clone()));
                    fields.push(("Password".into(), c.password.clone()));
                    self.send(self.client.post(form.action).form(&fields)).await?
                }
                // Connecté, mais arrivé sur une autre page du portail : retour au roster.
                Step::Other if self.urls.is_portal(&page.url) && returns < 2 => {
                    returns += 1;
                    self.roster_page().await?
                }
                _ => return failure("needs-user"),
            };
        }
        failure("needs-user")
    }
}

fn accept(json: &Value) -> Result<Raw, Failure> {
    match read_portal(json) {
        None => failure("bad-data"),
        Some(raw) if raw.leaves.is_empty() => failure("empty"),
        Some(raw) => Ok(raw),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(url: &str, body: &str) -> Page {
        Page { url: Url::parse(url).unwrap(), body: body.into() }
    }

    #[test]
    fn choisit_les_cookies_du_portail() {
        let ram = Urls::production();
        for (domain, path) in [("crewaccess.ram.jepphost.com", "/"), (".jepphost.com", "/access"), ("ram.jepphost.com", "/access/")] {
            assert!(ram.takes_cookie(Some(domain), Some(path)), "{domain} {path}");
        }
        for (domain, path) in [("adfs.royalairmaroc.com", "/"), ("autre.ram.jepphost.com", "/"), ("host.com", "/"), ("", "/"), (".jepphost.com", "/acc"), (".jepphost.com", "/admin")] {
            assert!(!ram.takes_cookie(Some(domain), Some(path)), "{domain} {path}");
        }
        assert!(!ram.takes_cookie(None, None));
        let local = Urls { roster: Url::parse("http://127.0.0.1:81/roster").unwrap(), login: ram.login };
        assert!(local.takes_cookie(Some("127.0.0.1"), Some("/")));
        assert!(!local.takes_cookie(Some("0.0.1"), Some("/")));
    }

    #[test]
    fn lit_les_formulaires_du_portail_et_de_la_connexion() {
        let p = page("https://portail.test/a", r#"<BODY Onload="document.forms[0].submit()"><FORM METHOD="POST" ACTION="https://login.test/adfs/ls/"><INPUT TYPE="HIDDEN" NAME="SAMLRequest" VALUE="a+b/&#61;"><INPUT TYPE="HIDDEN" NAME="RelayState" VALUE="r">"#);
        let Step::Relay(f) = read_page(&p) else { panic!() };
        assert_eq!(f.action.as_str(), "https://login.test/adfs/ls/");
        assert_eq!(f.fields, [("SAMLRequest".to_string(), "a+b/=".to_string()), ("RelayState".into(), "r".into())]);

        let p = page("https://login.test/adfs/ls/", r#"<form id="loginForm" action="/adfs/ls/?id=1"><span id="errorText"> Refusé </span><input name="UserName" type="email"><input name="Password" type="password"><input type="checkbox" name="Kmsi" value="true"><input type="hidden" name="AuthMethod" value="FormsAuthentication"></form><form id="options"><input type="hidden" name="AuthMethod"></form>"#);
        let Step::Login { form, error } = read_page(&p) else { panic!() };
        assert_eq!(form.action.as_str(), "https://login.test/adfs/ls/?id=1");
        assert_eq!(form.fields, [("AuthMethod".to_string(), "FormsAuthentication".to_string())]);
        assert_eq!(error.as_deref(), Some("Refusé"));
        assert_eq!(read_page(&page("https://login.test/", "<form><input name=code></form>")), Step::Other);
    }

    #[test]
    fn reconnait_les_adresses_de_confiance() {
        let u = Urls::production();
        for bad in ["http://adfs.royalairmaroc.com/", "https://adfs.royalairmaroc.com.evil.test/", "https://adfs.royalairmaroc.com:444/"] {
            assert!(!u.trusts(&Url::parse(bad).unwrap()), "{bad}");
        }
        assert!(u.is_login(&Url::parse("https://adfs.royalairmaroc.com/adfs/ls/?x=1").unwrap()));
    }

    /// Vraie page RAM, sans identifiants : rien n'est envoyé. `cargo test -- --ignored`
    #[tokio::test]
    #[ignore = "utilise internet"]
    async fn atteint_la_vraie_page_de_connexion() {
        let r = Portal::new(Urls::production()).run(None).await;
        assert_eq!(r.unwrap_err().reason, "no-credentials");
    }
}
