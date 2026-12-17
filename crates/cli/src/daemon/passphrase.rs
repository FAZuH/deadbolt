//! Changing this device's passphrase: rewraps the sealed key slot and locks.

use anyhow::{Result, bail};
use zeroize::Zeroizing;

use super::{Daemon, ErrorCode};
use crate::lock;
use crate::protocol::{PassphraseStrength, passphrase_strength};

impl Daemon {
    /// Rewraps this device's passphrase slot from `current` to `new` and locks
    /// the store on success. Works locked or unlocked; a wrong `current`
    /// changes nothing, and when the passphrase changes the quick unlock slot
    /// is deleted and reported cleared.
    pub(super) async fn change_passphrase(
        &self,
        current: Zeroizing<String>,
        new: Zeroizing<String>,
    ) -> Result<()> {
        if new.is_empty() {
            bail!("the passphrase cannot be empty");
        }
        if passphrase_strength(&new) == PassphraseStrength::TooShort {
            bail!("a passphrase is at least 8 characters");
        }
        self.cancel_biometric_prompt();
        let transition = self.transition.lock().await;
        self.close_quarantined(&transition).await;
        self.settle_activity(true);
        *lock(&self.biometric_cooldown_until) = None;

        let changed = current.as_bytes() != new.as_bytes();
        let params = self.kdf;
        let open = {
            let guard = lock(&self.session);
            match guard.as_ref() {
                None => None,
                Some(session) => {
                    session.ensure_usable()?;
                    Some(session.store.clone())
                }
            }
        };
        let outcome = if let Some(store) = open {
            let turn = self.guesses.turn()?;
            let outcome = tokio::task::spawn_blocking(move || -> Result<()> {
                store.change_passphrase_with_params(current.as_bytes(), new.as_bytes(), params)?;
                Ok(())
            })
            .await?;
            match &outcome {
                Ok(()) => turn.settle(true),
                Err(error) if super::wrong_passphrase(error) => turn.settle(false),
                Err(_) => drop(turn),
            }
            outcome
        } else {
            if !super::set_up(&self.paths.data) {
                return Err(super::fail(
                    ErrorCode::NotInitialized,
                    "this device is not set up; run `deadbolt init` or `deadbolt join`",
                ));
            }
            let dir = self.paths.data.clone();
            let turn = self.guesses.turn()?;
            let outcome = tokio::task::spawn_blocking(move || -> Result<()> {
                super::migrate_first(&dir, current.as_bytes(), params)?;
                let store = crate::disk::unlock(&dir, current.as_bytes())?;
                store.change_passphrase_with_params(current.as_bytes(), new.as_bytes(), params)?;
                Ok(())
            })
            .await?;
            match &outcome {
                Ok(()) => turn.settle(true),
                Err(error) if super::wrong_passphrase(error) => turn.settle(false),
                Err(_) => drop(turn),
            }
            outcome
        };
        outcome?;

        let cleared = if changed {
            self.clear_enrolled_slot().await
        } else {
            Ok(())
        };
        self.interrupt_op();
        self.close_session(&transition).await;
        self.cancel_biometric_prompt();
        cleared
    }
}
