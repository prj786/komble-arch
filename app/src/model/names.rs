//! What a person reads for the desktop's own packages (`names.js`): "ewe +
//! Word", Komble and Shaun by their own names. Display only — packages,
//! binaries, ids and every command keep their names.

const FIRST_PARTY: &[(&str, &str)] = &[
    ("ewe", "ewe"),
    ("komble-arch", "Komble"),
    ("ewe-settings", "ewe Settings"),
    ("ewe-sync", "ewe Sync"),
    ("ewe-safe", "ewe Safe"),
    ("ewe-mobile", "ewe Mobile"),
    ("ewe-mail", "ewe Mail"),
    ("ewe-web", "ewe Web"),
    ("ewe-cast", "ewe Cast"),
    ("ewe-companion", "Shaun"),
];

/// The name a person reads for `pkg` (the package name when it has none).
pub fn display_name(pkg: &str) -> &str {
    FIRST_PARTY
        .iter()
        .find(|(p, _)| *p == pkg)
        .map(|(_, n)| *n)
        .unwrap_or(pkg)
}

#[cfg(test)]
mod tests {
    #[test]
    fn first_party_names() {
        assert_eq!(super::display_name("ewe-companion"), "Shaun");
        assert_eq!(super::display_name("ewe-web"), "ewe Web");
        // retired in ewe 0.57.1 (ewe replaces it): no name of its own
        assert_eq!(super::display_name("ewe-browser"), "ewe-browser");
        assert_eq!(super::display_name("gimp"), "gimp");
    }
}
