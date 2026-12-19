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

#[path = "viewer_diff_pair.rs"]
mod pair;
pub use pair::{DiffSideSpec, PairViewer};
pub type DiffViewer = PairViewer;
