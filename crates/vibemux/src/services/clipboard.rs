use vibe_mux::model::MuxState;

/// Borrow the authoritative buffers so changes are visible to mux clients.
pub struct ClipboardShelf<'a>(pub &'a mut MuxState);
impl ClipboardShelf<'_> {
    pub fn snapshot(
        model: &vibe_mux::protocol::ModelSnapshot,
    ) -> impl Iterator<Item = String> + '_ {
        model.paste_buffers.iter().map(|(name, data)| {
            format!(
                "{} ({} bytes)",
                name.replace(char::is_control, " "),
                data.len()
            )
        })
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.paste_buffers.keys().map(String::as_str)
    }
    pub fn put(&mut self, name: String, data: Vec<u8>) {
        self.0.paste_buffers.insert(name, data);
    }
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.0.paste_buffers.get(name).map(Vec::as_slice)
    }
    pub fn remove(&mut self, name: &str) -> Option<Vec<u8>> {
        self.0.paste_buffers.remove(name)
    }
}
