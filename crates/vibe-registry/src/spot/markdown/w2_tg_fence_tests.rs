use crate::spot::markdown::{
    TelegramEntityKind, TelegramIssueKind, markdown_to_telegram, telegram_diagnostics,
};

#[test]
fn telegram_diagnostics_and_converter_handle_tilde_and_long_fences_consistently() {
    let md = concat!(
        "~~~rust\n",
        "# Not a heading\n",
        "![img](pic.png)\n",
        "<b>raw</b>\n",
        "~~~\n",
        "  ````python\n",
        "--- \n",
        "```\n",
        "  ````   \n",
        "# Real heading\n",
    );
    let report = telegram_diagnostics(md);
    assert_eq!(
        report.issues.len(),
        1,
        "only the real heading outside tilde/long fences must be reported: {:?}",
        report.issues
    );
    assert_eq!(report.issues[0].line, 10);
    assert_eq!(report.issues[0].kind, TelegramIssueKind::HeadingFlattened);

    let converted = markdown_to_telegram(md);
    let pre_langs: Vec<_> = converted
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            TelegramEntityKind::Pre { language } => Some(language.as_deref()),
            _ => None,
        })
        .collect();
    assert_eq!(
        pre_langs,
        vec![Some("rust"), Some("python")],
        "converter must match diagnostics on tilde and 4-backtick indented fences"
    );
    assert!(
        converted.text.contains("```"),
        "inner shorter backticks stay literal inside 4-backtick fence"
    );
}

#[test]
fn telegram_fences_respect_four_space_indent_crlf_and_unclosed_fences() {
    let crlf = "~~~sh\r\n# inside\r\n~~~\r\n# outside\r\n";
    let r = telegram_diagnostics(crlf);
    assert_eq!(r.issues.len(), 1);
    assert_eq!(r.issues[0].line, 4);

    // 4-space indented ~~~ is NOT a fence; heading on next line IS reported.
    let indented = "    ~~~\n# real\n    ~~~\n";
    let r2 = telegram_diagnostics(indented);
    assert_eq!(r2.issues.len(), 1);
    assert_eq!(r2.issues[0].line, 2);

    // Unclosed tilde fence is preserved literally without false positives after opener.
    let unclosed = "~~~rust\n# inside unclosed\n";
    let r3 = telegram_diagnostics(unclosed);
    assert!(r3.issues.is_empty());
}
