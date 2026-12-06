//! Unit tests for [`crate::compose`].

use crate::compose::{
    ComposeError, ComposeLayer, ComposeStrategy, LayerDisposition, LineEnding, compose,
    compose_plan,
};

fn layer(strategy: ComposeStrategy, content: &str) -> ComposeLayer {
    ComposeLayer::new(strategy, content)
}

#[test]
fn replace_body_and_truncate_earlier_layers_at_nearest_replace() {
    let base = "# Original\n\nOld body.\n";
    let layers = vec![
        layer(ComposeStrategy::Append, "Ignored append").with_label("0-append"),
        layer(
            ComposeStrategy::ReplaceSection {
                selector: "NonExistent".into(),
            },
            "Would fail if applied",
        )
        .with_label("1-bad-section"),
        layer(ComposeStrategy::Replace, "# Replaced Once\n\nMiddle.\n").with_label("2-replace-1"),
        layer(ComposeStrategy::Replace, "# Final Base\n\nFresh.\n").with_label("3-replace-2"),
        layer(ComposeStrategy::Append, "## Tail\n\nAppended.\n").with_label("4-append"),
    ];
    let plan = compose_plan(base, &layers).expect("nearest Replace truncates prior layers");
    assert_eq!(plan.effective_start_index, 3);
    assert_eq!(
        plan.layers[0].disposition,
        LayerDisposition::TruncatedByReplace {
            replaced_by_index: 3
        }
    );
    assert_eq!(
        plan.layers[1].disposition,
        LayerDisposition::TruncatedByReplace {
            replaced_by_index: 3
        }
    );
    assert_eq!(
        plan.layers[2].disposition,
        LayerDisposition::TruncatedByReplace {
            replaced_by_index: 3
        }
    );
    assert_eq!(plan.layers[3].disposition, LayerDisposition::Applied);
    assert_eq!(plan.layers[4].disposition, LayerDisposition::Applied);
    assert_eq!(
        plan.output,
        "# Final Base\n\nFresh.\n\n## Tail\n\nAppended.\n"
    );
}

#[test]
fn prepend_preserves_yaml_frontmatter_intact() {
    let base = "---\ntitle: Guide\nowner: core\n---\n\n# Heading\n\nOriginal.\n";
    let plan = compose_plan(
        base,
        &[layer(ComposeStrategy::Prepend, "> Banner notice.\n")],
    )
    .expect("prepend succeeds");
    assert!(plan.preserved_frontmatter);
    assert!(!plan.preserved_managed_prefix);
    assert_eq!(
        plan.output,
        "---\ntitle: Guide\nowner: core\n---\n\n> Banner notice.\n\n# Heading\n\nOriginal.\n"
    );
}

#[test]
fn append_separates_cleanly_and_preserves_trailing_newline() {
    let base = "# Doc\n\nBody.\n";
    let out = compose(
        base,
        &[layer(ComposeStrategy::Append, "## Footer\n\nDone.")],
    )
    .expect("append succeeds");
    assert_eq!(out, "# Doc\n\nBody.\n\n## Footer\n\nDone.\n");

    let no_nl = compose("# Doc", &[layer(ComposeStrategy::Append, "Tail")]).unwrap();
    assert_eq!(no_nl, "# Doc\n\nTail");
}

