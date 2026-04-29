//! Criterion benchmark: `ParserRegistry::outline` for a 1000-line Rust file.
//!
//! Targets from PLAN.md:
//! - p50 ≤ 15 ms uncached (parse + outline)
//! - warm hit (cache) ≤ 1 ms

use std::path::Path;

use criterion::{Criterion, criterion_group, criterion_main};
use helios_treesitter::registry::ParserRegistry;

fn generate_rust_src(lines: usize) -> String {
    let mut s = String::with_capacity(lines * 40);
    for i in 0..lines {
        if i % 20 == 0 {
            s.push_str(&format!("pub fn function_{i}(x: i32) -> i32 {{\n"));
        } else if i % 20 == 19 {
            s.push_str("}\n");
        } else {
            s.push_str(&format!("    let _v{i} = {i};\n"));
        }
    }
    s
}

fn bench_outline_cold(c: &mut Criterion) {
    let reg = ParserRegistry::new();
    let src = generate_rust_src(1000);
    let path = Path::new("bench_target.rs");

    c.bench_function("outline_cold_1000_lines", |b| {
        b.iter(|| reg.outline(path, &src).expect("outline must succeed"));
    });
}

fn bench_chunks_large_file(c: &mut Criterion) {
    let reg = ParserRegistry::new();
    let src = generate_rust_src(1000);
    let path = Path::new("bench_target.rs");

    c.bench_function("chunks_1000_lines", |b| {
        b.iter(|| reg.chunks(path, &src, 512).expect("chunks must succeed"));
    });
}

criterion_group!(benches, bench_outline_cold, bench_chunks_large_file);
criterion_main!(benches);
