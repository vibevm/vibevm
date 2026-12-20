#![deny(unsafe_code)]

use super::*;
use std::collections::BTreeMap;

// Audited input routes, not presentation order. One section per focus, with
// aliases separated by commas and successive strokes separated by a space.
// The unbound marker denotes an action available only through the menu.
const ROUTES: &str = r#"
[editor.shell vibe.editor.shell]
goto.open F5
goto.next Alt+PageDown
goto.prev Alt+PageUp
markup.less Alt+-
markup.more Alt+=
[everywhere core]
cycle 1,Alt+1
return Alt+Backspace
next F4
containing Alt+W
screen.projects Shift+1
screen.bookmarks Shift+2
screen.contributions Shift+3
screen.files 2,Alt+2
screen.commit 3,Alt+3
screen.log 4,Alt+4
screen.worktrees 5,Alt+5
screen.branches 6,Alt+6
screen.tree 7,Alt+7
screen.repos 8,Alt+8
screen.network 9,Alt+9
screen.settings 0,Alt+0
search F1,Ctrl+P,Ctrl+Shift+P,DoubleShift
shortcuts ?
settings F9
zen F11,Ctrl+Shift+Z,Alt+Z,Alt+Shift+Z
commit Ctrl+K
subshell Ctrl+O
cache C
back Ctrl+W
quit q,F10
[everywhere.project core]
picker Ctrl+O
[files vibe.files]
compare.branch Alt+B
compare.revision Alt+R
up Up,k
down Down,j
first Home
last End
page.up PageUp
page.down PageDown
open Enter
parent Backspace,Ctrl+PageUp
home ~
pane Tab
swap Ctrl+U
sync Alt+I
opposite Alt+O
back Alt+Y
forward Alt+U
history Alt+H
history.other Alt+Shift+H
hotlist Ctrl+\
project o
worktree w
more Alt+>
less Alt+<
view.mode Alt+T
hidden .
refresh Ctrl+R
filter /
quick Alt+S,Ctrl+S
find Alt+?
mark Space,Insert,Ctrl+T
select +
unselect -
invert *
size Ctrl+Space
view F3
edit F4
new Shift+F4
copy F5
move F6
rename Shift+F6
mkdir F7
delete F8,Shift+Delete
user F2
menu F9
command :
append Alt+Enter
diff d
compare =
dual f
agent a
preview Ctrl+X q
info Ctrl+X i
chmod Ctrl+X c
symlink Ctrl+X s
link Ctrl+X l
panelize Ctrl+X !
quick.compare Ctrl+X d
size.compare Ctrl+X z
hash.compare Ctrl+X D
quit F10,q
[files.viewer vibe.files.viewer]
up Up
down Down
page.up PageUp
page.down PageDown
goto F5
find F7,/
next n
prev N
wrap F2
hex F4
lines F8
close F3,F10,Esc,q
[files.diff vibe.files.diff]
up Up
down Down
page.up PageUp
page.down PageDown
first Home
last End
next n,F7
prev p,F6
mode f,F2
close Esc,F10,q
[files.archive vibe.files.archive]
up Up
down Down
open Enter
view F3
extract F5
close Esc,F10
[files.find vibe.files.find]
up Up
down Down
field Tab,BackTab
search F7
open Enter
view F3
edit F4
panel F5
close Esc,F10
[files.panelize vibe.files.panelize]
run Enter
save s
delete Delete
[commit vibe.commit]
up Up
down Down
page.up PageUp
page.down PageDown
first Home
last End
collapse Left
expand Right
next Tab
prev BackTab
back Esc
message Ctrl+K
history Alt+H
files F4
commit Ctrl+S,Ctrl+Enter
push Ctrl+Shift+K
amend Alt+M
menu F2,F9
refresh Ctrl+R
undo Ctrl+Z
shelve Alt+S
rollback F8
view v
group g
mode.switch Alt+I
mark Space,Insert
all a
clear n
filter /
list F7
move F6
info i
resolve Enter
[commit.staging vibe.commit]
stage Space
stage.all a
unstage.all n
[commit.diff.staging vibe.commit.diff]
stage Space
[commit.tree_diff vibe.commit]
file.next Alt+Down,Shift+J
file.prev Alt+Up,Shift+K
[commit.diff vibe.commit]
secrets r
[commit.diff vibe.commit.diff]
up Up
down Down
page.up PageUp
page.down PageDown
prev [,Shift+F7
next ],F7
mark Space
hunk.expand s
range.toggle Shift+V
range.up Shift+Up
range.down Shift+Down
zoom f
[diff vibe.diff]
up Up,k
down Down,j
page.up PageUp
page.down PageDown
first Home
last End
pan.left Left,h
pan.right Right,l
mode.toggle v
word-diff.toggle w
whitespace.cycle Shift+W
fold.toggle z,Enter
fold.all Shift+Z
context.more +
context.less -
hunk.next ],F7
hunk.prev [,Shift+F7
file.next Alt+Down,Shift+J
file.prev Alt+Up,Shift+K
edit e
external Alt+D
revert.hunk u
revert.lines Shift+U
revert.file F8
close Esc
[commit.shelf vibe.commit.shelf]
fold Space
apply Enter
delete Delete
[commit.resolver vibe.commit.resolver]
up Up
down Down
start Home
left Left,h
right Right,l
next n,]
prev p,[
switch s,Tab
ours 1,a,o
theirs 2,b,t
both 3
auto A
edit e
finish Ctrl+E
save Ctrl+S,Enter
cancel Esc
[log vibe.log]
compare =
next Tab
prev BackTab
up Up
down Down
first Home
last End
page.up PageUp
page.down PageDown
branches b
details Enter
files F4
goto Ctrl+G
filter /
family f
refresh Ctrl+R
mark Space,Insert
copy y
tag t
drop F8
diff F3
cherry c
reset x
push Ctrl+Shift+K
undo Ctrl+Z
menu F2,F9
error v
hint n,F7
cancel Esc
[log.branches vibe.log.branches]
delete F8
[log.reset vibe.log.reset]
soft 1,s
mixed 2,m
hard 3,h
force Space
[log.rebase vibe.log.rebase]
previous Up
next Down
preview Tab
page.up PageUp
page.down PageDown
up Shift+Up,Alt+Up,K
down Shift+Down,Alt+Down,J
action Enter,Space,a
pick p
reword r
squash s
fixup f
edit e
drop d
message m
apply Ctrl+S
cancel Esc
[worktrees vibe.worktrees]
up Up,k
down Down,j
left Left
right Right,l
page.up PageUp
page.down PageDown
collapse Alt+Left
expand Alt+Right
enter Enter
project p
parent Backspace,Ctrl+PageUp
focus Tab
back Alt+Y
forward Alt+U
history Alt+H
places Ctrl+\
files z
menu F2,F9
swap Ctrl+U
provider Ctrl+T
more Alt+>
less Alt+<
shrink [
grow ]
view v
family h
colors c
metric w
preview Space
properties i
relink F3
dual Shift+F3
compare f,F
agent F4,a
copy F5
move F6
rename Shift+F6
create F7,n,Ctrl+N
remove F8
remove.clean d
purge Shift+F8,Shift+Delete
commit.dialog C
merge m
undo Ctrl+Z
recover unbound
filter /
mark Insert
mark.up Shift+Up
mark.down Shift+Down
select +
clear -
invert *
quit q
[branches vibe.branches]
compare =
up Up
down Down
left Left
right Right
first Home
last End
page.up PageUp
page.down PageDown
open Enter
parent Backspace,Ctrl+PageUp
focus Tab
back Alt+Y
forward Alt+U
history Alt+H
files F3
menu F2,F9
swap Ctrl+U
provider Ctrl+T
view v
more Alt+>
less Alt+<
preview Space
filter /
dual Shift+F3
switch F4,F6
rename Shift+F6
create F7,n
delete F8,d
merge m
copy F5
move M
undo Ctrl+Z
mark Insert
select +
clear -
invert *
cancel Esc
[branches.snapshot vibe.branches.snapshot]
up Up
down Down
page.up PageUp
page.down PageDown
first Home
last End
open Enter,Right
parent Backspace,Left
pane Tab
close Esc
[repos vibe.repos]
pane Tab,Left,Right
up Up,k
down Down,j
open Enter
files f
worktrees w
tree g
info i
menu a,F2
filter /
refresh r
name Alt+N
version Alt+V
kind Alt+K
copy F5
share s
quit q
[repos.packages vibe.repos.packages]
import i
[repos.menu vibe.repos.menu]
createspot c
add +
infoandlink l
editsettings e
toggle Space
recover R
gc g
export x
sync S
forget d
deleteremote D
install I
publish p
share s
editcaption E
updatemeta u
removeversion Delete
deletemessages X
[network vibe.network]
clear.filter Esc
up Up,k
down Down,j
first Home
last End
pane Tab,BackTab
collapse Left
expand Right
fold Space
open Enter
filter /
reload r,R
menu a,F2
login l
check S
start D,m
stop K
stop.all X
pin P
social u
clear F8
rebind f
quit q
[network.account vibe.network.account]
default d
status s
rename n
create c
remove x
revoke X
[network.spot vibe.network.spot]
share s
bind b
toggle t
info i
[network.torrent vibe.network.torrent]
dht d
utp u
upnp U
tracker t
[network.item vibe.network.item]
pause p
magnet s
remove x
[contributions vibe.contrib]
pane Tab,BackTab,Left,Right
up Up,k
down Down,j
first Home
last End
prev PageUp
next PageDown
fold z
tree Enter,t
files f
worktrees w
mark Space
all a
clear u
add +,A
new n
rename r
remove x
default d
members m
delete X
edit e
deploy P
filter /
quit q
"#;

mod supplemental;

#[test]
fn exact_routes_in_both_directions() {
    let b = WorkspaceActionBundle::build();
    let mut actual = BTreeMap::new();
    for addr in &b.order {
        let scope = b.registry.get(addr).unwrap().scope().id;
        let chords = b
            .keymap
            .bindings_for(addr)
            .iter()
            .map(|v| v.chord.to_vec())
            .collect::<Vec<_>>();
        assert!(actual.insert(addr.to_string(), (scope, chords)).is_none());
    }
    let mut editor = BTreeMap::new();
    for (stroke, cmd) in tree::ui::editor::keymap::Keymap::default_editor().bindings() {
        // Shared wrap and marks bindings are checked in supplemental.
        use tree::ui::editor::command::EditorCommand::{ToggleSpecialChars, ToggleWrap};
        if matches!(cmd, ToggleWrap | ToggleSpecialChars) {
            continue;
        }
        let addr = ActionAddr::new("vibe.editor", source::command(cmd).unwrap().0).unwrap();
        editor
            .entry(addr.to_string())
            .or_insert_with(Vec::new)
            .push(source::key(stroke));
    }
    for (addr, keys) in editor {
        let (scope, chords) = actual.get_mut(&addr).unwrap();
        assert_eq!(*scope, "editor.source");
        for k in keys {
            let i = chords.iter().position(|v| v == &[k]).unwrap();
            chords.remove(i);
        }
        if chords.is_empty() {
            actual.remove(&addr);
        }
    }
    let mut section = None;
    for line in ROUTES
        .lines()
        .chain(supplemental::ROUTES.lines())
        .filter(|s| !s.is_empty())
    {
        if line.starts_with('[') {
            section = line[1..line.len() - 1].split_once(' ');
            continue;
        }
        let (scope, group) = section.unwrap();
        let (name, aliases) = line.split_once(' ').unwrap();
        let addr = ActionAddr::new(group, name).unwrap().to_string();
        let (got, mut chords) = actual
            .remove(&addr)
            .unwrap_or_else(|| panic!("missing {addr}"));
        assert_eq!(got, scope, "{addr}");
        if aliases != "unbound" {
            for alias in alternatives(aliases) {
                let expected = parse_chord(alias).unwrap();
                let i = chords
                    .iter()
                    .position(|k| *k == expected)
                    .unwrap_or_else(|| panic!("missing {alias} for {addr}"));
                chords.remove(i);
            }
        }
        assert!(chords.is_empty(), "unexpected {chords:?} for {addr}");
    }
    assert!(actual.is_empty(), "unverified routes: {:?}", actual.keys());
}