#[test]
fn wrap_enforces_exact_single_placeholder() {
    let base = "# Core\n\nHello.\n";
    let ok = compose_plan(
        base,
        &[layer(
            ComposeStrategy::Wrap {
                placeholder: "{{body}}".into(),
            },
            "<!-- start -->\n{{body}}<!-- end -->\n",
        )],
    )
    .expect("exact single placeholder succeeds");
    assert_eq!(
        ok.output,
        "<!-- start -->\n# Core\n\nHello.\n<!-- end -->\n"
    );
    let pm = ok.layers[0].placeholder_match.as_ref().unwrap();
    assert_eq!(pm.placeholder, "{{body}}");
    assert_eq!(pm.byte_offset, "<!-- start -->\n".len());
    assert_eq!(pm.occurrences, 1);

    assert_eq!(
        compose(
            base,
            &[layer(
                ComposeStrategy::Wrap {
                    placeholder: "{{body}}".into(),
                },
                "No token here.\n",
            )]
        ),
        Err(ComposeError::PlaceholderNotFound {
            placeholder: "{{body}}".into()
        })
    );

    assert_eq!(
        compose(
            base,
            &[layer(
                ComposeStrategy::Wrap {
                    placeholder: "{{body}}".into(),
                },
                "{{body}}\n---\n{{body}}\n",
            )]
        ),
        Err(ComposeError::PlaceholderAmbiguous {
            placeholder: "{{body}}".into(),
            count: 2
        })
    );

    assert_eq!(
        compose(
            base,
            &[layer(
                ComposeStrategy::Wrap {
                    placeholder: "aa".into(),
                },
                "aaa",
            )]
        ),
        Err(ComposeError::PlaceholderAmbiguous {
            placeholder: "aa".into(),
            count: 2
        })
    );

    assert_eq!(
        compose(
            base,
            &[layer(
                ComposeStrategy::Wrap {
                    placeholder: String::new(),
                },
                "x",
            )]
        ),
        Err(ComposeError::EmptyPlaceholder)
    );
}

#[test]
fn replace_section_replaces_nested_subsections_and_preserves_frontmatter_and_neighbors() {
    let base = concat!(
        "---\n",
        "title: Spec\n",
        "---\n\n",
        "# Root\n\n",
        "## Intro\n\n",
        "Keep intro.\n\n",
        "## Getting Started\n\n",
        "Old body.\n\n",
        "### Step 1\n\n",
        "Old step 1.\n\n",
        "#### Deep Detail\n\n",
        "Old deep.\n\n",
        "## Appendix\n\n",
        "Keep appendix.\n",
    );
    let plan = compose_plan(
        base,
        &[layer(
            ComposeStrategy::ReplaceSection {
                selector: "getting-started".into(),
            },
            "## Getting Started\n\nNew concise instructions.\n",
        )],
    )
    .expect("slug match replaces section and nested children");

    assert!(plan.preserved_frontmatter);
    let sm = plan.layers[0].section_match.as_ref().unwrap();
    assert_eq!(sm.heading, "Getting Started");
    assert_eq!(sm.level, 2);
    assert_eq!(
        &base[sm.byte_start..sm.byte_end],
        "## Getting Started\n\nOld body.\n\n### Step 1\n\nOld step 1.\n\n#### Deep Detail\n\nOld deep.\n\n"
    );
    assert_eq!(sm.line_start, 11);
    assert_eq!(sm.line_end, 22);

    assert_eq!(
        plan.output,
        concat!(
            "---\n",
            "title: Spec\n",
            "---\n\n",
            "# Root\n\n",
            "## Intro\n\n",
            "Keep intro.\n\n",
            "## Getting Started\n\n",
            "New concise instructions.\n\n",
            "## Appendix\n\n",
            "Keep appendix.\n",
        )
    );
}

#[test]
fn replace_section_ignores_fenced_code_blocks_and_html_comments() {
    let base = concat!(
        "# Doc\n\n",
        "```markdown\n",
        "## Target\n",
        "Inside backtick fence.\n",
        "```\n\n",
        "~~~md\n",
        "## Target\n",
        "Inside tilde fence.\n",
        "~~~\n\n",
        "<!-- ## Target -->\n\n",
        "<!--\n",
        "comment intro\n\n",
        "## Target\n\n",
        "comment outro\n",
        "-->\n\n",
        "## Target\n\n",
        "Real section body.\n\n",
        "## After\n\n",
        "Tail.\n",
    );
    let out = compose(
        base,
        &[layer(
            ComposeStrategy::ReplaceSection {
                selector: "target".into(),
            },
            "## Target\n\nUpdated real section.\n",
        )],
    )
    .expect("only the real ATX heading matches");

    assert!(out.contains("```markdown\n## Target\nInside backtick fence.\n```"));
    assert!(out.contains("~~~md\n## Target\nInside tilde fence.\n~~~"));
    assert!(out.contains("<!--\ncomment intro\n\n## Target\n\ncomment outro\n-->"));
    assert!(out.contains("## Target\n\nUpdated real section.\n\n## After\n\nTail.\n"));
    assert!(!out.contains("Real section body."));
}

