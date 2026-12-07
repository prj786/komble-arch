//! Every question the window asks the back end, as a `Task` whose answer is a
//! [`Reply`]. [`Backend::Real`] calls komble-core (on iced's tokio runtime:
//! the network, pacman, eep and `ewe-conf` never touch the UI thread);
//! [`Backend::Demo`] answers what dev-mock.html answers (shots, tests).
//!
//! Phase 1 asks only questions: nothing here installs, removes or updates.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use ewe::iced::Task;
use komble_core::catalog::ReleaseInfo;
use komble_core::{Ctx, catalog, de, eep, needs, pacman, picks};
use serde_json::Value;

use crate::model::demo::{self, Demo};
use crate::model::item::Item;

/// Where answers come from.
#[derive(Clone)]
pub enum Backend {
    Real(Ctx),
    Demo(Arc<Demo>),
}

impl std::fmt::Debug for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Backend::Real(_) => f.write_str("Backend::Real"),
            Backend::Demo(d) => write!(f, "Backend::Demo({d:?})"),
        }
    }
}

/// An app found in a pick or the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub pkg: String,
    /// aur | appimage | repo
    pub source: String,
}

/// An entry of `[apps.installed]` (For you).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestApp {
    pub name: String,
    pub installed: bool,
    pub aur: bool,
    pub appimage: bool,
    pub id: String,
    pub github: Option<String>,
}

/// What `app_manifest` said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Manifest {
    /// The apps, and how many entries are part of ewe (never "missing").
    Apps {
        apps: Vec<ManifestApp>,
        skipped: usize,
    },
    /// None to read: `no-ewe-conf`, `no-manifest`, `no-key` …
    Missing(String),
}

/// What an installed app still needs (needs.rs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub action: String,
}

/// An answer.
#[derive(Debug, Clone)]
pub enum Reply {
    Catalog(Result<Vec<Item>, String>),
    /// `eep available`: on (eep is on PATH), its apps, why the list failed.
    Eep {
        on: bool,
        apps: Vec<Item>,
        error: String,
    },
    /// `eep doctor`'s sources: where eep is ready to install from.
    EepReady(HashMap<String, bool>),
    /// Every installed package name (`pacman -Qq`).
    InstalledNames(Vec<String>),
    /// The packages Komble installed.
    Tracked(Vec<String>),
    /// The AppImages Komble installed (ids).
    AppImages(Vec<String>),
    Sections(Result<Vec<(String, usize)>, String>),
    /// A repository search or browse (Discover), for search `seq`.
    Packages {
        seq: u64,
        query: String,
        result: Result<(usize, Vec<Item>), String>,
    },
    Picks(Vec<Pick>),
    Manifest(Manifest),
    /// The app page's details: pacman's `-Si`/`-Qi`, for item `id`.
    PackageInfo {
        id: String,
        result: Result<Value, String>,
    },
    /// The app page's details: the release an AppImage installs (and its
    /// GitHub page when the AM recipe names one), for item `id`.
    Release {
        id: String,
        result: Result<(Option<String>, ReleaseInfo), String>,
    },
    /// What an installed app still needs, for `key` (an AppImage id or package).
    Needs {
        key: String,
        needs: Vec<Need>,
    },
    /// The rail's Updates count at start (App.svelte): the repository and
    /// AUR updates `checkupdates` sees, and eep's cheap count.
    UpdatesCount {
        packages: usize,
        eep: usize,
    },
}

fn later<T: Send + 'static>(v: T) -> Task<T> {
    Task::done(v)
}

impl Backend {
    /// The AM catalog (cached a day on disk; `force` fetches again).
    pub fn catalog(&self, force: bool) -> Task<Reply> {
        match self {
            Backend::Real(ctx) => {
                let ctx = ctx.clone();
                Task::perform(
                    async move {
                        let items = catalog::fetch_catalog(ctx, Some(force))
                            .await
                            .map(|items| items.into_iter().map(Item::from_catalog).collect());
                        // the feed's text, its parse and the core's list are
                        // freed by now: hand their pages back
                        super::trim::release();
                        items
                    },
                    Reply::Catalog,
                )
            }
            Backend::Demo(d) if d.loading => Task::future(async {
                // the skeleton stays: the mock's catalog never answers
                tokio::time::sleep(Duration::from_secs(3600)).await;
                Reply::Catalog(Ok(Vec::new()))
            }),
            Backend::Demo(_) => later(Reply::Catalog(Ok(demo::catalog()))),
        }
    }

