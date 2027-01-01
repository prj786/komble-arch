//! What a person reads for the desktop's own packages (`names.js`): "ewe +
//! Word", Komble and Shaun by their own names. Display only — packages,
//! binaries, ids and every command keep their names.

const FIRST_PARTY: &[(&str, &str)] = &[
    ("ewe", "ewe"),
    ("komble-arch", "Komble"),
    ("ewe-settings", "Settings"),
    ("ewe-sync", "Sync"),
    ("ewe-safe", "Safe"),
    ("ewe-mobile", "Mobile"),
    ("ewe-mail", "Mail"),
    ("ewe-calendar", "Calendar"),
    ("ewe-web", "Web"),
    ("ewe-cast", "Cast"),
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
        assert_eq!(super::display_name("ewe-web"), "Web");
        assert_eq!(super::display_name("ewe-calendar"), "Calendar");
        // retired in ewe 0.57.1 (ewe replaces it): no name of its own
        assert_eq!(super::display_name("ewe-browser"), "ewe-browser");
        assert_eq!(super::display_name("gimp"), "gimp");
    }
}
