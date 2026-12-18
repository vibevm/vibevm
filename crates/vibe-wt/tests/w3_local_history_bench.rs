//! Run ignored measurements with --release -- --ignored --nocapture --test-threads=1.
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};
use vibe_wt::local_history::{
    CaptureOutcome, HistoryPrefs, HistoryReason, LocalHistoryStore, RecordRequest,
};

const LEN: usize = 8192;
const KEY: &str = "bench";

// Different windows of real code, with unique headers to prevent blob deduplication.
fn fixture(i: usize, code: &[u8]) -> (PathBuf, Vec<u8>) {
    let path = PathBuf::from("src")
        .join(format!("group{}", i / 1000))
        .join(format!("mod{}", i / 100))
        .join(format!("file{i}.rs"));
    let mut bytes = format!("// module {i}\n").into_bytes();
    let start = (i * 997) % (code.len() - LEN);
    bytes.extend_from_slice(&code[start..start + LEN - bytes.len()]);
    (path, bytes)
}

fn sizes(root: &Path) -> u64 {
    let mut packs = 0;
    let mut loose = 0;
    let mut db = 0;
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if meta.is_dir() {
                pending.push(entry.path());
            } else if name.starts_with("pack-") {
                packs += meta.len();
            } else if name.starts_with("index.db") {
                db += meta.len();
            } else {
                loose += meta.len();
            }
        }
    }
    assert!(packs > 0 && db > 0);
    println!(
        "pack_bytes={packs} db_bytes={db} other_bytes={loose} disk_bytes={}",
        packs + db + loose
    );
    packs
}

fn delete_pair(count: usize) -> [f64; 3] {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let store_dir = root.join("history");
    let store = LocalHistoryStore::open_at(&store_dir, HistoryPrefs::default()).unwrap();
    let code = concat!(
        include_str!("../src/local_history/mod.rs"),
        include_str!("../src/local_history/store.rs"),
        include_str!("../src/local_history/tree.rs"),
        include_str!("../src/local_history/gc.rs")
    )
    .replace("\r\n", "\n");
    let populate = || {
        for i in 0..count {
            let (path, bytes) = fixture(i, code.as_bytes());
            let file = root.join(path);
            if i % 100 == 0 {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
            }
            fs::write(file, bytes).unwrap();
        }
    };
    let tree = root.join("src");
    populate();
    let start = Instant::now();
    fs::remove_dir_all(&tree).unwrap();
    let before = start.elapsed().as_secs_f64() * 1000.;
    populate();
    let start = Instant::now();
    let report = store
        .capture_before_delete_tree(root, KEY, &["src".into()], "delete", &|_| false)
        .unwrap();
    fs::remove_dir_all(&tree).unwrap();
    let after = start.elapsed().as_secs_f64() * 1000.;
    assert!(!tree.try_exists().unwrap());
    assert_eq!(report.saved_files, count);
    assert_eq!(report.saved_bytes, (count * LEN) as u64);
    let packs = sizes(&store_dir);
    for sample in 0..100 {
        let (path, expected) = fixture(sample * (count - 1) / 99, code.as_bytes());
        store
            .restore_revision(root, KEY, &path, 1, "restore")
            .unwrap();
        assert_eq!(fs::read(root.join(path)).unwrap(), expected);
    }
    let delta = after - before;
    println!(
        "files={count} raw_bytes={} raw/pack={:.3} restored=100/100 before_ms={before:.3} after_ms={after:.3} delta_ms={delta:.3}",
        report.saved_bytes,
        report.saved_bytes as f64 / packs as f64
    );
    [before, after, delta]
}

#[test]
fn delete_and_restore_100_files() {
    delete_pair(100);
}

#[test]
#[ignore = "release 10k-file delete benchmark"]
fn w3_delete_10k_files_benchmark() {
    let runs = [(); 3].map(|_| delete_pair(10_000));
    for (i, label) in ["before", "after", "delta"].iter().enumerate() {
        let mut times = runs.map(|run| run[i]);
        times.sort_by(f64::total_cmp);
        let [min, median, max] = times;
        println!("{label}_ms median={median:.3} min={min:.3} max={max:.3}");
    }
}

fn sources(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            sources(&entry.path(), files);
        } else if kind.is_file() && entry.path().extension().is_some_and(|ext| ext == "rs") {
            files.push(entry.path());
        }
    }
}

#[test]
#[ignore = "release real-source retention sizing"]
fn w3_retention_sizing() {
    let tmp = tempfile::tempdir().unwrap();
    let store = LocalHistoryStore::open_at(tmp.path(), HistoryPrefs::default()).unwrap();
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![];
    sources(&base.join("src"), &mut files);
    files.sort();
    assert!(files.len() >= 45);
    let record = |path: &Path, bytes: &[u8], delete: bool| {
        let outcome = store
            .record_bytes(RecordRequest {
                worktree_key: KEY,
                rel_path: path,
                bytes,
                reason: if delete {
                    HistoryReason::BeforeDelete
                } else {
                    HistoryReason::Save
                },
                label: None,
                op_id: None,
                is_delete: delete,
            })
            .unwrap();
        assert!(
            matches!(outcome, CaptureOutcome::Saved(_)),
            "{path:?}: {outcome:?}"
        );
    };
    // Spread saves over 50 files, then delete the last saved versions of 45.
    let n = files.len().min(50);
    for i in 0..n {
        let file = &files[i * files.len() / n];
        let rel = file.strip_prefix(base).unwrap();
        let mut bytes = fs::read(file).unwrap();
        for edit in (i..500).step_by(n) {
            bytes.extend_from_slice(format!("\n// revision {edit}\n").as_bytes());
            record(rel, &bytes, false);
        }
        if i < 45 {
            record(rel, &bytes, true);
        }
    }
    // Five distinct, poorly compressible 1 MiB assets.
    let mut state = 17u32;
    for i in 0..5 {
        let mut bytes = vec![0; 1 << 20];
        for b in &mut bytes[1..] {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            *b = state as u8;
        }
        record(Path::new(&format!("asset{i}.bin")), &bytes, true);
    }
    let status = store.status().unwrap();
    assert_eq!(status.entry_count, 550);
    assert_eq!(status.binary_bytes, 5 << 20);
    sizes(tmp.path());
    println!(
        "sources={n} saves=500 deletes=50 quota_bytes={} binary_bytes={} max={} binary_limit={} days={}",
        status.total_bytes,
        status.binary_bytes,
        status.max_bytes,
        status.binary_quota_bytes,
        status.retention_days
    );
}
