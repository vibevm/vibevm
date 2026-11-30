//! Render the scan target only as modules; never print the bearer URI itself.
use super::tg_i18n::tr;
use anyhow::Result;
use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use vibe_registry::spot::accounts::{QrLoginPrompt, SpotAccountError};
pub(crate) fn render_qr_half_blocks(data: &str) -> Result<String> {
    let code = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::L)?;
    let n = code.width() + 4;
    let light = |x: usize, y: usize| {
        x < 2 || y < 2 || x >= n - 2 || y >= n - 2 || code[(x - 2, y - 2)] == qrcode::Color::Light
    };
    let mut out = String::new();
    for y in (0..n).step_by(2) {
        for x in 0..n {
            out.push(match (light(x, y), light(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        out.push('\n');
    }
    Ok(out)
}
pub(super) struct TerminalQrLoginPrompt {
    cancel: Arc<AtomicBool>,
    signal: signal_hook::SigId,
}
impl TerminalQrLoginPrompt {
    pub(super) fn new() -> Result<Self, SpotAccountError> {
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = signal_hook::flag::register(signal_hook::consts::SIGINT, cancel.clone())
            .map_err(|_| SpotAccountError::Storage("cannot install cancellation handler".into()))?;
        Ok(Self { cancel, signal })
    }
}
impl Drop for TerminalQrLoginPrompt {
    fn drop(&mut self) {
        signal_hook::low_level::unregister(self.signal);
    }
}
impl QrLoginPrompt for TerminalQrLoginPrompt {
    fn show_qr_code(
        &mut self,
        uri: &str,
        _expires: i64,
        refreshed: bool,
    ) -> Result<(), SpotAccountError> {
        let code = render_qr_half_blocks(uri)
            .map_err(|_| SpotAccountError::Storage("unable to render login QR".into()))?;
        crate::commands::tg_progress::input(|| {
            let mut err = io::stderr().lock();
            writeln!(err,"{}{}\n{code}",if refreshed{tr("Updated code. ","Код обновлён. ")}else{""},tr("Open Telegram → Settings → Devices → Link Desktop Device. Scan this code for your own login only. Ctrl-C cancels.","Откройте Telegram → Настройки → Устройства → Подключить устройство. Сканируйте код только для входа в свою учётную запись. Ctrl-C — отмена.")).map_err(|_|SpotAccountError::Cancelled)
        })
    }
    fn wait_poll_or_cancelled(&mut self) -> Result<bool, SpotAccountError> {
        for _ in 0..15 {
            if self.cancel.load(Ordering::Relaxed) {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(!self.cancel.load(Ordering::Relaxed))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        use vibe_registry::spot::accounts::LoginPrompt;
        super::tg::StdinLoginPrompt::new().prompt_2fa_password()
    }
}