#[test]
fn replace_section_fails_closed_on_missing_or_ambiguous_sections() {
    let only_fenced = "# Doc\n\n```md\n## Hidden\n```\n<!--\n## Hidden\n-->\n";
    assert_eq!(
        compose(
            only_fenced,
            &[layer(
                ComposeStrategy::ReplaceSection {
                    selector: "Hidden".into(),
                },
                "## Hidden\nNew\n",
            )]
        ),
        Err(ComposeError::SectionNotFound {
            selector: "Hidden".into()
        })
    );

    let dup = "# Doc\n\n## Setup\nOne.\n\n## Setup\nTwo.\n";
    assert_eq!(
        compose(
            dup,
            &[layer(
                ComposeStrategy::ReplaceSection {
                    selector: "setup".into(),
                },
                "## Setup\nNew.\n",
            )]
        ),
        Err(ComposeError::SectionAmbiguous {
            selector: "setup".into(),
            count: 2
        })
    );

    let setext = "Overview\n========\n\nBody.\n";
    assert_eq!(
        compose(
            setext,
            &[layer(
                ComposeStrategy::ReplaceSection {
                    selector: "Overview".into(),
                },
                "## Overview\nNew.\n",
            )]
        ),
        Err(ComposeError::SectionNotFound {
            selector: "Overview".into()
        })
    );
}

#[test]
fn replace_section_supports_case_insensitive_text_and_explicit_anchors() {
    let base = "# Spec\n\n## Runtime   Policy {#runtime-policy}\n\nOld.\n";
    for selector in [
        "runtime policy",
        "Runtime Policy",
        "#runtime-policy",
        "runtime-policy",
        "Runtime Policy {#runtime-policy}",
    ] {
        let out = compose(
            base,
            &[layer(
                ComposeStrategy::ReplaceSection {
                    selector: selector.into(),
                },
                "## Runtime Policy {#runtime-policy}\n\nNew.\n",
            )],
        )
        .unwrap_or_else(|e| panic!("selector `{selector}` failed: {e}"));
        assert_eq!(
            out,
            "# Spec\n\n## Runtime Policy {#runtime-policy}\n\nNew.\n"
        );
    }
}

#[test]
fn preserves_dominant_line_endings_crlf_and_lf() {
    let crlf_base =
        "---\r\ntitle: Win\r\n---\r\n\r\n# Top\r\n\r\n## Sec\r\nOld.\r\n\r\n## End\r\nBye.\r\n";
    let plan = compose_plan(
        crlf_base,
        &[
            layer(
                ComposeStrategy::ReplaceSection {
                    selector: "Sec".into(),
                },
                "## Sec\nNew.\n",
            ),
            layer(ComposeStrategy::Append, "## Extra\nAdded.\n"),
        ],
    )
    .expect("crlf compose succeeds");
    assert_eq!(plan.line_ending, LineEnding::Crlf);
    assert!(plan.output.contains("\r\n"));
    assert!(
        !plan.output.replace("\r\n", "").contains('\n'),
        "no lone LF allowed in CRLF output: {:?}",
        plan.output
    );
    assert_eq!(
        plan.output,
        "---\r\ntitle: Win\r\n---\r\n\r\n# Top\r\n\r\n## Sec\r\nNew.\r\n\r\n## End\r\nBye.\r\n\r\n## Extra\r\nAdded.\r\n"
    );

    let lf_base = "# Unix\n\nBody.\n";
    let lf_plan = compose_plan(
        lf_base,
        &[layer(ComposeStrategy::Append, "## Footer\r\nLine.\r\n")],
    )
    .expect("lf compose succeeds");
    assert_eq!(lf_plan.line_ending, LineEnding::Lf);
    assert!(!lf_plan.output.contains("\r\n"));
    assert_eq!(lf_plan.output, "# Unix\n\nBody.\n\n## Footer\nLine.\n");
}

