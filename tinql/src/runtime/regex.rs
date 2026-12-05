// Copyright (C) 2026 PlanetScale
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program. If not, see <https://www.gnu.org/licenses/>.
//
// The full license text is available in LICENSE.
use regex_automata::meta::Regex as MetaRegex;
use regex_syntax::hir::{Hir, HirKind, Look};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock};

#[derive(Clone)]
pub struct CompiledRegex {
    source: Arc<str>,
    hir: Arc<Hir>,
    matcher: Matcher,
}

#[derive(Clone)]
enum Matcher {
    Prefix(Arc<str>),
    Regex(MetaRegex),
}

#[derive(Debug, thiserror::Error)]
#[error("invalid regex \"{pattern}\": {message}")]
pub struct RegexError {
    pattern: String,
    message: String,
}

impl CompiledRegex {
    pub fn new(pattern: &str) -> Result<Self, RegexError> {
        let hir = regex_syntax::parse(&full_term_regex_pattern(pattern))
            .map_err(|err| RegexError::new(pattern, err.to_string()))?;
        let matcher = match literal_prefix(&hir) {
            Some(prefix) => Matcher::Prefix(Arc::from(prefix)),
            None => Matcher::Regex(
                MetaRegex::builder()
                    .build_from_hir(&hir)
                    .map_err(|err| RegexError::new(pattern, err.to_string()))?,
            ),
        };
        Ok(Self {
            source: Arc::from(pattern),
            hir: Arc::new(hir),
            matcher,
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn hir(&self) -> &Hir {
        self.hir.as_ref()
    }

    pub fn is_match(&self, haystack: &str) -> bool {
        match &self.matcher {
            Matcher::Prefix(prefix) => haystack
                .strip_prefix(prefix.as_ref())
                .is_some_and(|suffix| !suffix.contains('\n')),
            Matcher::Regex(matcher) => matcher.is_match(haystack),
        }
    }

    /// Returns a literal prefix when the parsed full-term pattern is exactly
    /// a literal followed by zero or more non-newline Unicode scalars.
    /// This is the shape emitted for prefix wildcards such as `foo*`.
    ///
    /// Inspecting the HIR preserves the meaning of escapes and flags. A
    /// dictionary range scan may use the prefix to find candidates; `is_match`
    /// additionally enforces the dot's exclusion of newlines in the suffix.
    pub fn pure_prefix(&self) -> Option<String> {
        match &self.matcher {
            Matcher::Prefix(prefix) => Some(prefix.to_string()),
            Matcher::Regex(_) => None,
        }
    }
}

impl RegexError {
    fn new(pattern: &str, message: String) -> Self {
        Self {
            pattern: pattern.to_owned(),
            message,
        }
    }
}

impl PartialEq for CompiledRegex {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
    }
}

impl Eq for CompiledRegex {}

impl Hash for CompiledRegex {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.source.hash(state);
    }
}

impl fmt::Debug for CompiledRegex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("CompiledRegex").field(&self.source).finish()
    }
}

impl fmt::Display for CompiledRegex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.source())
    }
}

/// Recognize the parsed language, rather than unescaping regex source text.
/// A literal prefix needs no automaton; all other patterns retain the normal
/// regex engine, including dot-all, byte mode, classes and case folding.
fn literal_prefix(hir: &Hir) -> Option<&str> {
    let HirKind::Concat(parts) = hir.kind() else {
        return None;
    };
    let [start, literal, repetition, end] = parts.as_slice() else {
        return None;
    };
    if !matches!(start.kind(), HirKind::Look(Look::Start))
        || !matches!(end.kind(), HirKind::Look(Look::End))
    {
        return None;
    }
    let HirKind::Literal(literal) = literal.kind() else {
        return None;
    };
    let HirKind::Repetition(repetition) = repetition.kind() else {
        return None;
    };
    static DOT: LazyLock<Hir> = LazyLock::new(|| regex_syntax::parse(".").unwrap());
    if repetition.min != 0 || repetition.max.is_some() || repetition.sub.as_ref() != &*DOT {
        return None;
    }
    std::str::from_utf8(&literal.0)
        .ok()
        .filter(|prefix| !prefix.is_empty())
}

fn full_term_regex_pattern(pattern: &str) -> String {
    format!(r"\A(?:{pattern})\z")
}

#[cfg(test)]
mod tests {
    use super::CompiledRegex;

    #[test]
    fn compiled_regex_uses_full_term_semantics() {
        let regex = CompiledRegex::new("alp[a-z]*").expect("regex should compile");

        assert!(regex.is_match("alpha"));
        assert!(!regex.is_match("xalpha"));
        assert!(!regex.is_match("alpha-suffix"));
    }

    #[test]
    fn pure_prefix_recognizes_only_literal_dot_star() {
        let prefix = |pattern: &str| CompiledRegex::new(pattern).unwrap().pure_prefix();

        assert_eq!(prefix("foo.*"), Some("foo".into()));
        assert_eq!(prefix(r"l\.a.*"), Some("l.a".into()));
        assert_eq!(prefix("foo.*bar.*"), None); // interior metachar
        assert_eq!(prefix("foo."), None); // not a .* suffix
        assert_eq!(prefix(".*foo"), None);
        assert_eq!(prefix(".*"), None); // empty prefix
        assert_eq!(prefix("fo?o.*"), None);
    }

    #[test]
    fn pure_prefix_does_not_treat_regex_escapes_as_literal_characters() {
        let prefix = |pattern: &str| CompiledRegex::new(pattern).unwrap().pure_prefix();
        assert_eq!(prefix(r"\d.*"), None);
        assert_eq!(prefix(r"\w.*"), None);
        assert_eq!(prefix(r"\p{L}.*"), None);
        assert_eq!(prefix(r"\x66oo.*"), Some("foo".into()));
        assert_eq!(prefix(r"\u0066oo.*"), Some("foo".into()));
        assert_eq!(prefix(r"foo\n.*"), Some("foo\n".into()));
    }

    #[test]
    fn prefix_matching_preserves_the_full_regex_language() {
        let patterns = [
            "foo.*",
            r"foo\.bar.*",
            r"foo\+bar.*",
            r"foo\\bar.*",
            r"\x66oo.*",
            r"foo\n.*",
            "café.*",
            "👩‍💻.*",
            "foo.*?",
            "(?i)foo.*",
            "(?s)foo.*",
            r"(?-u:foo[a-z]*)",
            r"\d.*",
            r"\w.*",
            r"\p{L}.*",
            "foo.*bar.*",
            ".*",
            "(?:foo).*",
            "(foo).*",
        ];
        let terms = [
            "",
            "foo",
            "foobar",
            "xfoo",
            "foo.bar",
            "foo+bar",
            r"foo\bar",
            "foo\n",
            "foo\nbar",
            "foo\rbar",
            "foo\u{2028}bar",
            "foo\u{0}",
            "foo🍺",
            "foo\n🍺",
            "FOO",
            "123",
            "café",
            "café🍺",
            "👩‍💻xyz",
        ];
        for pattern in patterns {
            let compiled = CompiledRegex::new(pattern).unwrap();
            let reference =
                regex_automata::meta::Regex::new(&super::full_term_regex_pattern(pattern)).unwrap();
            for term in terms {
                assert_eq!(
                    compiled.is_match(term),
                    reference.is_match(term),
                    "{pattern:?} on {term:?}"
                );
            }
        }
    }
}
