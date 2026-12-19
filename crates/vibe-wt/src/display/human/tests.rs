#![deny(unsafe_code)]
use super::*;
fn printer(policy: DisplayPolicy, width: usize) -> HumanPrinter<Vec<u8>> {
    HumanPrinter {
        policy,
        width,
        out: vec![],
        started: false,
    }
}
#[test]
fn commands_wrap_as_units_under_labels() {
    let mut h = printer(DisplayPolicy::Ascii, 22);
    h.paragraph("Fix: ", "check 界界 then `vwt list`", 5);
    assert_eq!(
        String::from_utf8(h.out).unwrap(),
        "Fix: check 界界 then\n     `vwt list`\n"
    );
}
#[test]
fn table_and_sections_fit_cells() {
    for policy in [DisplayPolicy::Rich, DisplayPolicy::Ascii] {
        let mut h = printer(policy, 32);
        h.table(
            &["BRANCH", ">SLOT", "PATH"],
            &[vec![
                "界".repeat(15),
                "7".into(),
                "/long/long/long/root".into(),
            ]],
        );
        h.block(&[]);
        h.finish("Done", true);
        let out = String::from_utf8(h.out).unwrap();
        assert_eq!(out.contains('\x1b'), policy == DisplayPolicy::Rich);
        assert!(out.lines().all(|l| cells(l) <= 32));
        assert!(out.contains("root\n\nDone\n"));
    }
}
#[test]
fn error_styles_only_labels_and_escapes_data() {
    let mut h = printer(DisplayPolicy::Rich, 80);
    h.error(ErrorParts {
        what: "Oops\x1b[5m".into(),
        why: "Problem".into(),
        fix: "Retry".into(),
    });
    let s = String::from_utf8(h.out).unwrap();
    assert!(s.contains("\x1b[0mOops"));
    assert!(!s.contains("\x1b[5m"));
    assert_eq!(s.lines().count(), 3)
}
