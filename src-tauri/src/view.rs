//! Réglages, et tout ce que l'interface affiche, calculé ici.
use crate::holidays::{calendar, differences, Day, Difference, Holidays};
use crate::library::{label, month_key, months, Library, Month, Source};
use crate::online::Online;
use crate::pay::{compute, poste_defaults, Pay, PayInput, Role};
use crate::roster::{summarize, Activity, Summary};
use chrono::{Datelike, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const FRAIS: f64 = 4200.0;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE", default)]
pub struct PerRole<T> {
    pub opl: T,
    pub cdb: T,
}
impl<T: Copy> PerRole<T> {
    fn get(&self, r: Role) -> T {
        if r == Role::Cdb { self.cdb } else { self.opl }
    }
}

/// Corrections saisies à la main pour un mois.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Own {
    pub block: Option<i64>,
    pub repas: Option<i64>,
    pub jf: Option<i64>,
    pub conge: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `None` : d'après le roster.
    pub role: Option<Role>,
    #[serde(rename = "longHaul")]
    pub long_haul: Option<bool>,
    pub anc: u8,
    pub poste: PerRole<u8>,
    pub rate: PerRole<Option<f64>>,
    pub special: PerRole<Option<f64>>,
    pub frais: Option<f64>,
    pub months: BTreeMap<String, Own>,
    pub holidays: BTreeMap<String, String>,
    /// "light", "dark" ou "auto".
    pub theme: String,
    /// Montants masqués par l'œil de l'iPhone.
    pub hidden: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            role: None, long_haul: None, anc: 1, poste: PerRole::default(), rate: PerRole::default(), special: PerRole::default(),
            frais: None, months: BTreeMap::new(), holidays: BTreeMap::new(), theme: "auto".into(), hidden: false,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthView {
    key: String,
    label: String,
    /// `None` : aucun roster, calcul à la main.
    source: Option<Source>,
    role: Role,
    long_haul: bool,
    usual_rate: f64,
    usual_special: f64,
    auto: Summary,
    value: Summary,
    pay: Pay,
    activities: Vec<Activity>,
}

#[derive(Serialize)]
pub struct Account {
    pub username: String,
    pub rejected: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    settings: Settings,
    account: Option<Account>,
    synced_at: Option<i64>,
    today: String,
    usual_frais: f64,
    holidays: Vec<Day>,
    /// Dernière vérification en ligne des jours fériés, et ce qui diffère.
    checked_at: Option<i64>,
    differences: Vec<Difference>,
    months: Vec<MonthView>,
}

fn month_view(m: Month, source: Option<Source>, s: &Settings, h: &Holidays) -> MonthView {
    let role = s.role.unwrap_or(if m.rank.as_deref() == Some("CDB") { Role::Cdb } else { Role::Opl });
    let long_haul = s.long_haul.unwrap_or(m.long_haul);
    let usual = poste_defaults(role, s.poste.get(role).min(4));
    let auto = summarize(&m.activities, h);
    let own = s.months.get(&m.key).cloned().unwrap_or_default();
    let value = Summary {
        block_min: own.block.unwrap_or(auto.block_min),
        repas: own.repas.unwrap_or(auto.repas),
        jf: own.jf.unwrap_or(auto.jf),
        conge: own.conge.unwrap_or(auto.conge),
    };
    let pay = compute(&PayInput {
        base: usual.base,
        rate: s.rate.get(role).unwrap_or(usual.rate),
        special: s.special.get(role).unwrap_or(usual.special),
        frais: s.frais.unwrap_or(FRAIS),
        anc: s.anc, long_haul, block_min: value.block_min, repas: value.repas, jf: value.jf, conge: value.conge,
    });
    MonthView {
        label: label(&m.key), key: m.key, source, role, long_haul, usual_rate: usual.rate, usual_special: usual.special,
        auto, value, pay, activities: m.activities,
    }
}

pub fn build(settings: Settings, library: &Library, account: Option<Account>, online: Option<&Online>) -> View {
    let h = Holidays::with(&settings.holidays, online);
    let now = Utc::now();
    let today = month_key(now);
    let mut list: Vec<_> = months(library, &h).into_iter().map(|m| { let s = m.source; month_view(m, Some(s), &settings, &h) }).collect();
    if list.is_empty() {
        let empty = Month { key: today.clone(), source: Source::Portal, rank: None, long_haul: false, activities: vec![] };
        list.push(month_view(empty, None, &settings, &h));
    }
    let mut holidays = calendar(&settings.holidays, online, now.year() + 1);
    holidays.retain(|d| d.year >= now.year() - 1);
    View {
        differences: online.map(|o| differences(&holidays, o)).unwrap_or_default(),
        checked_at: online.map(|o| o.checked_at),
        holidays,
        synced_at: library.portal.as_ref().map(|p| p.synced_at),
        usual_frais: FRAIS, months: list, today, account, settings,
    }
}
