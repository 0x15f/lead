// Copyright (C) 2026 Jake Casto
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Reproduce repeated query construction without requiring PostgreSQL.
//! Run `cargo run -p tinql --example prefix_profile --locked` for the debug
//! build used by Lead images, or add `--release` to profile optimized code.

use std::{hint::black_box, time::Instant};
use tinql::runtime::{evaluate, lower::lower, subtokenize::sub_tokenize, tokenize_doc};
use tinql::{ImplicitOp, parse};
use tokenizer::presets::default_pipeline;

fn main() {
    eprintln!(
        "{} {} debug_assertions={} rounds=7 documents=100",
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(debug_assertions)
    );
    println!("query\tmedian_us\tmin_us\tmax_us\tchecksum");
    let pipeline = default_pipeline();
    let documents = (0..100).map(|n| format!("Fact {n}")).collect::<Vec<_>>();
    for text in ["fact", "fact~2", "fa*", "fact*", "factorialthing*"] {
        let mut samples = Vec::new();
        let mut checksum = 0;
        for _ in 0..7 {
            let start = Instant::now();
            let mut matches = 0;
            for document in &documents {
                let ast = parse(black_box(text), ImplicitOp::And).unwrap();
                let analyzed = sub_tokenize(ast, pipeline).unwrap();
                let query = lower(&analyzed).unwrap();
                let document = tokenize_doc(black_box(document), pipeline);
                matches += usize::from(evaluate(&query, &document).unwrap().matched);
            }
            samples.push(start.elapsed().as_secs_f64() * 1_000_000.0 / documents.len() as f64);
            assert_eq!(matches, if text == "factorialthing*" { 0 } else { 100 });
            checksum += matches;
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "{text}\t{:.3}\t{:.3}\t{:.3}\t{checksum}",
            samples[3], samples[0], samples[6]
        );
    }
}
