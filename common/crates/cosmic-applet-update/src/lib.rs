//! Looking up an applet's latest release on GitHub, and updating an install made by its
//! `install.sh`. The applets of this repository share it: each says which one it is with an
//! [`Applet`].

mod error;
mod install;
mod verify;

pub use error::UpdateError;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use semver::Version;
use serde::Deserialize;

/// The repository every applet is released from.
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const GITHUB: &str = "https://github.com/";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// How often the running applet looks for a newer release.
pub const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// How often a running applet looks whether [`Applet::replaced`] it.
pub const REPLACED_EVERY: Duration = Duration::from_secs(5);

/// The exit code [`restart`] ends the applet with: `EX_TEMPFAIL`, "try again".
pub const RESTART_EXIT_CODE: i32 = 75;

/// Ends the applet so the panel starts it again, from the binary now installed.
///
/// The panel restarts an applet only when it fails: one that exits with 0 has quit, and stays
/// gone until the next login. So this exits with [`RESTART_EXIT_CODE`], and the panel logs it as
/// a failure.
pub fn restart() -> ! {
    tracing::info!("exiting so the panel starts the new version");
    std::process::exit(RESTART_EXIT_CODE)
}

/// Whether a look for a newer release is due, by the wall clock: a timer alone runs late after
/// the machine slept, and a day of it can take a week.
pub fn due(last: Option<SystemTime>, now: SystemTime) -> bool {
    last.is_none_or(|last| {
        now.duration_since(last)
            .is_ok_and(|elapsed| elapsed >= CHECK_EVERY)
    })
}

/// The applet that asks. Its name is the name of its binary and package, e.g.
/// `cosmic-vpn-applet`, and everything else follows from it: the release tags, the repository
/// files, the marker `install.sh` writes and the variables it reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Applet {
    pub name: &'static str,
    /// The running build's version.
    pub version: &'static str,
}

impl Applet {
    /// In the applet: `Applet::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))`.
    pub const fn new(name: &'static str, version: &'static str) -> Self {
        Self { name, version }
    }

    /// The applet's releases are tagged `<name>-v<version>`; the repository holds the other
    /// applets' releases too.
    pub(crate) fn tag_prefix(self) -> String {
        format!("{}-v", self.name)
    }

    /// The marker `install.sh` writes, under the data folder: `method=script` and
    /// `version=<installed version>`.
    fn marker(self) -> String {
        format!("{}/install-method", self.name)
    }

    /// Where the .deb and .rpm put the binary.
    pub fn package_binary(self) -> PathBuf {
        Path::new("/usr/bin").join(self.name)
    }

    /// The repository files the .deb and .rpm install (packaging/repo/), the separator of their
    /// `key: value` or `key=value` lines, and the command that updates from them.
    fn repositories(self) -> [(String, char, &'static str); 2] {
        [
            (
                format!("/etc/apt/sources.list.d/{}.sources", self.name),
                ':',
                "sudo apt update && sudo apt upgrade",
            ),
            (
                format!("/etc/yum.repos.d/{}.repo", self.name),
                '=',
                "sudo dnf upgrade --refresh",
            ),
        ]
    }

    /// The prefix of the variables `install.sh` reads, e.g. `COSMIC_VPN_APPLET`.
    pub(crate) fn env_prefix(self) -> String {
        self.name.to_ascii_uppercase().replace('-', "_")
    }

    /// One agent for the requests of one check or update, so its downloads share their
    /// connections.
    pub(crate) fn agent(self) -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .user_agent(format!("{}/{}", self.name, self.version))
            .build()
            .into()
    }

    /// Asks GitHub for the applet's latest release; `None` when the running build is up to date.
    pub async fn check(self) -> Result<Option<Release>, UpdateError> {
        off_the_runtime(move || self.check_blocking()).await
    }

