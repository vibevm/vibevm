//! One-shot prefix switches belong to Vibe, not to the underlying harness.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-076#SYS-USER-USE-PREFIX");

use anyhow::{Result, bail, ensure};
use vibe_core::{
    manifest::{AgyCarrierMode, HarnessTable, Manifest},
    user_config::UserConfig,
};
use vibe_workspace::system_prompt::{
    HarnessKind,
    agy::{
        EffectiveDelivery, resolve_agy_carrier_mode, resolve_effective_delivery, resolve_use_prefix,
    },
};

#[derive(Default)]
pub(crate) struct PrefixFlags {
    use_prefix: Option<bool>,
    carrier: Option<AgyCarrierMode>,
}

pub(crate) fn carrier_arg(value: &str) -> Result<AgyCarrierMode, String> {
    match value {
        "hook" => Ok(AgyCarrierMode::Hook),
        "agent" => Ok(AgyCarrierMode::Agent),
        _ => Err("--agy-carrier expects hook or agent".into()),
    }
}

impl PrefixFlags {
    pub(crate) fn new(
        enable: bool,
        disable: bool,
        carrier: Option<AgyCarrierMode>,
    ) -> Result<Self> {
        ensure!(
            !(enable && disable),
            "--use-prefix conflicts with --no-prefix"
        );
        Ok(Self {
            use_prefix: (enable || disable).then_some(enable),
            carrier,
        })
    }

    pub(super) fn take(rest: &mut Vec<String>) -> Result<Self> {
        let mut args = std::mem::take(rest).into_iter();
        let (mut enable, mut disable, mut carrier) = (false, false, None);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--" => {
                    rest.push(arg);
                    rest.extend(args);
                    break;
                }
                "--use-prefix" => enable = true,
                "--no-prefix" => disable = true,
                s if s.starts_with("--use-prefix=") || s.starts_with("--no-prefix=") => {
                    bail!("prefix switches take no value")
                }
                "--agy-carrier" => {
                    carrier = Some(
                        carrier_arg(&args.next().unwrap_or_default())
                            .map_err(anyhow::Error::msg)?,
                    )
                }
                s if let Some(value) = s.strip_prefix("--agy-carrier=") => {
                    carrier = Some(carrier_arg(value).map_err(anyhow::Error::msg)?)
                }
                _ => rest.push(arg),
            }
        }
        Self::new(enable, disable, carrier)
    }
    pub(crate) fn validate(&self, kind: HarnessKind) -> Result<()> {
        ensure!(
            kind == HarnessKind::Agy || self.carrier.is_none(),
            "--agy-carrier is only valid for agy"
        );
        Ok(())
    }
    pub(crate) fn resolve(&self, kind: HarnessKind, manifest: Option<&Manifest>) -> Result<Policy> {
        self.validate(kind)?;
        let own = UserConfig::load_own()?;
        let project = manifest
            .map(|m| kind.delivery(m))
            .unwrap_or_else(|| HarnessTable::default().delivery(kind.as_str()));
        Ok(Policy {
            kind,
            delivery: resolve_effective_delivery(
                kind,
                project,
                &own.system_prompt,
                self.use_prefix,
            ),
            use_prefix: resolve_use_prefix(kind, &own.system_prompt, self.use_prefix).enabled,
            carrier: resolve_agy_carrier_mode(manifest, &own.system_prompt, self.carrier).0,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Policy {
    kind: HarnessKind,
    pub(crate) delivery: EffectiveDelivery,
    pub(crate) use_prefix: bool,
    pub(crate) carrier: AgyCarrierMode,
}
impl Policy {
    pub(crate) fn read_note(self) -> Option<String> {
        match self.delivery {
            EffectiveDelivery::Launch => None,
            EffectiveDelivery::ReadProject => {
                let detail = match self.kind {
                    HarnessKind::Qwen => {
                        "; QWEN_SYSTEM_IDENTITY_MD is not set (--append-system-prompt is limited to 128 KiB per argument on Linux)"
                    }
                    HarnessKind::OpenCode => "; OPENCODE_CONFIG_CONTENT is not set",
                    _ => "",
                };
                Some(format!(
                    "project delivery = \"read\"; no slot flag is passed{detail}"
                ))
            }
            EffectiveDelivery::ReadUserDisabled(source) => Some(format!(
                "use_prefix disabled ({source:?}); no prefix injected"
            )),
        }
    }
}

pub(crate) fn check_agy_conflict(mode: AgyCarrierMode, args: &[String]) -> Result<()> {
    for flag in vibe_workspace::system_prompt::agy::conflicting_flags(mode) {
        ensure!(
            !args
                .iter()
                .take_while(|a| a.as_str() != "--")
                .any(|a| a == flag || a.starts_with(&format!("{flag}="))),
            "{flag} conflicts with the agy custom agent carrier"
        );
    }
    Ok(())
}
