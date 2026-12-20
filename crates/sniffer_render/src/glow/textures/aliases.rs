//! Alias table for image IDs that point at the same texture.
//!
//! A single decoded image can be referenced by two IDs (for example a cache
//! key and a source URI). Registering the second ID as an alias avoids a
//! duplicate GPU upload while keeping draw-time lookups transparent.

use std::collections::HashMap;

#[derive(Debug, Default)]
pub(crate) struct ImageAliases {
    map: HashMap<String, String>,
}

impl ImageAliases {
    /// Registers `alias` as another name for `canonical`.
    ///
    /// Returns the previous canonical target when the alias was already
    /// mapped, so the caller can evict a stale texture.
    pub(crate) fn set(&mut self, alias: &str, canonical: &str) -> Option<String> {
        if alias.is_empty() || alias == canonical {
            return None;
        }
        self.map.insert(alias.to_string(), canonical.to_string())
    }

    /// Resolves `id` to its canonical name, or returns `id` unchanged.
    #[must_use]
    pub(crate) fn resolve<'a>(&'a self, id: &'a str) -> &'a str {
        self.map.get(id).map_or(id, String::as_str)
    }

    /// Owned variant for call sites that mutate the renderer while using the
    /// resolved name (avoids borrowing `self` across the mutation).
    #[must_use]
    pub(crate) fn resolve_owned(&self, id: &str) -> String {
        self.map.get(id).cloned().unwrap_or_else(|| id.to_owned())
    }

    /// Removes an alias; returns its previous target, if any.
    #[allow(dead_code)]
    pub(crate) fn remove(&mut self, alias: &str) -> Option<String> {
        self.map.remove(alias)
    }

    /// Removes all registered aliases.
    pub(crate) fn clear(&mut self) {
        self.map.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_registered_alias() {
        let mut aliases = ImageAliases::default();
        aliases.set("cache-key", "https://example/image.png");
        assert_eq!(aliases.resolve("cache-key"), "https://example/image.png");
        assert_eq!(aliases.resolve("other"), "other");
    }

    #[test]
    fn ignores_identity_and_empty_aliases() {
        let mut aliases = ImageAliases::default();
        assert_eq!(aliases.set("same", "same"), None);
        assert_eq!(aliases.set("", "target"), None);
        assert_eq!(aliases.resolve("same"), "same");
        assert_eq!(aliases.resolve(""), "");
    }

    #[test]
    fn setting_again_returns_previous_target() {
        let mut aliases = ImageAliases::default();
        assert_eq!(aliases.set("a", "b"), None);
        assert_eq!(aliases.set("a", "c"), Some("b".to_string()));
        assert_eq!(aliases.resolve_owned("a"), "c");
    }

    #[test]
    fn clear_removes_all_aliases() {
        let mut aliases = ImageAliases::default();
        aliases.set("a", "b");
        aliases.set("c", "d");
        aliases.clear();
        assert_eq!(aliases.resolve("a"), "a");
        assert_eq!(aliases.resolve("c"), "c");
    }
}
