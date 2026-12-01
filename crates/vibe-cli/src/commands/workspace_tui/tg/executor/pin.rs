//! PINs stay in memory and go directly to the local, identity-bound keyring API.
use crate::output::Context;
use anyhow::{Result, ensure};
use vibe_registry::spot::accounts::AccountManager;

fn update(manager: &AccountManager, account: &str, current: &str, pin: Option<&str>) -> Result<()> {
    ensure!(
        !account.is_empty() && account != "default",
        "explicit account identity required"
    );
    ensure!(
        manager
            .list_accounts()?
            .iter()
            .any(|a| a.account_id == account),
        "account identity no longer exists"
    );
    let pinned = manager.resolve_account_for_op(Some(account))?;
    ensure!(pinned.account_id == account, "account identity changed");
    if manager.has_write_pin(account)? {
        ensure!(
            manager.verify_write_pin(account, current)?,
            "incorrect current PIN"
        );
    }
    if let Some(pin) = pin {
        ensure!(
            pin.chars().count() >= 4 && !pin.chars().any(char::is_control),
            "invalid new PIN"
        );
        manager.set_write_pin(account, pin)?;
    } else {
        manager.clear_write_pin(account)?;
    }
    Ok(())
}

pub(super) fn change(account: &str, current: &str, pin: Option<&str>, ctx: &Context) -> Result<()> {
    ensure!(ctx.is_json(), "PIN changes require structured output");
    // Never propagate storage errors, which can embed sensitive keyring content.
    let result = (|| {
        let settings = crate::commands::secrets::admitted_settings()?;
        let manager = crate::commands::tg::account_manager(&settings);
        update(&manager, account, current, pin)
    })();
    result.map_err(|_: anyhow::Error| {
        anyhow::anyhow!("PIN change failed; verify the account and current PIN")
    })?;
    ctx.emit_json(
        &serde_json::json!({"telegram_pin":{"account":account,"write_pin_enabled":pin.is_some()}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_registry::spot::{
        accounts::{FileMockOsKeyring, LoginPrompt, SpotAccountError},
        transport::MockTelegramServer,
    };
    struct Prompt;
    impl LoginPrompt for Prompt {
        fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
            Ok(Some("+501".into()))
        }
        fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
            Ok(Some("111".into()))
        }
        fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
            Ok(None)
        }
    }
    #[test]
    fn current_pin_is_required_for_change_and_clear_without_identity_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let server = MockTelegramServer::new();
        server.add_user("u", "+501", "Demo", "111", None).unwrap();
        let manager = AccountManager::from_settings_dir(dir.path()).with_keyring(
            std::sync::Arc::new(FileMockOsKeyring::new(dir.path().join("test-keyring.json"))),
        );
        let p = manager
            .login_interactive(Some("work"), &mut Prompt, &server)
            .unwrap();
        update(&manager, &p.account_id, "", Some("SECRET_OLD")).unwrap();
        for new in [Some("SECRET_NEW"), None] {
            let error = update(&manager, &p.account_id, "SECRET_WRONG", new).unwrap_err();
            assert!(!format!("{error:?}").contains("SECRET"));
            assert!(
                manager
                    .verify_write_pin(&p.account_id, "SECRET_OLD")
                    .unwrap()
            );
        }
        for invalid in ["default", "work", "missing", ""] {
            assert!(update(&manager, invalid, "SECRET_OLD", None).is_err());
            assert!(manager.has_write_pin(&p.account_id).unwrap());
        }
        assert!(update(&manager, &p.account_id, "SECRET_OLD", Some("123")).is_err());
        update(&manager, &p.account_id, "SECRET_OLD", Some("SECRET_NEW")).unwrap();
        assert!(
            manager
                .verify_write_pin(&p.account_id, "SECRET_NEW")
                .unwrap()
        );
        update(&manager, &p.account_id, "SECRET_NEW", None).unwrap();
        assert!(!manager.has_write_pin(&p.account_id).unwrap());
    }
}
