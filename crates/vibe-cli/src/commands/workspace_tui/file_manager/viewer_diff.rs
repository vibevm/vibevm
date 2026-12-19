#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, PathBuf},
};
use vibe_reflink::is_symlink_or_junction as link;
pub enum CompareMode {
    Quick,
    SizeOnly,
    ThoroughSha256,
}
fn directory(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !link(&m))
}
#[rustfmt::skip]
pub fn preserve_relative_subdir(active:&Path,root:&Path,target:&Path)->PathBuf {
    let mut p=target.to_owned();
    let Ok(rel)=active.strip_prefix(root) else {return p};
    if !directory(target){return p;}
    for c in rel.components(){
        if !matches!(c,Component::Normal(_)){return target.into();}
        p.push(c);
        if !directory(&p){return target.into();}
    }
    p
}
fn hash(p: &Path) -> Result<[u8; 32]> {
    let mut h = Sha256::new();
    std::io::copy(&mut Viewer::regular(p)?, &mut h)?;
    Ok(h.finalize().into())
}
#[rustfmt::skip]
pub fn compare_directories(l:&Path,r:&Path,mode:CompareMode)->Result<(BTreeSet<PathBuf>,BTreeSet<PathBuf>)>{
    let mut entries=BTreeMap::<_,[Option<fs::Metadata>;2]>::new();
    for (i,p) in [l,r].into_iter().enumerate(){
        ensure!(directory(p),"Not a directory");
        for entry in fs::read_dir(p)? {
            let e=entry?;
            let m=fs::symlink_metadata(e.path())?;
            if m.is_file() && !link(&m){entries.entry(e.file_name()).or_default()[i]=Some(m);}
        }
    }
    let (mut left,mut right)=(BTreeSet::new(),BTreeSet::new());
    for (name,[a,b]) in entries {
        let (x,y)=(l.join(&name),r.join(name));
        if let (Some(a),Some(b))=(&a,&b) && a.len()==b.len() && match mode {
            CompareMode::SizeOnly=>true,
            CompareMode::Quick=>a.modified()?==b.modified()?,
            CompareMode::ThoroughSha256=>hash(&x)?==hash(&y)?,
        } {continue;}
        if a.is_some(){left.insert(x);}
        if b.is_some(){right.insert(y);}
    }
    Ok((left,right))
}
pub struct DiffViewer {
    rows: Vec<String>,
    hunks: Vec<usize>,
    pub(super) top: usize,
    full: bool,
    last_height: std::cell::Cell<usize>,
}
#[rustfmt::skip]
impl DiffViewer {
    pub fn open(l:&Path,r:&Path)->Result<Self>{
        let read=|p:&Path|->Result<String>{
            let mut s=String::new();
            Viewer::regular(p)?.take(1048577).read_to_string(&mut s)?;
            ensure!(s.len()<=1048576 && s.lines().count()<=4000,"Diff limit: 1 MiB / 4000 lines");
            Ok(s)
        };
        let (l,r)=(read(l)?,read(r)?);
        let (a,b)=(l.split_inclusive('\n').collect::<Vec<_>>(),r.split_inclusive('\n').collect::<Vec<_>>());
        let mut lengths=vec![vec![0u16;b.len()+1];a.len()+1];
        for i in (0..a.len()).rev(){
            for j in (0..b.len()).rev(){
                lengths[i][j]=if a[i]==b[j]{1+lengths[i+1][j+1]}else{lengths[i+1][j].max(lengths[i][j+1])};
            }
        }
        let (mut rows,mut hunks,mut i,mut j,mut changed)=(vec![],vec![],0,0,false);
        while i<a.len() || j<b.len(){
            let (sign,s)=if i<a.len() && j<b.len() && a[i]==b[j] {
                i+=1; j+=1; (' ',a[i-1])
            } else if j==b.len() || i<a.len() && lengths[i+1][j]>=lengths[i][j+1] {
                i+=1; ('-',a[i-1])
            } else {j+=1; ('+',b[j-1])};
            if sign!=' ' && !changed {hunks.push(rows.len());}
            changed=sign!=' ';
            rows.push(format!("{sign}{}",sanitize(s.trim_end_matches('\n'))));
        }
        Ok(Self{rows,hunks,top:0,full:false,last_height:std::cell::Cell::new(0)})
    }
    #[cfg(test)]
    pub(in crate::commands::workspace_tui::file_manager) fn top_for_test(&self)->usize { self.top }
    fn visible(&self,i:usize)->bool {
        self.full || self.rows[i.saturating_sub(3)..self.rows.len().min(i+4)].iter().any(|s|!s.starts_with(' '))
    }
    pub fn handle_key(&mut self,k:KeyEvent)->bool {
        let page=match self.last_height.get(){0=>20,h=>h.saturating_sub(1).max(1)};
        let mut starts=self.hunks.iter().copied();
        match k.code {
            K::Char('n')|K::F(7)=>self.top=starts.find(|&i|i>self.top).unwrap_or(self.top),
            K::Char('p')|K::F(6)=>self.top=starts.rfind(|&i|i<self.top).unwrap_or(self.top),
            K::Char('f')|K::F(2)=>self.full^=true,
            K::Down|K::Up|K::PageDown|K::PageUp|K::Home|K::End=>{
                let mut visible=(0..self.rows.len()).filter(|&i|self.visible(i));
                let step=if matches!(k.code,K::Down|K::Up){1}else{page};
                self.top=match k.code {
                    K::Home=>visible.next(), K::End=>visible.next_back(),
                    K::Up|K::PageUp=>visible.rev().filter(|&i|i<self.top).take(step).last(),
                    _=>visible.skip_while(|&i|i<self.top).take(step+1).last(),
                }.unwrap_or(self.top);
            }
            K::Esc|K::F(10)|K::Char('q')=>return true,
            _=>{}
        }
        false
    }
    pub fn draw(&self,a:Rect,b:&mut Buffer,t:&Theme,h:&mut HitMap,l:UiLang){
        self.last_height.set(a.height.saturating_sub(1).max(1) as usize);
        if a.is_empty(){return;}
        let visible=self.rows.iter().enumerate().skip(self.top).filter(|(i,_)| self.visible(*i));
        for (y,(_,s)) in (a.y..a.bottom()-1).zip(visible){
            let style=match s.as_bytes()[0] {b'+'=>t.success(),b'-'=>t.danger(),_=>t.text()};
            b.set_stringn(a.x,y,s,a.width as usize,style);
        }
        bar(a,b,t,h,l,[("2",l.tr("Full","Полностью")),("6",l.tr("Prev","Назад")),("7",l.tr("Next","Далее")),("10",l.tr("Close","Закрыть"))]);
    }
}

#[test]
fn sparse_context_pages() {
    let mut rows = vec![" same".to_owned(); 120];
    rows[10] = "+a".into();
    rows[90] = "-b".into();
    let mut v = DiffViewer {
        rows,
        hunks: vec![10, 90],
        top: 0,
        full: false,
        last_height: std::cell::Cell::new(8),
    };
    for (key, expected) in [
        (K::Home, 7),
        (K::PageDown, 87),
        (K::PageUp, 7),
        (K::End, 93),
        (K::F(2), 93),
        (K::End, 119),
    ] {
        v.handle_key(KeyEvent::new(
            key,
            ratatui_crossterm::crossterm::event::KeyModifiers::NONE,
        ));
        assert_eq!(v.top, expected);
    }
}
