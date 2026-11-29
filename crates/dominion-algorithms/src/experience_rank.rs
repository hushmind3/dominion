//! Experience similarity and failure-weighted ranking on already authorized cases.
use std::collections::HashSet;
pub fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

pub fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| token.chars().count() > 1)
        .map(str::to_string)
        .collect()
}

pub fn signature(request: &str) -> String {
    let mut seen = HashSet::new();
    tokens(request)
        .into_iter()
        .filter(|token| seen.insert(token.clone()))
        .take(10)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalization_ignores_spacing_and_tokens_preserve_words() {
        assert_eq!(normalize("데이터 베이스"), normalize("데이터베이스"));
        assert_eq!(tokens("Database 연결"), vec!["database", "연결"]);
    }
}
