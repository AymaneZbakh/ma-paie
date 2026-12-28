//! Fichiers de l'app dans le dossier utilisateur. Sur PC, les identifiants sont chiffrés par Windows (DPAPI) :
//! seul ce compte Windows, sur ce PC, peut les relire. Sur iPhone, ils sont dans le Trousseau, sur cet appareil seulement.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

pub struct Store {
    dir: PathBuf,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Credentials {
    pub username: String,
    pub password: String,
    /// Refusés par RAM : ne plus les envoyer tant qu'ils n'ont pas été corrigés.
    #[serde(skip)]
    pub rejected: bool,
}

#[derive(Serialize, Deserialize)]
struct Sealed {
    secret: String,
    rejected: bool,
}

impl Store {
    pub fn new(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    /// Fichier absent ou illisible : `None`.
    pub fn read<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_slice(&fs::read(self.dir.join(name)).ok()?).ok()
    }

    /// Écrit à côté puis renomme : une coupure ne laisse jamais un fichier à moitié écrit.
    pub fn write<T: Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        let tmp = self.dir.join(format!("{name}.tmp"));
        fs::write(&tmp, serde_json::to_vec(value)?)?;
        fs::rename(tmp, self.dir.join(name))
    }

    pub fn credentials(&self) -> Option<Credentials> {
        let sealed: Sealed = self.read("compte.json")?;
        let plain = vault::open(&STANDARD.decode(sealed.secret).ok()?)?;
        let c: Credentials = serde_json::from_slice(&plain).ok()?;
        Some(Credentials { rejected: sealed.rejected, ..c })
    }

    pub fn set_credentials(&self, c: &Credentials) -> io::Result<()> {
        let secret = vault::seal(&serde_json::to_vec(c)?).ok_or_else(io::Error::last_os_error)?;
        self.write("compte.json", &Sealed { secret: STANDARD.encode(secret), rejected: c.rejected })
    }

    pub fn forget_credentials(&self) -> io::Result<()> {
        vault::forget();
        match fs::remove_file(self.dir.join("compte.json")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(windows)]
mod vault {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() }
    }

    /// Copie le résultat puis libère la mémoire allouée par Windows.
    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        v
    }

    pub fn forget() {}

    pub fn seal(data: &[u8]) -> Option<Vec<u8>> {
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
        // SAFETY: les tampons vivent pendant l'appel ; `out` n'est lu qu'en cas de succès.
        unsafe { (CryptProtectData(&blob(data), null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) != 0).then(|| take(out)) }
    }

    pub fn open(data: &[u8]) -> Option<Vec<u8>> {
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
        // SAFETY: comme ci-dessus.
        unsafe { (CryptUnprotectData(&blob(data), null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) != 0).then(|| take(out)) }
    }
}

/// Le secret reste dans le Trousseau : `compte.json` dit seulement qu'il existe.
#[cfg(target_os = "ios")]
mod vault {
    use security_framework::access_control::{ProtectionMode, SecAccessControl};
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password_options};
    use security_framework::passwords_options::PasswordOptions;
    const PLACE: (&str, &str) = ("ma.paie.app", "compte");

    pub fn forget() {
        let _ = delete_generic_password(PLACE.0, PLACE.1);
    }

    pub fn seal(data: &[u8]) -> Option<Vec<u8>> {
        forget();
        let mut options = PasswordOptions::new_generic_password(PLACE.0, PLACE.1);
        // Lisible téléphone déverrouillé, jamais copié dans iCloud ni dans une sauvegarde.
        options.set_access_control(SecAccessControl::create_with_protection(Some(ProtectionMode::AccessibleWhenUnlockedThisDeviceOnly), 0).ok()?);
        set_generic_password_options(data, options).ok()?;
        Some(vec![])
    }

    pub fn open(_: &[u8]) -> Option<Vec<u8>> {
        get_generic_password(PLACE.0, PLACE.1).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiants_chiffres_et_relus() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::new(dir.path().into()).unwrap();
        assert!(s.credentials().is_none());
        let c = Credentials { username: "pilote@exemple.test".into(), password: "é\"secret'\\".into(), rejected: false };
        s.set_credentials(&c).unwrap();
        let file = fs::read_to_string(dir.path().join("compte.json")).unwrap();
        assert!(!file.contains("pilote") && !file.contains("secret'"));
        assert_eq!(s.credentials().unwrap().password, c.password);
        s.set_credentials(&Credentials { rejected: true, ..c }).unwrap();
        assert!(s.credentials().unwrap().rejected);
        s.forget_credentials().unwrap();
        s.forget_credentials().unwrap();
        assert!(s.credentials().is_none());
        fs::write(dir.path().join("compte.json"), "{abîmé").unwrap();
        assert!(s.credentials().is_none());
    }
}
