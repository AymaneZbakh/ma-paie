//! Calcul du salaire. Mêmes formules que l'ancienne page « Ma paie ».
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Role {
    Opl,
    Cdb,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct PosteDefaults {
    pub base: f64,
    pub rate: f64,
    pub special: f64,
}

/// Base, taux horaire et prime spéciale habituels selon le poste et le palier d'ancienneté au poste (0 à 4).
pub fn poste_defaults(role: Role, step: u8) -> PosteDefaults {
    let s = f64::from(step);
    match role {
        Role::Cdb => PosteDefaults { base: 75700.0 + s * 9000.0, rate: 1730.0 + s * 200.0, special: 10000.0 },
        Role::Opl => PosteDefaults { base: 30700.0 + s * 9000.0, rate: 725.0 + s * 100.0, special: 0.0 },
    }
}

/// Taux d'ancienneté compagnie, codes 1 (moins de 2 ans) à 6 (plus de 25 ans).
fn anciennete_rate(code: u8) -> f64 {
    match code {
        2 => 0.05,
        3 => 0.10,
        4 => 0.15,
        5 => 0.20,
        6 => 0.25,
        _ => 0.0,
    }
}

fn ir_mensuel(net: f64) -> f64 {
    match net {
        n if n <= 3333.33 => 0.0,
        n if n <= 5000.0 => 0.10 * n - 333.33,
        n if n <= 6666.66 => 0.20 * n - 833.33,
        n if n <= 8333.33 => 0.30 * n - 1500.0,
        n if n <= 15000.0 => 0.34 * n - 1833.33,
        n => 0.37 * n - 2283.33,
    }
}

fn frais_pro(brut: f64) -> f64 {
    if brut <= 78000.0 / 12.0 { (0.35 * brut).min(30000.0 / 12.0) } else { (0.25 * brut).min(35000.0 / 12.0) }
}

#[derive(Clone, Debug)]
pub struct PayInput {
    pub base: f64,
    pub rate: f64,
    pub special: f64,
    pub frais: f64,
    pub anc: u8,
    pub long_haul: bool,
    pub block_min: i64,
    pub repas: i64,
    pub jf: i64,
    pub conge: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pay {
    pub base: f64,
    #[serde(rename = "baseJF")]
    pub base_jf: f64,
    pub prime_conge: f64,
    pub prime_vol: f64,
    pub prime_speciale: f64,
    pub anciennete: f64,
    pub frais: f64,
    pub repas: f64,
    pub brut: f64,
    pub cnss: f64,
    pub amo: f64,
    pub cimr: f64,
    pub assurances: f64,
    pub cotisations: f64,
    pub ir: f64,
    pub retenues: f64,
    pub net: f64,
}

pub fn compute(p: &PayInput) -> Pay {
    let base_jf = p.base * p.jf as f64 / 30.0;
    let prime_conge = p.conge as f64 * (75.0 - 40.0) * (p.rate / 30.0);
    let prime_vol = (p.block_min - 40 * 60).max(0) as f64 / 60.0 * p.rate;
    // La page d'origine affichait ici un montant plus élevé que celui compté dans le brut.
    let anciennete = p.base * anciennete_rate(p.anc);
    let repas = p.repas as f64 * if p.long_haul { 600.0 } else { 400.0 };

    let imposable = p.base + base_jf + prime_conge + prime_vol + p.special + anciennete + p.frais;
    let brut = imposable + repas;
    let cnss = imposable.min(6000.0) * 0.0448;
    let amo = imposable * 0.0226;
    let cimr = (imposable - p.frais) * 0.06;
    let assurances = imposable * 0.015525 + 5081.88 * 0.0037;
    let cotisations = cnss + amo + cimr + assurances;
    let ir = ir_mensuel(imposable - frais_pro(imposable) - cotisations);
    let retenues = cotisations + ir;
    Pay {
        base: p.base, base_jf, prime_conge, prime_vol, prime_speciale: p.special, anciennete, frais: p.frais, repas,
        brut, cnss, amo, cimr, assurances, cotisations, ir, retenues, net: brut - retenues,
    }
}
