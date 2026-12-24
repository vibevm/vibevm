#![deny(unsafe_code)]
pub use vibe_mux::daemon::*;
#[cfg(unix)]
pub mod launch;
pub mod service {
    pub use vibe_mux::daemon::service::*;
    pub fn config() -> DaemonConfig {
        DaemonConfig {
            profile: MuxProfile {
                exit_summary,
                declined: DECLINED,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub const DECLINED: &str =
        "Демон прежней версии · агенты целы · обновится, когда они завершатся";
    pub fn exit_summary(n: usize) -> Option<String> {
        (n != 0).then(|| format!("Агенты работают в фоне: {n} · vibe agents ls"))
    }
    pub fn restart_choices(n: usize) -> [String; 2] {
        [
            format!(
                "Перезапустить и остановить {n} {}",
                match (n % 100, n % 10) {
                    (11..=14, _) => "агентов",
                    (_, 1) => "агента",
                    (_, 2..=4) => "агентов",
                    _ => "агентов",
                }
            ),
            "Отложить".into(),
        ]
    }
    pub fn restart_choices_en(n: usize) -> [String; 2] {
        [
            format!(
                "Restart and stop {n} agent{}",
                if n == 1 { "" } else { "s" }
            ),
            "Postpone".into(),
        ]
    }
}
