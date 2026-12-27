#![deny(unsafe_code)]
mod carousel;
mod math;
mod sanitize;
pub use carousel::*;
pub use math::*;
pub use sanitize::*;
#[test]
fn block_flood_and_stream_cursor() {
    let small = "<!--".repeat(64);
    let large = "<!--".repeat(65);
    assert_eq!(render(&small), small);
    assert_eq!(render(&format!("{large}-->")), format!("{large}-->"));
    let input = format!("{small}\n\n{large}here\n~~~\n{large}\n~~~");
    let (out, c) = render_stream(&input, input.find("here").unwrap());
    assert!(out[c..].starts_with("here"));
    assert_eq!(out.matches("&lt;!--").count(), 65);
    assert_eq!(render_stream(&large, 4).1, 7);
    assert_eq!(render(&format!("[{large}/](local)")), "local");
    assert_eq!(render(&format!("[{large}](local)")), render(&large));
}

mod blocks;
mod highlight;
mod plain;
pub use blocks::*;
pub use highlight::*;
pub use plain::*;
