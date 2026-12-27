#![deny(unsafe_code)]
use super::{Stage, menu::Quick};
fn bounded(s: &str, n: usize) -> String {
    let mut remaining = n;
    let s = s
        .chars()
        .take_while(|c| {
            if let Some(r) = remaining.checked_sub(c.len_utf16()) {
                remaining = r;
                true
            } else {
                false
            }
        })
        .collect::<String>();
    s.trim_end().into()
}
impl Stage {
    pub fn save_command(&mut self, mut q: Quick) -> Result<(), &'static str> {
        q.id = bounded(&q.id, 80);
        q.label = bounded(&q.label, 80);
        q.text = bounded(&q.text, 4000);
        if q.id.is_empty()
            || q.label.trim().is_empty()
            || q.text.trim().is_empty()
            || q.text.contains(['\x1b', '\0'])
        {
            return Err("Incomplete terminal command");
        }
        let mut list = self.commands.clone();
        if let Some(existing) = list.iter_mut().find(|r| r.id == q.id) {
            *existing = q
        } else {
            list.push(q)
        }
        if serde_json::to_vec(&list)
            .map_err(|_| "Invalid terminal command")?
            .len()
            > 4_063_232
        {
            return Err("Command list exceeds 4063232 bytes");
        }
        self.commands = list;
        Ok(())
    }
    pub fn move_command(&mut self, id: &str, to: usize) -> bool {
        if to >= self.commands.len() {
            return false;
        }
        let Some(i) = self.commands.iter().position(|q| q.id == id) else {
            return false;
        };
        let q = self.commands.remove(i);
        self.commands.insert(to, q);
        true
    }
    pub fn remove_command(&mut self, id: &str) {
        self.commands.retain(|q| q.id != id)
    }
    pub fn find_commands<'a>(
        &'a self,
        project: &'a str,
        query: &str,
    ) -> impl Iterator<Item = &'a Quick> {
        let needle = vibe_safefs::identity_key(query);
        self.commands.iter().filter(move |q| {
            q.project.as_deref().is_none_or(|p| p == project)
                && vibe_safefs::identity_key(&format!("{} {}", q.label, q.text)).contains(&needle)
        })
    }
}
#[test]
fn bounds_and_scope() {
    let mut stage = Stage::default();
    for id in ["one", "two", "one"] {
        stage
            .save_command(Quick {
                id: id.into(),
                project: Some("p".into()),
                label: "list".into(),
                text: format!("{}🧑", "x".repeat(3999)),
                enter: true,
            })
            .unwrap()
    }
    assert_eq!(stage.commands.len(), 2);
    assert_eq!(stage.commands[0].text.len(), 3999);
    assert!(stage.move_command("one", 1));
    assert_eq!(stage.find_commands("p", "LIST").count(), 2);
    assert_eq!(stage.find_commands("q", "").count(), 0);
    stage.remove_command("two");
    assert_eq!(stage.commands.len(), 1)
}

#[test]
fn multiline_shell_command_is_separated() {
    let session = super::Session {
        shell: true,
        terminal: Some(std::sync::Arc::new(std::sync::Mutex::new(
            vibe_agents::term::Terminal::new(80, 24, 100),
        ))),
        ..Default::default()
    };
    let q = Quick {
        id: "check".into(),
        label: "check".into(),
        project: None,
        text: "one\r\ntwo\nthree".into(),
        enter: true,
    };
    assert_eq!(q.bytes(&session).unwrap(), b"one; two; three\r");
}
