//! The AUR page's state (AurInstall.svelte): the search, the PKGBUILD under
//! review, the build, the queue a restore walks, the package file to install.
//!
//! **The review gate.** A PKGBUILD is a shell script that runs with the
//! person's privileges at build time, so nothing builds before its full text
//! is on screen: [`Aur::can_build`] is true only while a PKGBUILD is open, read
//! and nothing else runs, and the build message is refused otherwise (app.rs
//! `AurMsg::Build`). That is the security model, not a nicety.

use komble_core::pacman::AurMeta;

/// One AUR search hit (`aur_search`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AurHit {
    pub name: String,
    pub summary: String,
    pub version: String,
    pub installed: bool,
}

/// The page. `Default` is the page as it opens: nothing typed, nothing open.
#[derive(Debug, Clone, Default)]
pub struct Aur {
    /// What the search field holds.
    pub query: String,
    /// The newest search asked for: an older answer never lands.
    pub seq: u64,
    pub searching: bool,
    pub results: Vec<AurHit>,
    /// The package whose PKGBUILD is on screen; nothing builds until it is read.
    pub reviewing: Option<String>,
    pub pkgbuild: String,
    /// The .SRCINFO facts (the signing keys); `None` until fetched or when
    /// they could not be (informational: never blocks the review).
    pub meta: Option<AurMeta>,
    /// The PKGBUILD is being fetched.
    pub loading: bool,
    /// makepkg runs for `reviewing`.
    pub building: bool,
    /// What the build is doing ("Cloning", "Building" …).
    pub stage: String,
    /// `makepkg --skippgpcheck`: per install, off by default.
    pub skip_pgp: bool,
    /// The build's own words, kept on screen after the toast is gone.
    pub log: String,
    pub error: String,
    pub show_log: bool,
    /// The rest of a restore's AUR list ("Review AUR apps" in For you).
    pub queue: Vec<String>,
    /// A local package file: typed, picked or dropped onto the window.
    pub local_path: String,
    /// `pacman -U` of that file runs.
    pub installing_local: bool,
}

/// How long a typed query waits before it searches (the page's 300 ms).
pub const SEARCH_PAUSE_MS: u64 = 300;

/// How many hits the list shows (`results.slice(0, 40)`).
pub const SHOWN: usize = 40;

impl Aur {
    /// The query changed: the search it schedules (`seq`), run after the pause.
    pub fn typed(&mut self, query: String) -> u64 {
        self.query = query;
        self.seq += 1;
        self.seq
    }

    /// The pause is over for search `seq`: the words to search for, if it is
    /// still the newest and long enough (shorter clears the list, as the page did).
    pub fn search_now(&mut self, seq: u64) -> Option<String> {
        if seq != self.seq {
            return None;
        }
        let q = self.query.trim().to_string();
        if q.chars().count() < 2 {
            self.results.clear();
            self.searching = false;
            return None;
        }
        self.searching = true;
        Some(q)
    }

    /// Search `seq` answered: only the newest lands.
    pub fn found(&mut self, seq: u64, result: Result<Vec<AurHit>, String>) -> Option<String> {
        if seq != self.seq {
            return None;
        }
        self.searching = false;
        match result {
            Ok(hits) => {
                self.results = hits;
                None
            }
            Err(e) => Some(e),
        }
    }

    /// Open the review of `name`: everything of the last one goes.
    pub fn review(&mut self, name: &str) {
        self.reviewing = Some(name.to_string());
        self.pkgbuild.clear();
        self.meta = None;
        self.skip_pgp = false;
        self.log.clear();
        self.error.clear();
        self.show_log = false;
        self.loading = true;
    }

    /// The PKGBUILD of `name` arrived (or could not be fetched: the review
    /// closes and the reason comes back for a toast).
    pub fn pkgbuild_read(&mut self, name: &str, result: Result<String, String>) -> Option<String> {
        if self.reviewing.as_deref() != Some(name) {
            return None;
        }
        self.loading = false;
        match result {
            Ok(text) => {
                self.pkgbuild = text;
                None
            }
            Err(e) => {
                self.reviewing = None;
                Some(e)
            }
        }
    }

    /// The .SRCINFO of `name` arrived (`None`: it could not be read).
    pub fn meta_read(&mut self, name: &str, meta: Option<AurMeta>) {
        if self.reviewing.as_deref() == Some(name) {
            self.meta = meta;
        }
    }

    pub fn close_review(&mut self) {
        self.reviewing = None;
    }

    /// The gate: a PKGBUILD is open, its text is on screen, nothing runs.
    pub fn can_build(&self) -> bool {
        self.reviewing.is_some() && !self.loading && !self.building && !self.pkgbuild.is_empty()
    }

    /// The build of the open review starts: what to build, with or without
    /// the signature check. `None` when the gate is shut.
    pub fn start_build(&mut self) -> Option<(String, bool)> {
        if !self.can_build() {
            return None;
        }
        let name = self.reviewing.clone()?;
        self.building = true;
        self.stage = "Starting".into();
        self.log.clear();
        self.error.clear();
        self.show_log = false;
        Some((name, self.skip_pgp))
    }

    /// The build of `name` ended. Done: the review closes and the next one of
    /// the queue (if any) comes back to be opened. Failed: the reason stays
    /// on the card with the log open.
    pub fn built(&mut self, name: &str, result: &Result<String, String>) -> Option<String> {
        self.building = false;
        self.stage.clear();
        match result {
            Ok(_) => {
                if self.reviewing.as_deref() == Some(name) {
                    self.reviewing = None;
                    self.pkgbuild.clear();
                    self.meta = None;
                }
                self.pop_queue()
            }
            Err(e) => {
                self.error = e.clone();
                self.show_log = true;
                None
            }
        }
    }

