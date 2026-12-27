#![deny(unsafe_code)]
use vibe_agents::chat::markdown::*;
#[test]
fn markdown_html_and_cursor() {
    let table = "<table><tr><td/><td>x</td></tr></table>";
    assert_eq!(render(table), table);
    assert_eq!(
        render(r#"x <div class="a b/20" /> y <td class="a" /> <T>"#),
        r#"x &lt;div class="a b/20" /&gt; y &lt;td class="a" /&gt; &lt;T&gt;"#
    );
    assert_eq!(
        render(r#"a<br/>b <input type="checkbox" onclick="bad" disabled />"#),
        r#"a<br/>b <input type="checkbox" disabled />"#
    );
    assert_eq!(
        render("<a href=https://example.com/>link</a>"),
        r#"<a href="https://example.com/">link</a>"#
    );
    let flood = "<!-- ".repeat(65);
    let input = format!("Example {flood}needle\n```html\n{flood}\n```\n~~~\n{flood}\n~~~");
    let (text, pos) = render_stream(&input, 333);
    assert_eq!(pos, 528);
    assert!(text[pos..].starts_with("needle"));
    assert_eq!(text.matches("&lt;!--").count(), 65);
    assert_eq!(text.matches(&flood).count(), 2);
}
#[test]
fn markdown_directive_prefix() {
    for indent in ["    ", "\t", "  \t", "   \t"] {
        let input = format!(
            "Example:\n\n{indent}:::visual file=\"chart.html\" title=\"Latency\"\n{indent}use(x) :::webhook\n\nFinished."
        );
        for (i, _) in input.char_indices() {
            assert_eq!(render(&input[..i]), &input[..i])
        }
        assert_eq!(render(&input), input)
    }
    for start in ["1. Task\n\n", "- Task\n\n", "[^1]: Note\n\n", "wrap\n"] {
        assert_eq!(
            render(&format!("{start}    :::visual file=\"chart.html\"")),
            format!("{start}    ")
        )
    }
}
#[test]
fn markdown_math_and_local_paths() {
    assert_eq!(
        math_nodes("It costs $5 ($x$ units) and routes/$slug.tsx with $x/y$.").collect::<Vec<_>>(),
        ["x", "x/y"]
    );
    assert_eq!(
        math_nodes(r"$5 \text{a {b {c}} mol}$ $n$th 3$\pi$").collect::<Vec<_>>(),
        [r"5 \text{a {b {c}} mol}", "n", r"\pi"]
    );
    for s in [
        "$5 mol x^2$",
        "~$180/t",
        "100$ ... 100$",
        "teams.$member.tsx",
        "($region).catalog.$parcel.tsx",
    ] {
        assert_eq!(inline_math(s), None)
    }
    assert_eq!(
        render(
            "Inline `[report.pdf](/Users/x/report.pdf)`. Outside [Quarterly Report](/Users/x/report.pdf), [](/Users/x/my%20report.pdf), and [Docs](https://example.com/a)."
        ),
        "Inline `[report.pdf](/Users/x/report.pdf)`. Outside Quarterly Report, my report.pdf, and [Docs](https://example.com/a)."
    );
    assert_eq!(
        render(
            r"[![image](C:\work\map.png)](../docs) <file:///private/a%20b> [](<file:///home/a (b)>) [mail](mailto:a@b)"
        ),
        "image a b a (b) [mail](mailto:a@b)"
    );
}
#[test]
fn markdown_carousel() {
    let slides = carousel(
        "CarOUSEL",
        r#"![A &amp; \[B\]](./a&amp;b.png "A &#x26; B")
<!-- slide -->
![Win](C:\work\map_(1).png)"#,
    )
    .unwrap();
    assert_eq!(slides[0].title.as_deref(), Some("A & B"));
    assert_eq!(
        slide_lines(&slides),
        ["A & [B] — ./a&b.png", r"Win — C:\work\map_(1).png"]
    );
    for path in [
        "unsupported&colon;image.png",
        "java&#x09;script:alert(1)",
        "javascript:x",
        "data:x",
        "java&#115;cript:x",
        "./a&#127;",
    ] {
        assert!(carousel("carousel", &format!("![]({path})")).is_none())
    }
    for body in [
        "",
        "![](a) more",
        "![](a)\n![](b)",
        "![](a)\n<!-- slide -->",
        "```\n![](a)\n```",
    ] {
        assert!(carousel("carousel", body).is_none())
    }
    assert_eq!(
        carousel("carousel", "![&amp;amp;](a&#38;b)").unwrap()[0].alt,
        "&amp;"
    );
}
#[test]
fn markdown_dual_theme() {
    for lang in ["ts", "ets", "arkts"] {
        for s in [
            "const x: number = 1\r\nexport { x }",
            "struct Counter {\n  const count: number = 1\n}",
            "const 中文 = 1",
        ] {
            let tokens = highlight(lang, s).unwrap();
            assert_eq!(
                tokens.iter().map(|t| t.text.as_str()).collect::<String>(),
                s
            );
            assert!(
                tokens
                    .iter()
                    .any(|t| t.text == "const" && t.light != t.dark)
            );
            assert_eq!(tokens, highlight("ts", s).unwrap())
        }
    }
    for tag in [
        "plain",
        "plaintext",
        "text",
        "txt",
        "ansi",
        "mermaid",
        "carousel",
    ] {
        assert!(highlight(tag, "\x1b[31mred\x1b[0m\nok").is_none())
    }
    assert_eq!(highlight("ts", &"const ".repeat(4000)).unwrap().len(), 1);
}
#[test]
fn markdown_plain() {
    assert_eq!(
        plain_text(
            "## Summary ##\r\n*unit* _notes_ ~~old~~. See [the **r**](https://en.wikipedia.org/wiki/Foo_(bar)), __init__.py, ls *.ts, and C:\\r\\.git\\c"
        ),
        "Summary unit notes old. See the r, __init__.py, ls *.ts, and C:\\r\\.git\\c"
    );
    let raw = "**a ".repeat(4000);
    assert_eq!(plain_text(raw.trim()), raw.trim());
    let raw = "src/** foo_bar 2*3*4 x**2 https://example.com";
    assert_eq!(plain_text(raw), raw);
    assert_eq!(
        plain_text(
            "> - [x] [A][id] [B](<x (y)>)\n[id]: ./here\n---\n| abc | def |\n| --- | --- |\n`**yes**`\n```\nx\ny\n```"
        ),
        "A B abc def **yes** x\ny"
    );
}
#[test]
fn markdown_breaks() {
    let s = "a\n".repeat(65000);
    let doc = blocks(&s, false);
    let [Block::Paragraph(nodes)] = doc.as_slice() else {
        panic!()
    };
    assert_eq!(nodes.len(), 129999);
    assert_eq!(
        nodes.iter().filter(|n| matches!(n, Node::Break(_))).count(),
        64999
    );
    let doc = blocks(
        "first\r\nsecond\r*em1\nem2*\n\n```\ncode1\ncode2\n```",
        false,
    );
    assert!(
        matches!(&doc[0],Block::Paragraph(nodes) if matches!(nodes[5],Node::Break(f) if f.italic))
    );
    assert!(matches!(
        doc.last(),
        Some(Block::Code {
            body: "code1\ncode2",
            ..
        })
    ));
}
#[test]
fn markdown_strike() {
    for single in [true, false] {
        for (mark, expected) in [("~~", true), ("~", single), ("~~~", false)] {
            let input = format!("{mark}https://example.com{mark}。");
            assert!(phrasing(&input,single).iter().any(|node|matches!(node,Node::Text("https://example.com",f) if f.link&&f.strike==expected)))
        }
        assert!(
            !phrasing("~~~https://example.com~~。", single)
                .iter()
                .any(|n| matches!(n,Node::Text(_,f) if f.strike))
        )
    }
    assert_eq!(plain_text("~10ms 这是**重点**。"), "~10ms 这是重点。");
    for name in ["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"] {
        assert!(
            matches!(&blocks(&format!("> [!{name}]\n> body"),false)[0],Block::Callout(n,_) if *n==name)
        )
    }
}
