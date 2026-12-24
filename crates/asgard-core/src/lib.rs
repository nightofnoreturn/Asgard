//! Core domain, protocol, download, device bridge, and flashing library for Asgard.
//!
//! This crate contains no UI toolkit dependencies.

/// Display name of the application.
pub const APP_NAME: &str = "Asgard";

#[cfg(test)]
mod tests {
    use super::APP_NAME;

    #[test]
    fn app_name_is_non_empty() {
        assert!(!APP_NAME.is_empty());
    }
}
