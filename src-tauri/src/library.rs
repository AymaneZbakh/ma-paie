//! Le classeur des rosters : fusion des synchronisations successives et découpage par mois.
use crate::holidays::Holidays;
use crate::pdf::{parse_pdf, Word};
use crate::roster::{parse_portal, Activity, Parsed, Raw, Time};
use chrono::{DateTime, Datelike};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PortalCopy {
    pub raw: Raw,
    pub synced_at: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfCopy {
    pub words: Vec<Word>,
    pub imported_at: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Library {
    pub portal: Option<PortalCopy>,
    #[serde(default)]
    pub pdfs: Vec<PdfCopy>,
}

/// Le portail peut ne renvoyer qu'une fenêtre glissante : le nouveau roster remplace tout à partir de sa première
/// activité, et ce qui la précède est conservé pour que le début du mois ne disparaisse pas.
/// `keep_after` garde aussi ce qui suit sa dernière activité (fichier d'un mois passé importé à la main).
pub fn merge(old: Option<&Raw>, fresh: Raw, keep_after: bool) -> Raw {
    let Some(old) = old.filter(|o| o.crew_id == fresh.crew_id) else { return fresh };
    let (Some(from), Some(to)) = (fresh.leaves.iter().map(|l| l.start).min(), fresh.leaves.iter().map(|l| l.start).max()) else {
        return old.clone();
    };
    let before = old.leaves.iter().filter(|l| l.start < from).cloned();
    let after = old.leaves.iter().filter(|l| keep_after && l.start > to).cloned();
    Raw { crew_id: fresh.crew_id, leaves: before.chain(fresh.leaves).chain(after).collect() }
}

pub fn month_key(t: Time) -> String {
    format!("{}-{:02}", t.year(), t.month())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Portal,
    Pdf,
}

#[derive(Clone, Debug)]
pub struct Month {
    pub key: String,
    pub source: Source,
    pub rank: Option<String>,
    pub long_haul: bool,
    pub activities: Vec<Activity>,
}

fn by_month(p: Parsed) -> BTreeMap<String, Vec<Activity>> {
    let mut map: BTreeMap<String, Vec<Activity>> = BTreeMap::new();
    for a in p.activities {
        map.entry(month_key(a.start)).or_default().push(a);
    }
    for list in map.values_mut() {
        list.sort_by_key(|a| a.start);
    }
    map
}

/// Mois principal d'un PDF : celui qui a le plus d'activités (la page déborde sur les mois voisins).
pub fn main_month(p: Parsed) -> Option<String> {
    by_month(p).into_iter().max_by_key(|(_, l)| l.len()).map(|(k, _)| k)
}

/// Du plus ancien au plus récent. Pour un même mois, la source la plus récente gagne ;
/// un PDF ne sert pour un mois voisin que s'il est seul à le couvrir.
pub fn months(lib: &Library, h: &Holidays) -> Vec<Month> {
    let mut best: BTreeMap<String, (i64, Month)> = BTreeMap::new();
    let mut add = |source, p: Parsed, at: i64, main: Option<String>| {
        let (rank, long_haul) = (p.rank.clone(), p.long_haul());
        for (key, activities) in by_month(p) {
            let weight = if main.as_ref().is_some_and(|m| *m != key) { 0 } else { at };
            if best.get(&key).is_none_or(|(w, _)| *w < weight) {
                best.insert(key.clone(), (weight, Month { key, source, rank: rank.clone(), long_haul, activities }));
            }
        }
    };
    if let Some(p) = &lib.portal {
        add(Source::Portal, parse_portal(&p.raw, h), p.synced_at, None);
    }
    for pdf in &lib.pdfs {
        if let Some(p) = parse_pdf(&pdf.words, h) {
            let main = main_month(p.clone());
            add(Source::Pdf, p, pdf.imported_at, main);
        }
    }
    best.into_values().map(|(_, m)| m).collect()
}

pub fn label(key: &str) -> String {
    const NAMES: [&str; 12] = ["Janvier", "Février", "Mars", "Avril", "Mai", "Juin", "Juillet", "Août", "Septembre", "Octobre", "Novembre", "Décembre"];
    let month: usize = key.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    format!("{} {}", NAMES[(month.clamp(1, 12)) - 1], &key[..4])
}

pub fn now_ms() -> i64 {
    DateTime::timestamp_millis(&chrono::Utc::now())
}