    /// eep's apps (`refresh` asks eep's server for a newer list first).
    pub fn eep(&self, refresh: bool) -> Task<Reply> {
        let to_reply = |v: Value| {
            let apps = v
                .get("apps")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Item::from_eep).collect());
            Reply::Eep {
                on: v.get("available").and_then(Value::as_bool).unwrap_or(false),
                apps: apps.unwrap_or_default(),
                error: v
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            }
        };
        match self {
            Backend::Real(_) => Task::perform(eep::eep_available(refresh), to_reply),
            Backend::Demo(d) => later(to_reply(demo::eep_available(d))),
        }
    }

    /// Where eep is ready to install from (`eep doctor`'s `sources`).
    pub fn eep_ready(&self) -> Task<Reply> {
        match self {
            Backend::Real(_) => Task::perform(eep::eep_doctor(), |r| {
                let mut m = HashMap::new();
                if let Some(s) = r
                    .ok()
                    .as_ref()
                    .and_then(|v| v.get("sources"))
                    .and_then(Value::as_object)
                {
                    for (k, v) in s {
                        m.insert(k.clone(), v.as_bool().unwrap_or(false));
                    }
                }
                Reply::EepReady(m)
            }),
            Backend::Demo(_) => later(Reply::EepReady(HashMap::new())),
        }
    }

    /// What is installed: every package name, Komble's packages, Komble's AppImages.
    pub fn installed(&self) -> Task<Reply> {
        match self {
            Backend::Real(ctx) => {
                let (a, b) = (ctx.clone(), ctx.clone());
                Task::batch([
                    Task::perform(pacman::installed_package_names(), |r| {
                        Reply::InstalledNames(r.unwrap_or_default())
                    }),
                    Task::perform(pacman::list_tracked_packages(a), |r| {
                        Reply::Tracked(names(r.unwrap_or_default(), "package"))
                    }),
                    // Komble's registry, and the AppImages eep keeps (a
                    // catalogue install goes through `eep add`)
                    Task::perform(
                        async move {
                            let own = komble_core::appimage::list_appimages(b).await;
                            let mut ids = names(own.unwrap_or_default(), "id");
                            ids.extend(eep::appimage_ids().await);
                            ids
                        },
                        Reply::AppImages,
                    ),
                ])
            }
            Backend::Demo(d) => Task::batch([
                later(Reply::InstalledNames(Vec::new())),
                later(Reply::Tracked(demo::tracked(d))),
                later(Reply::AppImages(demo::appimages(d))),
            ]),
        }
    }

    /// The pending updates the rail counts: `checkupdates` (it syncs a
    /// private copy of the databases — never `pacman -Sy`) and `eep updates
    /// --count`.
    pub fn updates_count(&self) -> Task<Reply> {
        match self {
            Backend::Real(_) => Task::perform(
                async {
                    let packages = pacman::list_upgradable()
                        .await
                        .map(|l| l.len())
                        .unwrap_or(0);
                    let eep = eep::eep_updates(true, false)
                        .await
                        .ok()
                        .and_then(|v| v.get("count").and_then(Value::as_u64))
                        .unwrap_or(0) as usize;
                    (packages, eep)
                },
                |(packages, eep)| Reply::UpdatesCount { packages, eep },
            ),
            Backend::Demo(d) => later(Reply::UpdatesCount {
                packages: demo::upgradable(d),
                eep: demo::eep_update_count(d),
            }),
        }
    }

    /// The repositories and their package counts.
    pub fn sections(&self) -> Task<Reply> {
        match self {
            Backend::Real(_) => Task::perform(pacman::package_repos(), Reply::Sections),
            Backend::Demo(_) => later(Reply::Sections(Ok(demo::sections()))),
        }
    }

    /// Search (or browse) the repositories: `section` "" = every one.
    pub fn browse(&self, seq: u64, query: String, section: String, limit: usize) -> Task<Reply> {
        match self {
            Backend::Real(_) => {
                let q = query.clone();
                Task::perform(
                    async move {
                        pacman::browse_packages(Some(q), Some(section), Some(limit))
                            .await
                            .map(|r| {
                                let items = r
                                    .items
                                    .iter()
                                    .map(|p| {
                                        Item::from_package(
                                            &p.name,
                                            &p.summary,
                                            &p.section,
                                            &p.version,
                                            p.installed,
                                        )
                                    })
                                    .collect();
                                (r.total, items)
                            })
                    },
                    move |result| Reply::Packages {
                        seq,
                        query: query.clone(),
                        result,
                    },
                )
            }
            Backend::Demo(_) => later(Reply::Packages {
                seq,
                result: Ok(demo::browse(&query)),
                query,
            }),
        }
    }

    /// Search the AUR (the AUR RPC: network).
    pub fn aur(&self, seq: u64, query: String) -> Task<Reply> {
        match self {
            Backend::Real(_) => {
                let q = query.clone();
                Task::perform(
                    async move {
                        pacman::aur_search(q).await.map(|r| {
                            let items: Vec<Item> = r
                                .iter()
                                .map(|p| {
                                    Item::from_package(
                                        &p.name,
                                        &p.summary,
                                        &p.section,
                                        &p.version,
                                        p.installed,
                                    )
                                })
                                .collect();
                            (items.len(), items)
                        })
                    },
                    move |result| Reply::Packages {
                        seq,
                        query: query.clone(),
                        result,
                    },
                )
            }
            Backend::Demo(_) => {
                let items = demo::aur();
                later(Reply::Packages {
                    seq,
                    query,
                    result: Ok((items.len(), items)),
                })
            }
        }
    }

    /// The apps picked while installing ewe that still wait.
    pub fn picks(&self) -> Task<Reply> {
        let to_reply = |v: Value| {
            let ok = v.get("available").and_then(Value::as_bool).unwrap_or(false);
            let list = v
                .get("picked")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|p| Pick {
                            pkg: p.get("pkg").and_then(Value::as_str).unwrap_or("").into(),
                            source: p.get("source").and_then(Value::as_str).unwrap_or("").into(),
                        })
                        .filter(|p| !p.pkg.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            Reply::Picks(if ok { list } else { Vec::new() })
        };
        match self {
            Backend::Real(ctx) => Task::perform(picks::install_picks(ctx.clone()), move |r| {
                to_reply(r.unwrap_or(Value::Null))
            }),
            Backend::Demo(d) => later(to_reply(demo::picks(d))),
        }
    }

    /// `[apps.installed]` through `ewe-conf`.
    pub fn manifest(&self) -> Task<Reply> {
        match self {
            Backend::Real(ctx) => Task::perform(de::app_manifest(ctx.clone()), |r| {
                Reply::Manifest(match r {
                    Ok(v) => manifest_of(&v),
                    Err(_) => Manifest::Missing("no-manifest".into()),
                })
            }),
            Backend::Demo(d) => later(Reply::Manifest(manifest_of(&demo::manifest(d)))),
        }
    }

    /// The details the app page shows for `item`.
    pub fn details(&self, item: &Item, token: Option<String>) -> Task<Reply> {
        let id = item.id.clone();
        if item.is_eep() {
            return Task::none();
        }
        if item.is_pkg() {
            // pacman knows an AUR or ewe package only once it is installed
            if (item.section != "aur" && item.section != "ewe") || item.installed {
                return match self {
                    Backend::Real(_) => {
                        let pkg = item.pkg.clone();
                        Task::perform(pacman::package_info(pkg), move |result| {
                            Reply::PackageInfo {
                                id: id.clone(),
                                result,
                            }
                        })
                    }
                    Backend::Demo(_) => later(Reply::PackageInfo {
                        id,
                        result: Ok(demo::package_info()),
                    }),
                };
            }
            return Task::none();
        }
        match self {
            Backend::Real(ctx) => {
                let ctx = ctx.clone();
                if let Some(gh) = item.github.clone() {
                    Task::perform(catalog::resolve_release(ctx, gh, token), move |r| {
                        Reply::Release {
                            id: id.clone(),
                            result: r.map(|rel| (None, rel)),
                        }
                    })
                } else if item.source == "am" {
                    let am = item.id.clone();
                    Task::perform(catalog::resolve_am_app(ctx, am, token), move |r| {
                        Reply::Release {
                            id: id.clone(),
                            result: r.map(|a| (a.github, a.release)),
                        }
                    })
                } else {
                    Task::none()
                }
            }
            Backend::Demo(_) if item.source == "am" => later(Reply::Release {
                id,
                result: Ok(demo::am_release()),
            }),
            Backend::Demo(_) => Task::none(),
        }
    }

    /// What an installed app (an AppImage id or a package) still needs.
    pub fn needs(&self, key: String) -> Task<Reply> {
        match self {
            Backend::Real(_) => {
                let k = key.clone();
                ewe::desktop::blocking(move || needs::app_needs(k)).map(move |v| Reply::Needs {
                    key: key.clone(),
                    needs: needs_of(&v),
                })
            }
            Backend::Demo(d) if d.needs && key.starts_with("stremio-enhanced") => {
                later(Reply::Needs {
                    key,
                    needs: vec![Need {
                        id: "stremio-server".into(),
                        title: "Needs Stremio’s streaming server to play".into(),
                        detail: "Stremio Enhanced looks for it as a Flatpak, which ewe doesn’t use. Komble can put Stremio’s own server (about 7 MB from strem.io) where the app finds it. Restart Stremio Enhanced afterwards.".into(),
                        action: "Get the streaming server".into(),
                    }],
                })
            }
            Backend::Demo(_) => later(Reply::Needs {
                key,
                needs: Vec::new(),
            }),
        }
    }
}