#[test]
fn prop074_managed_boot_prefix_is_preserved_and_protected_fail_closed() {
    let managed = "<vibevm>\n<!-- Generated by vibe -->\n# Session boot\nDo not edit.\n</vibevm>\n";
    let base = format!("{managed}\n# Project\n\n## Notes\nOld notes.\n");

    let prepended = compose_plan(&base, &[layer(ComposeStrategy::Prepend, "User banner.\n")])
        .expect("prepend keeps <vibevm> intact");
    assert!(prepended.preserved_managed_prefix);
    assert!(prepended.output.starts_with(managed));
    assert!(
        prepended
            .output
            .contains("</vibevm>\n\nUser banner.\n\n# Project")
    );

    let replaced = compose(&base, &[layer(ComposeStrategy::Replace, "# Fresh\n")])
        .expect("replace preserves leading <vibevm>");
    assert_eq!(replaced, format!("{managed}\n# Fresh\n"));

    let sec_ok = compose(
        &base,
        &[layer(
            ComposeStrategy::ReplaceSection {
                selector: "Notes".into(),
            },
            "## Notes\nUpdated.\n",
        )],
    )
    .expect("replacing user section preserves <vibevm>");
    assert!(sec_ok.starts_with(managed));
    assert!(sec_ok.contains("## Notes\nUpdated.\n"));

    // Targeting a heading inside <vibevm> MUST fail closed.
    assert!(matches!(
        compose(
            &base,
            &[layer(
                ComposeStrategy::ReplaceSection {
                    selector: "Session boot".into(),
                },
                "# Hijacked\n",
            )]
        ),
        Err(ComposeError::ManagedPrefixViolation { .. })
    ));

    // Injecting raw <vibevm> or vibe:lane-begin in a layer MUST fail closed.
    for bad_layer in ["<vibevm>\nspoof\n</vibevm>\n", "vibe:lane-begin a b c\n"] {
        assert!(matches!(
            compose("# Normal\n", &[layer(ComposeStrategy::Append, bad_layer)]),
            Err(ComposeError::ManagedPrefixViolation { .. })
        ));
    }

    // Mentioning <vibevm> inside a fenced code block in a layer is documentation, not a prefix.
    let fenced_doc = compose(
        "# Normal\n",
        &[layer(
            ComposeStrategy::Append,
            "```md\n<vibevm>\nexample\n</vibevm>\n```\n",
        )],
    )
    .expect("fenced <vibevm> example is allowed");
    assert!(fenced_doc.contains("```md\n<vibevm>\nexample\n</vibevm>\n```"));

    // Unclosed <vibevm> or vibe:lane-begin fails closed.
    assert!(matches!(
        compose(
            "<vibevm>\n# Unclosed\n",
            &[layer(ComposeStrategy::Append, "x")]
        ),
        Err(ComposeError::ManagedPrefixViolation { .. })
    ));

    // Leading vibe:lane-begin / vibe:lane-end block is preserved intact.
    let lane_base = "vibe:lane-begin org.vibevm.core/vibevm boot/STATIC.xml abc123\n# Boot\nvibe:lane-end org.vibevm.core/vibevm boot/STATIC.xml abc123\n\n# User\nBody.\n";
    let lane_out = compose_plan(lane_base, &[layer(ComposeStrategy::Append, "Extra.\n")])
        .expect("lane prefix preserved");
    assert!(lane_out.preserved_managed_prefix);
    assert!(lane_out.output.starts_with("vibe:lane-begin org.vibevm.core/vibevm boot/STATIC.xml abc123\n# Boot\nvibe:lane-end org.vibevm.core/vibevm boot/STATIC.xml abc123\n\n# User\n"));

    // Embedded vibe:lane-begin block in body cannot be stripped by Replace or ReplaceSection.
    let embedded =
        "# Doc\n\n## Section\nvibe:lane-begin pkg path id\nprotected\nvibe:lane-end pkg path id\n";
    assert!(matches!(
        compose(embedded, &[layer(ComposeStrategy::Replace, "wiped")]),
        Err(ComposeError::ManagedPrefixViolation { .. })
    ));
    assert!(matches!(
        compose(
            embedded,
            &[layer(
                ComposeStrategy::ReplaceSection {
                    selector: "Section".into(),
                },
                "## Section\nwiped\n",
            )]
        ),
        Err(ComposeError::ManagedPrefixViolation { .. })
    ));
}