    pub fn check_blocking(self) -> Result<Option<Release>, UpdateError> {
        let url = releases_api(REPOSITORY).ok_or_else(|| {
            UpdateError::NotARelease(format!("the repository {REPOSITORY} is not on GitHub"))
        })?;
        let releases: Vec<GitHubRelease> = self
            .agent()
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .call()
            .and_then(|mut response| response.body_mut().read_json())
            .map_err(|error| match error {
                ureq::Error::Json(error) => UpdateError::NotARelease(format!(
                    "GitHub's answer is not a list of releases: {error}"
                )),
                error => UpdateError::Network {
                    what: "the releases".to_owned(),
                    reason: error.to_string(),
                },
            })?;
        newer_than(self, releases)
    }

    /// Whether this instance is the one to announce `version`. The panel runs one instance per
    /// panel, and they find the release at the same moment: the first to create a marker under
    /// the runtime folder announces it. Without that folder every instance does.
    pub fn claim_notice(self, version: &Version) -> bool {
        let dirs = directories::BaseDirs::new();
        let Some(runtime) = dirs.as_ref().and_then(directories::BaseDirs::runtime_dir) else {
            return true;
        };
        claim_notice_in(self, runtime, version)
    }

    /// How the binary at `running` was installed. `install.sh` puts it in `XDG_BIN_HOME` or
    /// `~/.local/bin`, as `directories` finds those.
    pub fn install_kind(self, running: Option<&Path>) -> InstallKind {
        if running == Some(self.package_binary().as_path()) {
            return repository(self, |path| std::fs::read_to_string(path).ok());
        }
        let Some(dirs) = directories::BaseDirs::new() else {
            return InstallKind::Other;
        };
        let Some(bin_dir) = dirs.executable_dir() else {
            return InstallKind::Other;
        };
        let marker = std::fs::read_to_string(dirs.data_dir().join(self.marker())).ok();
        kind_of(marker.as_deref(), running, &script_binary(self, bin_dir))
    }

    /// Whether `install.sh` put a newer version in place since the applet found `known` at its
    /// start, from another instance's update or from a shell. The panel runs one instance per
    /// panel and only the updating one restarts itself; the others learn it here. `known` is
    /// kept rather than read again: the script moves a new binary over the old one, and the
    /// running binary's path then names a deleted file.
    pub fn replaced(self, known: &InstallKind) -> bool {
        let InstallKind::Script { installed } = known else {
            return false;
        };
        let now = directories::BaseDirs::new()
            .and_then(|dirs| std::fs::read_to_string(dirs.data_dir().join(self.marker())).ok())
            .and_then(|marker| marker_version(&marker));
        replaced(self.version, installed.as_ref(), now.as_ref())
    }
}

/// Creates `<runtime>/<applet>/notified-<version>`, which only one process can do. A marker that
/// cannot be written leaves the notice to this instance: a duplicate beats none.
fn claim_notice_in(applet: Applet, runtime: &Path, version: &Version) -> bool {
    let dir = runtime.join(applet.name);
    if let Err(error) = std::fs::create_dir_all(&dir) {
        tracing::debug!(%error, "cannot create the notice marker's folder");
        return true;
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(format!("notified-{version}")))
    {
        Ok(_) => true,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => false,
        Err(error) => {
            tracing::debug!(%error, "cannot create the notice marker");
            true
        }
    }
}

/// A published release that is newer than the running build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// The release page, with its notes.
    pub url: String,
}

/// The fields of GitHub's release object that matter here.
#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Runs blocking network work on tokio's blocking threads.
pub(crate) async fn off_the_runtime<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, UpdateError> + Send + 'static,
) -> Result<T, UpdateError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(interrupted(error)))
}

/// Why the blocking work never returned: a bug made it panic, or the runtime shut down.
fn interrupted(error: tokio::task::JoinError) -> UpdateError {
    if !error.is_panic() {
        return UpdateError::Interrupted("The applet is shutting down".to_owned());
    }
    let panic = error.into_panic();
    let message = panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message");
    tracing::error!(message, "the update work panicked");
    UpdateError::Interrupted(format!("The applet hit a bug: {message}"))
}

