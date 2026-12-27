#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
#[test]
fn projects_catalog_frame() {
    let rows = [
        ("Платформа", Kind::Group),
        ("Шлюз", Kind::Git),
        ("Библиотека", Kind::Git),
        ("Материалы", Kind::Folder),
        ("Выпуск 2.4", Kind::Task),
        ("Документация", Kind::Git),
        ("Инструменты", Kind::Group),
        ("Аналитика", Kind::Git),
        ("Сборка", Kind::Task),
    ]
    .into_iter()
    .map(|(name, kind)| Project::new(&std::path::Path::new("/work").join(name), kind, "local"))
    .collect();
    let mut app = super::super::WorkspaceApp::new(
        super::super::Screen::Projects,
        None,
        ".".into(),
        None,
        true,
    );
    app.lang = UiLang::Ru;
    app.theme = Theme::new(PaletteName::RosePine, Tier::T3);
    app.projects = Projects {
        rows: Some(rows),
        cursor: 1,
        details: Some(Projects::trust(
            &["setup".into(), "check".into()],
            &["deploy".into()],
            app.lang,
        )),
        ..Default::default()
    };
    let area = Rect::new(0, 0, 120, 36);
    let mut b = Buffer::empty(area);
    super::super::shell::draw(area, &mut b, &mut app);
    let frame = ansi(&b);
    let plain: String = b.content.iter().map(|c| c.symbol()).collect();
    for label in [
        "vibevm ▸ Проекты",
        "◆ Группа",
        "⎇ Git",
        "▣ Папка",
        "▤ Папка задачи",
        "▎ Шлюз",
        "setup, check — запуск без подтверждения",
        "deploy — нужна проверка",
        "F10",
    ] {
        assert!(plain.contains(label), "{label}");
    }
    save("07-projects-catalog", &frame);
}
pub(in crate::commands::workspace_tui) fn save(name: &str, text: &str) {
    let Some(dir) = std::env::var_os("VIBE_W4_CAPTURE_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    assert!(dir.is_absolute());
    let path = dir.join(format!("{name}-ru-T3-120x36.ansi"));
    std::fs::write(&path, text).unwrap();
    let render = r#"from PIL import Image,ImageDraw,ImageFont
import re,sys,pathlib
p=pathlib.Path(sys.argv[1]); im=Image.new('RGB',(1200,720),'#191724');d=ImageDraw.Draw(im);font=ImageFont.truetype('DejaVuSansMono.ttf',16)
for y,row in enumerate(p.read_text().splitlines()):
 x=0; fg='#e0def4';bg='#191724'
 for s in re.split(r'(\x1b\[[0-9;]*m)',row):
  if s.startswith('\x1b'):
   codes=list(map(int,s[2:-1].split(';')))
   while codes:
    c=codes.pop(0)
    if c==0:fg='#e0def4';bg='#191724'
    elif c in (38,48) and codes and codes.pop(0)==2:
     color=tuple(codes[:3]);del codes[:3]
     if c==38:fg=color
     else:bg=color
  else:
   for ch in s:
    d.rectangle((x,y*20,x+9,y*20+19),fill=bg);d.text((x,y*20),ch,font=font,fill=fg);x+=10
im.save(p.with_suffix('.png'))"#;
    assert!(
        std::process::Command::new("python3")
            .args(["-I", "-c", render])
            .arg(path)
            .status()
            .unwrap()
            .success()
    );
}

pub(in crate::commands::workspace_tui) fn ansi(buf: &Buffer) -> String {
    use ratatui_crossterm::crossterm::Command;
    let mut text = String::new();
    for row in buf.content.chunks_exact(usize::from(buf.area.width)) {
        let mut previous = None;
        for cell in row {
            let style = (cell.fg, cell.bg, cell.modifier);
            if previous != Some(style) {
                text.push_str("\x1b[0m");
                use ratatui_crossterm::{IntoCrossterm, crossterm::style::SetStyle};
                SetStyle(cell.style().into_crossterm())
                    .write_ansi(&mut text)
                    .unwrap();
                previous = Some(style);
            }
            text.push_str(cell.symbol());
        }
        text.push_str("\x1b[0m\n");
    }
    text
}
