//! Real batch RPC rejection and adaptive queue pacing with no wall-clock waits.
use super::*;

#[test]
fn flood_wait_retries_only_rejected_rpc_and_widens_remaining_items() {
    let f = Fixture::new("plain");
    let mut req = f.request();
    req.delay_min_ms = 100;
    req.delay_max_ms = 100;
    f.server
        .push_fault(FaultRule {
            user_id: None,
            op: "send_document".into(),
            kind: FaultKind::FloodWait(4),
        })
        .unwrap();
    let mut waits = Vec::new();
    let result = crate::spot::publish::publish_batch_with_pacing(
        &f.account,
        f.accounts.layout(),
        &f.protection,
        &req,
        false,
        &f.server,
        &mut |duration: Duration| waits.push(duration.as_millis()),
        &mut || u64::MAX,
    )
    .unwrap();
    assert_eq!(result.succeeded.len(), 3);
    assert!(result.failed.is_empty());
    assert_eq!(waits, vec![4000, 150, 150]);
    assert_eq!(f.head().snapshot.entries.len(), 3);
    assert_eq!(
        f.writes()
            .iter()
            .filter(|op| *op == "send_document")
            .count(),
        4
    );
}

#[test]
fn partial_package_is_not_replayed_when_next_rpc_floods() {
    let f = Fixture::new("plain");
    let mut req = f.request();
    req.max_chunk_plaintext = 1024;
    for package in &f.packages {
        let mut state = 0x1234_5678u32;
        let bytes: Vec<u8> = (0..16_384)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        std::fs::write(package.path().join("vibevm/vibespecs/data.bin"), bytes).unwrap();
    }
    let server = f.server.clone();
    let _scope = progress::scope(Arc::new(move |phase| {
        if matches!(phase, Phase::UploadPackage { part: 2, .. }) {
            // Exhaust bounded RPC retries without replaying the already uploaded first part.
            for _ in 0..3 {
                server
                    .push_fault(FaultRule {
                        user_id: None,
                        op: "send_document".into(),
                        kind: FaultKind::FloodWait(1),
                    })
                    .unwrap();
            }
        }
    }));
    let mut waits = Vec::new();
    let result = crate::spot::publish::publish_batch_with_pacing(
        &f.account,
        f.accounts.layout(),
        &f.protection,
        &req,
        false,
        &f.server,
        &mut |duration: Duration| waits.push(duration.as_secs()),
        &mut || u64::MAX,
    )
    .unwrap();
    assert_eq!(result.failed.len(), 3);
    assert!(result.succeeded.is_empty());
    assert!(
        result
            .failed
            .iter()
            .all(|item| item.sent_part_msg_ids.len() == 1)
    );
    assert_eq!(f.head().snapshot.entries.len(), 0);
    assert_eq!(
        f.writes()
            .iter()
            .filter(|op| *op == "send_document")
            .count(),
        12
    );
    assert_eq!(waits, vec![1; 9]);
}
