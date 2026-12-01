//! Sequential batches expose verdicts, never raw transport documents or errors.
use super::{PendingAction, argument, build};
use crate::output::Context;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

type Sink = Arc<Mutex<Vec<Value>>>;
fn dispatch(args: Vec<String>, root: &Path, offline: bool, ctx: &Context) -> Result<()> {
    super::super::super::repos::executor::dispatch::run(args, root, offline, ctx)
}

fn verdict(documents: &[Value], succeeded: bool) -> &'static str {
    if !succeeded {
        return "unknown";
    }
    let state = documents.iter().rev().find_map(|doc| doc.get("live_state"));
    match state {
        Some(Value::String(s)) if s == "Revoked" => "needs_login",
        Some(Value::String(s)) if s == "Offline" => "offline",
        Some(Value::Object(s)) if s.contains_key("Active") => "verified",
        Some(Value::Object(s)) if s.contains_key("Unreachable") => "unreachable",
        _ => "unknown",
    }
}

fn check_each(
    accounts: &[String],
    mut check: impl FnMut(&str, Sink) -> Result<()>,
    ctx: &Context,
) -> Result<()> {
    for account in accounts {
        let sink = Sink::default();
        let succeeded = check(account, sink.clone()).is_ok();
        let state = sink
            .lock()
            .map(|docs| verdict(&docs, succeeded))
            .unwrap_or("unknown");
        ctx.emit_json(&json!({"telegram_check":{"account":account,"verdict":state}}))?;
    }
    ctx.emit_json(
        &json!({"telegram_check_all":{"total":accounts.len(),"completed":accounts.len()}}),
    )
}

pub(super) fn check_all(
    accounts: &[String],
    root: &Path,
    offline: bool,
    context: &mut impl FnMut() -> Context,
) -> Result<()> {
    let output = context();
    check_each(
        accounts,
        |account, sink| {
            let args = build(&PendingAction::Status {
                account: argument(account)?.into(),
            })?;
            let private = context().with_json_sink(sink);
            dispatch(args, root, offline, &private)
        },
        &output,
    )
}

pub(super) fn rebind_all(
    repos: &[String],
    account: &str,
    root: &Path,
    offline: bool,
    context: &mut impl FnMut() -> Context,
) -> Result<()> {
    // Validate the entire batch before making the first local mutation.
    let args = repos
        .iter()
        .map(|repo| {
            build(&PendingAction::Rebind {
                repo: argument(repo)?.into(),
                account: argument(account)?.into(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    argument(account)?;
    let mut failed = 0;
    for (repo, args) in repos.iter().zip(args) {
        let private = context().with_json_sink(Sink::default());
        let ok = dispatch(args, root, offline, &private).is_ok();
        failed += usize::from(!ok);
        context().emit_json(&json!({"telegram_rebind":{"repo":repo,"success":ok}}))?;
    }
    context().emit_json(&json!({"telegram_rebind_all":{"total":repos.len(),"failed":failed}}))?;
    ensure!(failed == 0, "one or more repository bindings failed");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batch_continues_and_emits_only_bounded_verdicts() {
        let sink = Sink::default();
        let ctx = Context::from_flags(false, true, None, false, crate::cli::AgentModeArg::Auto)
            .with_json_sink(sink.clone());
        let accounts = [
            "active",
            "failed",
            "revoked",
            "unreachable",
            "offline",
            "unknown",
        ]
        .map(String::from);
        let mut visited = vec![];
        check_each(
            &accounts,
            |account, output| {
                visited.push(account.to_owned());
                let state = match account {
                    "active" => {
                        json!({"Active":{"phone":"SECRET_PHONE","session":"SECRET_SESSION"}})
                    }
                    "revoked" => json!("Revoked"),
                    "unreachable" => json!({"Unreachable":"SECRET_TRANSPORT_ERROR"}),
                    "offline" => json!("Offline"),
                    "failed" => anyhow::bail!("SECRET_ERROR"),
                    _ => Value::Null,
                };
                output.lock().unwrap().push(json!({"live_state":state}));
                Ok(())
            },
            &ctx,
        )
        .unwrap();
        assert_eq!(visited, accounts);
        let docs = sink.lock().unwrap();
        let states: Vec<_> = docs
            .iter()
            .filter_map(|d| d.pointer("/telegram_check/verdict").and_then(Value::as_str))
            .collect();
        assert_eq!(
            states,
            [
                "verified",
                "unknown",
                "needs_login",
                "unreachable",
                "offline",
                "unknown"
            ]
        );
        assert_eq!(
            docs.last().unwrap()["telegram_check_all"],
            json!({"total":6,"completed":6})
        );
        assert!(!serde_json::to_string(&*docs).unwrap().contains("SECRET"));
    }
}