    /// `install-progress` for `id`: its stage, in the page's words.
    pub fn progress(&mut self, id: &str, stage: &str) {
        if self.reviewing.as_deref() == Some(id) && !stage.is_empty() {
            self.stage = stage_words(stage).to_string();
        }
    }

    /// `install-log` for `id`: the build's whole log.
    pub fn build_log(&mut self, id: &str, log: &str) {
        if self.reviewing.as_deref() == Some(id) {
            self.log = log.to_string();
        }
    }

    /// Pop the next name of the queue ("Review the next", "Skip to the
    /// next", or after a build): the caller opens its review.
    pub fn pop_queue(&mut self) -> Option<String> {
        if self.queue.is_empty() {
            None
        } else {
            Some(self.queue.remove(0))
        }
    }

    /// The queue alert's title.
    pub fn queue_title(&self) -> String {
        let n = self.queue.len();
        format!(
            "From your ewe.conf: {n} more AUR app{} to review after this one",
            if n == 1 { "" } else { "s" }
        )
    }

    /// The queue alert's line: the first four names, then "…".
    pub fn queue_line(&self) -> String {
        let mut s = self
            .queue
            .iter()
            .take(4)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        if self.queue.len() > 4 {
            s.push_str(", …");
        }
        s
    }
}

/// The back end's stage names in the page's words (`STAGES`).
pub fn stage_words(stage: &str) -> &str {
    match stage {
        "clone" => "Cloning",
        "keys" => "Importing the signing key",
        "build" => "Building",
        "install" => "Installing",
        other => other,
    }
}

/// A signing key as the card shows it: 8 + "…" + 8 of a long one.
pub fn short_key(k: &str) -> String {
    let n = k.chars().count();
    if n > 16 {
        let head: String = k.chars().take(8).collect();
        let tail: String = k.chars().skip(n - 8).collect();
        format!("{head}…{tail}")
    } else {
        k.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_search_lands_and_short_queries_clear() {
        let mut a = Aur::default();
        let first = a.typed("co".into());
        let second = a.typed("code".into());
        assert_eq!(a.search_now(first), None, "an older pause does nothing");
        assert_eq!(a.search_now(second).as_deref(), Some("code"));
        assert!(a.searching);
        let hit = AurHit {
            name: "x".into(),
            summary: String::new(),
            version: "1".into(),
            installed: false,
        };
        assert_eq!(a.found(first, Ok(vec![hit.clone()])), None);
        assert!(a.results.is_empty(), "a stale answer never lands");
        a.found(second, Ok(vec![hit]));
        assert_eq!(a.results.len(), 1);
        let s = a.typed("c".into());
        assert_eq!(a.search_now(s), None);
        assert!(a.results.is_empty(), "one letter clears the list");
    }

    #[test]
    fn nothing_builds_before_the_pkgbuild_is_on_screen() {
        let mut a = Aur::default();
        assert_eq!(a.start_build(), None, "no review open");
        a.review("paru");
        assert_eq!(a.start_build(), None, "still fetching");
        a.meta_read("paru", Some(AurMeta::default()));
        assert_eq!(
            a.start_build(),
            None,
            "the .SRCINFO alone is not the review"
        );
        assert_eq!(a.pkgbuild_read("other", Ok("pkgname=other".into())), None);
        assert_eq!(
            a.start_build(),
            None,
            "another package's text is not this one's"
        );
        a.pkgbuild_read("paru", Ok("pkgname=paru".into()));
        a.skip_pgp = true;
        assert_eq!(a.start_build(), Some(("paru".into(), true)));
        assert_eq!(a.start_build(), None, "one build at a time");
    }

    #[test]
    fn a_failed_fetch_closes_the_review_and_a_failed_build_keeps_the_log() {
        let mut a = Aur::default();
        a.review("paru");
        assert_eq!(
            a.pkgbuild_read("paru", Err("no PKGBUILD".into()))
                .as_deref(),
            Some("no PKGBUILD")
        );
        assert!(a.reviewing.is_none());
        a.review("paru");
        a.pkgbuild_read("paru", Ok("x".into()));
        a.start_build();
        a.progress("paru", "keys");
        assert_eq!(a.stage, "Importing the signing key");
        a.build_log("paru", "==> ERROR");
        assert_eq!(a.built("paru", &Err("makepkg failed".into())), None);
        assert!(a.show_log && a.reviewing.is_some() && !a.building);
        assert_eq!(a.log, "==> ERROR");
    }

    #[test]
    fn a_built_package_opens_the_next_of_the_queue() {
        let mut a = Aur {
            queue: vec!["b".into(), "c".into(), "d".into(), "e".into(), "f".into()],
            ..Aur::default()
        };
        assert_eq!(
            a.queue_title(),
            "From your ewe.conf: 5 more AUR apps to review after this one"
        );
        assert_eq!(a.queue_line(), "b, c, d, e, …");
        a.review("a");
        a.pkgbuild_read("a", Ok("x".into()));
        a.start_build();
        assert_eq!(a.built("a", &Ok(String::new())).as_deref(), Some("b"));
        assert!(a.reviewing.is_none());
        assert_eq!(a.queue.len(), 4);
        a.queue.truncate(1);
        assert_eq!(
            a.queue_title(),
            "From your ewe.conf: 1 more AUR app to review after this one"
        );
    }

    #[test]
    fn long_keys_are_shortened_in_the_middle() {
        assert_eq!(
            short_key("BC528686B50D79E339D3721CEB3E94ADBE1229CF"),
            "BC528686…BE1229CF"
        );
        assert_eq!(short_key("ABCDEF0123456789"), "ABCDEF0123456789");
    }
}
