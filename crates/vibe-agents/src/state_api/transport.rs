#![deny(unsafe_code)]
pub use vibe_mux::ipc::*;
#[derive(Clone, Copy)]
pub enum Pool {
    Short,
    Wait,
    Ask,
    Browser,
    AgentWait,
}
#[derive(Default)]
pub struct Limits(std::sync::Mutex<[usize; 5]>);
pub struct Permit<'a>(&'a Limits, usize);
impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.0.0.lock().unwrap()[self.1] -= 1
    }
}
impl Limits {
    pub fn acquire(&self, p: Pool) -> Result<Permit<'_>, super::rpc::Code> {
        let mut a = self.0.lock().unwrap();
        let i = p as usize;
        a[i] += 1;
        if a[4] > 16
            || a[..4].iter().sum::<usize>() > 32
            || a[1..4].iter().sum::<usize>() > 16
            || a[2] > 8
            || a[3] > 8
            || a[2] + a[3] > 12
        {
            a[i] -= 1;
            return Err("host_overloaded");
        }
        Ok(Permit(self, i))
    }
}