/// `https://github.com/OWNER/REPO/releases`, where the release pages and their files are.
pub(crate) fn releases_url() -> String {
    format!("{}/releases", REPOSITORY.trim_end_matches('/'))
}

/// The GitHub API endpoint that lists the newest releases of a `https://github.com/OWNER/REPO`
/// repository, newest first. Drafts are not listed without a token.
fn releases_api(repository: &str) -> Option<String> {
    let path = repository.strip_prefix(GITHUB)?.trim_end_matches('/');
    let (owner, repo) = path.split_once('/')?;
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    (valid(owner) && valid(repo))
        .then(|| format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=100"))
}

/// The highest published release of the applet among `releases`, when it is newer than the
/// running build.
fn newer_than(
    applet: Applet,
    releases: Vec<GitHubRelease>,
) -> Result<Option<Release>, UpdateError> {
    let tag_prefix = applet.tag_prefix();
    let (version, latest) = releases
        .into_iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let version = Version::parse(release.tag_name.strip_prefix(&tag_prefix)?).ok()?;
            Some((version, release))
        })
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .ok_or_else(|| {
            UpdateError::NotARelease(format!("GitHub lists no release tagged {tag_prefix}*"))
        })?;
    if !latest.html_url.starts_with(&format!("{}/", releases_url())) {
        return Err(UpdateError::NotARelease(format!(
            "the release page {:?} is not in this repository",
            latest.html_url
        )));
    }
    let current = Version::parse(applet.version).map_err(|error| {
        UpdateError::NotARelease(format!("the running version {:?}: {error}", applet.version))
    })?;
    Ok((version > current).then(|| Release {
        version,
        url: latest.html_url,
    }))
}

/// How the running binary was installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallKind {
    /// By `install.sh`. `installed` is the version the script last put in place: after an
    /// update it is newer than the running one, until the applet starts again.
    Script { installed: Option<Version> },
    /// By the .deb or .rpm, with its repository turned on: the package manager updates it, as
    /// `command` does.
    Repository { command: &'static str },
    /// Built from source, or put in place by hand: only a link to the release helps.
    Other,
}

/// The first repository the package installed that is still turned on.
fn repository(applet: Applet, read: impl Fn(&str) -> Option<String>) -> InstallKind {
    applet
        .repositories()
        .iter()
        .find(|(path, separator, _)| read(path).is_some_and(|text| enabled(&text, *separator)))
        .map_or(InstallKind::Other, |&(_, _, command)| {
            InstallKind::Repository { command }
        })
}

/// Whether a repository file leaves its repository on: apt's `Enabled: no` and dnf's
/// `enabled=0` turn it off.
fn enabled(text: &str, separator: char) -> bool {
    !text.lines().any(|line| {
        line.split_once(separator).is_some_and(|(key, value)| {
            key.trim().eq_ignore_ascii_case("enabled")
                && ["no", "0", "false", "off"]
                    .iter()
                    .any(|off| value.trim().eq_ignore_ascii_case(off))
        })
    })
}

/// Where `install.sh` put the binary, with links resolved as the running binary's path has them.
fn script_binary(applet: Applet, bin_dir: &Path) -> PathBuf {
    let binary = bin_dir.join(applet.name);
    std::fs::canonicalize(&binary).unwrap_or(binary)
}

/// The install kind from the marker's text, the running binary and the one the script put in
/// place.
fn kind_of(marker: Option<&str>, running: Option<&Path>, binary: &Path) -> InstallKind {
    let Some(marker) = marker else {
        return InstallKind::Other;
    };
    if marker_value(marker, "method") != Some("script") || running != Some(binary) {
        return InstallKind::Other;
    }
    InstallKind::Script {
        installed: marker_version(marker),
    }
}

fn marker_value<'a>(marker: &'a str, key: &str) -> Option<&'a str> {
    marker
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .map(str::trim)
}

fn marker_version(marker: &str) -> Option<Version> {
    Version::parse(marker_value(marker, "version")?).ok()
}

