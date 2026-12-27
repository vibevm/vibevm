#![deny(unsafe_code)]
use vibe_mux::{model::options::catalog, protocol::ClientId, server::*};

struct Factory;
impl ClientHostFactory for Factory {
    fn create(&mut self, _: ClientId) -> Box<dyn ClientHost> {
        unreachable!("control connection only")
    }
}

#[test]
fn global_catalog_round_trip_and_unset() {
    assert_eq!(catalog().count(), 92);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("vibemux.conf");
    for stage in 0..3 {
        let server = Server::start_with_config(
            &tmp.path().join(format!("ipc{stage}")),
            vec![],
            Box::new(Factory),
            Some(path.clone()),
        )
        .unwrap();
        let mut ctl = Client::connect(&server.endpoint).unwrap();
        for (flag, key, value, default) in [
            ("-g", "status-justify", "absolute-centre", "left"),
            ("-g", "visual-bell", "both", "off"),
            ("-gw", "clock-mode-style", "12", "24"),
            ("-gw", "pane-border-lines", "heavy", "single"),
            ("-g", "destroy-unattached", "keep-group", "off"),
            ("-g", "detach-on-destroy", "previous", "on"),
            ("-g", "status-keys", "vi", "emacs"),
            ("-g", "renumber-windows", "on", "off"),
            (
                "-g",
                "status-style",
                "fg=colour34,bold",
                "bg=green,fg=black",
            ),
            ("-s", "buffer-limit", "73", "50"),
            ("-g", "lock-command", "lock now", "lock -np"),
            ("-gw", "pane-base-index", "7", "0"),
            ("-gp", "cursor-colour", "green", "default"),
        ] {
            if stage == 0 {
                if key != "lock-command" {
                    assert!(
                        ctl.execute(&format!("set-option {flag} {key} bogus"))
                            .is_err(),
                        "{key}"
                    );
                }
                ctl.execute(&format!("set-option {flag} {key} '{value}'"))
                    .unwrap();
            }
            let result = ctl
                .execute(&format!("show-options {flag}Hv {key}"))
                .unwrap();
            assert!(
                result.contains(if stage == 2 {
                    "\tdefault\t"
                } else {
                    "vibemux.conf:"
                }),
                "{result}"
            );
            assert_eq!(
                result.trim().split('\t').next_back().unwrap(),
                if stage == 2 { default } else { value }
            );
            if stage == 1 {
                ctl.execute(&format!("set-option {flag}u {key}")).unwrap();
            }
        }
    }
}