fn names(list: Vec<Value>, key: &str) -> Vec<String> {
    list.iter()
        .filter_map(|v| v.get(key).and_then(Value::as_str).map(String::from))
        .collect()
}

fn needs_of(v: &Value) -> Vec<Need> {
    v.get("needs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|n| !n.get("ok").and_then(Value::as_bool).unwrap_or(false))
                .map(|n| {
                    let s = |k: &str| n.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                    Need {
                        id: s("id"),
                        title: s("title"),
                        detail: s("detail"),
                        action: s("action"),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// ForYou.svelte `readManifest`: packages first, then AppImages.
pub fn manifest_of(m: &Value) -> Manifest {
    if !m.get("available").and_then(Value::as_bool).unwrap_or(false) {
        return Manifest::Missing(
            m.get("reason")
                .and_then(Value::as_str)
                .unwrap_or("no-manifest")
                .to_string(),
        );
    }
    let mut apps = Vec::new();
    for p in m
        .get("packages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        apps.push(ManifestApp {
            name: p
                .get("package")
                .and_then(Value::as_str)
                .unwrap_or("")
                .into(),
            installed: p.get("installed").and_then(Value::as_bool).unwrap_or(false),
            aur: p.get("source").and_then(Value::as_str) == Some("aur"),
            appimage: false,
            id: String::new(),
            github: None,
        });
    }
    for a in m
        .get("appimages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = a
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let name = a
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty())
            .map(String::from);
        apps.push(ManifestApp {
            name: name.unwrap_or_else(|| id.clone()),
            installed: a.get("installed").and_then(Value::as_bool).unwrap_or(false),
            aur: false,
            appimage: true,
            id,
            github: a.get("github").and_then(Value::as_str).map(String::from),
        });
    }
    Manifest::Apps {
        apps,
        skipped: m.get("skipped").and_then(Value::as_u64).unwrap_or(0) as usize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_manifest_reads_packages_then_appimages() {
        let Manifest::Apps { apps, skipped } = manifest_of(&demo::manifest(&Demo::default()))
        else {
            panic!("a manifest")
        };
        assert_eq!(skipped, 3);
        assert_eq!(apps.len(), 7);
        assert_eq!(apps[0].name, "gimp");
        assert!(apps[4].aur && !apps[4].installed);
        assert!(apps[6].appimage && apps[6].github.is_some());
        assert_eq!(
            manifest_of(&json!({"available": false, "reason": "no-ewe-conf"})),
            Manifest::Missing("no-ewe-conf".into())
        );
    }
}
