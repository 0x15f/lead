// Copyright (C) 2026 Jake Casto
// SPDX-License-Identifier: AGPL-3.0-or-later

use tinql::runtime::{evaluate, lower::lower, subtokenize::sub_tokenize, tokenize_doc};
use tinql::{ImplicitOp, parse};
use tokenizer::presets::default_pipeline;

/// Authored literal queries checked against production TIN 1.0.6 on 2026-12-05.
#[test]
fn prefix_queries_preserve_production_tin_results() {
    let pipeline = default_pipeline();
    let cases = [
        ("fa*", "Fact 0", true),
        ("fact*", "Fact 42", true),
        ("factorialthing*", "Fact 42", false),
        ("fa*", "prefact", false),
        ("MATCHES \\d.*", "42", true),
        ("MATCHES \\d.*", "d", false),
        ("MATCHES \\w.*", "cafe", true),
        ("MATCHES \\p{L}.*", "éclair", true),
        ("MATCHES \\x66oo.*", "foobar", true),
        ("MATCHES foo\\.bar.*", "foo.bar", true),
        ("MATCHES (?i)foo.*", "FOO", true),
        ("MATCHES (?s)foo.*", "foo", true),
        ("MATCHES foo.*", "foo💻", true),
        ("MATCHES café.*", "café", false),
        ("café*", "café", true),
        ("🍺*", "🍺", true),
        ("MATCHES 🍺.*", "🍺", true),
        ("MATCHES foo.*", "foo\nbar", true),
        ("MATCHES foo\\\\bar.*", "foo\\bar", false),
        ("MATCHES foo.*bar.*", "fooXbar", true),
    ];
    for (query, document, expected) in cases {
        let ast = parse(query, ImplicitOp::And).unwrap();
        let analyzed = sub_tokenize(ast, pipeline).unwrap();
        let query_plan = lower(&analyzed).unwrap();
        let tokens = tokenize_doc(document, pipeline);
        assert_eq!(
            evaluate(&query_plan, &tokens).unwrap().matched,
            expected,
            "{query:?} on {document:?}"
        );
    }
}
