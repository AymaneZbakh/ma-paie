//! Face ID (ou Touch ID, ou à défaut le code de l'iPhone) avant de réafficher les montants.
use block2::RcBlock;
use objc2::{rc::Retained, runtime::Bool};
use objc2_foundation::{NSError, NSString};
use objc2_local_authentication::{LAContext, LAError, LAPolicy};
use tauri::async_runtime::{channel, Receiver};

/// La réponse d'iOS arrive sur un autre fil : elle passe par ce canal.
fn ask() -> Receiver<bool> {
    let (tx, rx) = channel(1);
    let context: Retained<LAContext> = unsafe { LAContext::new() };
    let kept = context.clone(); // la demande s'annule si le contexte disparaît avant la réponse
    let reply = RcBlock::new(move |ok: Bool, error: *mut NSError| {
        let _ = &kept;
        // iPhone sans code : il n'y a rien à demander.
        let open = unsafe { error.as_ref() }.is_some_and(|e| e.code() == LAError::PasscodeNotSet.0);
        let _ = tx.try_send(ok.as_bool() || open);
    });
    unsafe { context.evaluatePolicy_localizedReason_reply(LAPolicy::DeviceOwnerAuthentication, &NSString::from_str("Afficher vos montants"), &reply) };
    rx
}

pub async fn unlock() -> bool {
    if crate::app::dev("MA_PAIE_SANS_FACE_ID").is_some() {
        return true; // réservé aux tests en simulateur, où personne ne peut répondre
    }
    let mut answer = ask();
    answer.recv().await.unwrap_or(false)
}