/// Whether the version the marker names `now` is newer than the `running` one and was put in
/// place after the applet read `known` at its start. A marker already ahead at the start means a
/// binary the script did not replace: restarting would only start it again.
fn replaced(running: &str, known: Option<&Version>, now: Option<&Version>) -> bool {
    let (Ok(running), Some(now)) = (Version::parse(running), now) else {
        return false;
    };
    now > &running && known != Some(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAG_PREFIX: &str = "cosmic-vpn-applet-v";

    fn vpn(version: &'static str) -> Applet {
        Applet::new("cosmic-vpn-applet", version)
    }

    fn release(tag: &str) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.into(),
            html_url: format!("{REPOSITORY}/releases/tag/{tag}"),
            draft: false,
            prerelease: false,
        }
    }

    #[test]
    fn a_newer_install_since_the_start_replaces_the_running_binary() {
        let v = |minor| Version::new(0, minor, 0);
        assert!(replaced("0.2.0", Some(&v(2)), Some(&v(3))));
        assert!(replaced("0.2.0", None, Some(&v(3))));
        assert!(!replaced("0.2.0", Some(&v(2)), Some(&v(2))));
        assert!(!replaced("0.3.0", Some(&v(2)), Some(&v(3))));
        assert!(!replaced("0.2.0", Some(&v(2)), None));
        assert!(
            !replaced("0.2.0", Some(&v(3)), Some(&v(3))),
            "a marker already ahead at the start never restarts in a loop"
        );
        assert!(!replaced("nightly", Some(&v(2)), Some(&v(3))));
    }

    #[test]
    fn the_marker_names_the_installed_version() {
        assert_eq!(
            marker_version("method=script\nversion=0.3.0\n"),
            Some(Version::new(0, 3, 0))
        );
        assert_eq!(marker_version("method=script\n"), None);
        assert_eq!(marker_version("version=latest\n"), None);
    }

    #[test]
    fn only_a_higher_release_is_offered() {
        let tag = format!("{TAG_PREFIX}0.3.0");
        let found = newer_than(vpn("0.2.0"), vec![release(&tag)])
            .unwrap()
            .unwrap();
        assert_eq!(found.version, Version::new(0, 3, 0));
        assert_eq!(found.url, format!("{REPOSITORY}/releases/tag/{tag}"));
        assert_eq!(newer_than(vpn("0.3.0"), vec![release(&tag)]).unwrap(), None);
        assert_eq!(
            newer_than(vpn("0.3.0"), vec![release(&format!("{TAG_PREFIX}0.2.9"))]).unwrap(),
            None
        );
        let found = newer_than(
            vpn("0.9.0"),
            vec![
                release(&format!("{TAG_PREFIX}0.9.1")),
                release(&format!("{TAG_PREFIX}0.10.0")),
            ],
        )
        .unwrap()
        .unwrap();
        assert_eq!(found.version, Version::new(0, 10, 0));
    }

    #[test]
    fn other_applets_drafts_and_prereleases_are_skipped() {
        let draft = GitHubRelease {
            draft: true,
            ..release(&format!("{TAG_PREFIX}0.5.0"))
        };
        let prerelease = GitHubRelease {
            prerelease: true,
            ..release(&format!("{TAG_PREFIX}0.4.0"))
        };
        let found = newer_than(
            vpn("0.2.0"),
            vec![
                release("other-applet-v9.0.0"),
                release("v9.0.0"),
                release(&format!("{TAG_PREFIX}nightly")),
                draft,
                prerelease,
                release(&format!("{TAG_PREFIX}0.3.0")),
            ],
        )
        .unwrap()
        .unwrap();
        assert_eq!(found.version, Version::new(0, 3, 0));
    }

    #[test]
    fn no_release_of_the_applet_and_foreign_pages_are_refused() {
        assert!(matches!(
            newer_than(vpn("0.2.0"), vec![release("other-applet-v0.3.0")]),
            Err(UpdateError::NotARelease(_))
        ));
        let elsewhere = GitHubRelease {
            html_url: "https://example.com/releases/tag/v9.0.0".into(),
            ..release(&format!("{TAG_PREFIX}9.0.0"))
        };
        assert!(matches!(
            newer_than(vpn("0.2.0"), vec![elsewhere]),
            Err(UpdateError::NotARelease(_))
        ));
    }

    #[test]
    fn the_api_url_comes_from_the_repository() {
        assert_eq!(
            releases_api("https://github.com/owner/repo/").as_deref(),
            Some("https://api.github.com/repos/owner/repo/releases?per_page=100")
        );
        assert!(releases_api(REPOSITORY).is_some());
        assert_eq!(releases_api("https://gitlab.com/owner/repo"), None);
        assert_eq!(releases_api("https://github.com/owner"), None);
        assert_eq!(releases_api("https://github.com/owner/re?po"), None);
    }

    #[test]
    #[ignore = "talks to the GitHub API"]
    fn the_latest_release_can_be_fetched() {
        if let Some(release) = vpn("0.0.1").check_blocking().unwrap() {
            assert!(release.url.starts_with(REPOSITORY));
        }
    }

    #[tokio::test]
    async fn a_panic_is_told_as_a_bug_not_a_cancel() {
        let panicked = off_the_runtime::<()>(|| panic!("boom")).await;
        assert_eq!(
            panicked,
            Err(UpdateError::Interrupted(
                "The applet hit a bug: boom".to_owned()
            ))
        );
        let formatted = off_the_runtime::<()>(|| panic!("{}", 42)).await;
        assert_eq!(
            formatted,
            Err(UpdateError::Interrupted(
                "The applet hit a bug: 42".to_owned()
            ))
        );
    }

    #[test]
    fn a_check_is_due_a_day_after_the_last_by_the_clock() {
        let now = SystemTime::now();
        assert!(due(None, now));
        assert!(!due(Some(now), now));
        assert!(!due(Some(now - Duration::from_secs(60)), now));
        assert!(due(Some(now - CHECK_EVERY), now));
        assert!(
            !due(Some(now + Duration::from_secs(60)), now),
            "a clock set back waits"
        );
    }

    #[test]
    fn only_the_first_instance_announces_a_release() {
        let dir =
            std::env::temp_dir().join(format!("cosmic-vpn-applet-run-{}", std::process::id()));
        let applet = vpn("0.1.0");
        let version = Version::new(0, 3, 0);
        assert!(claim_notice_in(applet, &dir, &version));
        assert!(!claim_notice_in(applet, &dir, &version));
        assert!(claim_notice_in(applet, &dir, &Version::new(0, 4, 0)));
        assert!(
            claim_notice_in(
                Applet::new("cosmic-weather-applet", "0.1.0"),
                &dir,
                &version
            ),
            "each applet announces its own releases"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_linked_bin_folder_is_resolved() {
        let dir =
            std::env::temp_dir().join(format!("cosmic-vpn-applet-bin-{}", std::process::id()));
        let real = dir.join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("cosmic-vpn-applet"), "").unwrap();
        let link = dir.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let resolved = std::fs::canonicalize(real.join("cosmic-vpn-applet")).unwrap();
        assert_eq!(script_binary(vpn("0.1.0"), &link), resolved);
        assert_eq!(
            kind_of(
                Some("method=script"),
                Some(&resolved),
                &script_binary(vpn("0.1.0"), &link)
            ),
            InstallKind::Script { installed: None }
        );
        assert_eq!(
            script_binary(vpn("0.1.0"), &dir.join("none")),
            dir.join("none/cosmic-vpn-applet")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The repository files the applets' packages install: their names and their `enabled` keys
    /// are what the updater reads.
    const PACKAGED: [(&str, &str, &str); 3] = [
        (
            "cosmic-vpn-applet",
            include_str!("../../../../cosmic-vpn-applet/packaging/repo/cosmic-vpn-applet.sources"),
            include_str!("../../../../cosmic-vpn-applet/packaging/repo/cosmic-vpn-applet.repo"),
        ),
        (
            "cosmic-weather-applet",
            include_str!(
                "../../../../cosmic-weather-applet/packaging/repo/cosmic-weather-applet.sources"
            ),
            include_str!(
                "../../../../cosmic-weather-applet/packaging/repo/cosmic-weather-applet.repo"
            ),
        ),
        (
            "cosmic-network-applet",
            include_str!(
                "../../../../cosmic-network-applet/packaging/repo/cosmic-network-applet.sources"
            ),
            include_str!(
                "../../../../cosmic-network-applet/packaging/repo/cosmic-network-applet.repo"
            ),
        ),
    ];

    fn files<'a>(files: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        |path| {
            files
                .iter()
                .find(|(name, _)| *name == path)
                .map(|(_, text)| (*text).to_owned())
        }
    }

    #[test]
    fn a_package_with_its_repository_updates_through_the_package_manager() {
        for (name, apt, dnf) in PACKAGED {
            let applet = Applet::new(name, "0.1.0");
            let [(apt_path, _, apt_command), (dnf_path, _, dnf_command)] = applet.repositories();
            assert_eq!(
                repository(applet, files(&[(&apt_path, apt)])),
                InstallKind::Repository {
                    command: apt_command
                }
            );
            assert_eq!(
                repository(applet, files(&[(&dnf_path, dnf)])),
                InstallKind::Repository {
                    command: dnf_command
                }
            );
        }
    }

    #[test]
    fn a_turned_off_or_missing_repository_leaves_the_release_page() {
        for (name, apt, dnf) in PACKAGED {
            let applet = Applet::new(name, "0.1.0");
            let [(apt_path, ..), (dnf_path, ..)] = applet.repositories();
            let apt_off = format!("{apt}Enabled: no\n");
            let dnf_off = dnf.replace("enabled=1", "enabled = 0");
            assert_ne!(dnf_off, dnf, "{name}.repo turns its repository on");
            assert_eq!(
                repository(applet, files(&[(&apt_path, &apt_off)])),
                InstallKind::Other
            );
            assert_eq!(
                repository(applet, files(&[(&dnf_path, &dnf_off)])),
                InstallKind::Other
            );
            assert_eq!(repository(applet, files(&[])), InstallKind::Other);
        }
    }

    #[test]
    fn the_names_follow_from_the_applets_name() {
        let applet = vpn("0.1.0");
        assert_eq!(applet.tag_prefix(), TAG_PREFIX);
        assert_eq!(applet.env_prefix(), "COSMIC_VPN_APPLET");
        assert_eq!(applet.marker(), "cosmic-vpn-applet/install-method");
        assert_eq!(
            applet.package_binary(),
            Path::new("/usr/bin/cosmic-vpn-applet")
        );
        assert_eq!(
            applet.install_kind(Some(Path::new("/nowhere/cosmic-vpn-applet"))),
            InstallKind::Other
        );
    }

    #[test]
    fn only_the_script_installed_binary_is_a_script_install() {
        let bin = Path::new("/home/me/.local/bin");
        let binary = bin.join("cosmic-vpn-applet");
        let marker = "method=script\nversion=0.2.0\n";
        assert_eq!(
            kind_of(Some(marker), Some(&binary), &binary),
            InstallKind::Script {
                installed: Some(Version::new(0, 2, 0))
            }
        );
        let elsewhere =
            Path::new("/home/me/src/cosmic-vpn-applet/target/release/cosmic-vpn-applet");
        assert_eq!(
            kind_of(Some(marker), Some(elsewhere), &binary),
            InstallKind::Other
        );
        assert_eq!(kind_of(None, Some(&binary), &binary), InstallKind::Other);
        assert_eq!(
            kind_of(Some("method=package"), Some(&binary), &binary),
            InstallKind::Other
        );
        assert_eq!(
            kind_of(Some("method=script"), Some(&binary), &binary),
            InstallKind::Script { installed: None }
        );
    }
}
