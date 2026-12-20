#![deny(unsafe_code)]
use crate::commands::tree::tui::{settings::page_prefs::IconSet, theme::Tier};

/// Indexed by meaning, not by glyph: simple fonts can omit an icon entirely.
macro_rules! glyphs {
 ($($field:ident: $full:literal,$simple:literal,$wide:literal,$ascii:literal;)+)=>{
 #[derive(Clone,Copy,Debug)]
 pub(crate) struct ChromeGlyphs {pub mono:bool,$(pub $field:&'static str),+}
 impl ChromeGlyphs {
 pub fn for_config(tier:Tier,icons:IconSet,wide_ambiguous:bool)->Self {
 let mono=tier==Tier::T0;
 let select=|full,simple,wide,ascii|if mono {ascii}else if wide_ambiguous {wide}else if icons==IconSet::Simple {simple}else{full};
 Self{mono,$($field:select($full,$simple,$wide,$ascii)),+}
 }
 }
 };
}
glyphs! {
 // Full, simple, wide-ambiguous, T0.
 list:"▾","▼","v","v"; up:"▴","▲","^","^"; left:"◂","◄","<","<";right:"▸","►",">",">";
 locked:"◆","■","[=]","[=]"; unlocked:"◇","□","[ ]","[ ]";
 edge_left:"├","├","+","+";edge_right:"┤","┤","+","+";
 handle_left:"▐","▐","|","|";handle_right:"▌","▌","|","|";
 margin_left:"▕","|","|","|";margin_right:"▏","|","|","|";
 tick:"╷","|","|","|";bullet:"▼","▼","v","v";item_text:"▲","▲","^","^";
 table_column:"┼","┼","+","+";manual_wrap:"╎","|","|","|";indent_level:"┊","|","|","|";
 divider:"│","│","|","|";slider:"━","─","-","-";thumb:"●","■","o","o";
 all_commands:"⋯","...","...","...";overflow:"»","»",">>",">>";
 split:"◩","","","";table:"⊞","","","";outdent:"⇤","<|","<|","<|";indent:"⇥","|>","|>","|>";
 undo:"↶","","","";redo:"↷","","","";find:"⌕","","","";checked:"✓","■","x","x";unchecked:"☐","□","_","_";
 space:"·","·","∙","";nbsp:"°","°","◦","";tab:"→","→",">","";
 paragraph:"¶","¶","$","$";line_end:"↵","↵","↵","$";soft_hyphen:"¬","¬","¬","";
 zero_width:"¦","¦","¦","";bidi:"⇄","⇄","⇄","!";continuation:"↳","↳","↳","\\";
 overflow_left:"‹","‹","‹","<";overflow_right:"›","›","›",">";
}

pub(super) fn ascii_chrome(text: &str) -> String {
    text.replace("—", "-")
        .replace("…", "...")
        .replace("·", "|")
        .replace("←", "Left")
        .replace("→", "Right")
        .replace("↑", "Up")
        .replace("↓", "Down")
        .replace(['«', '»'], "\"")
}
