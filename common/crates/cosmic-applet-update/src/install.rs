//! Updating an install made by `install.sh`, by running the new release's own `install.sh`. The
//! script and the tarball it installs are checked against the release's signed checksums first.

use std::io::{Read as _, Write as _};
use std::process::{Command, Stdio};

use semver::Version;

use crate::verify::Sums;
use crate::{Applet, UpdateError, off_the_runtime, releases_url};

/// Downloads larger than this are refused.
const MAX_DOWNLOAD: u64 = 16 * 1024 * 1024;
const INSTALLER: &str = "install.sh";
const SUMS: &str = "SHA256SUMS";
impl Applet {
    /// Downloads `install.sh` from the release and runs it for that version.
    pub async fn install(self, version: Version) -> Result<(), UpdateError> {
        off_the_runtime(move || self.install_blocking(&version, false)).await
    }

    /// Like [`Applet::install`]; `shown` lets the installer print to the terminal instead of
    /// keeping what it says for the error.
    pub fn install_blocking(self, version: &Version, shown: bool) -> Result<(), UpdateError> {
        let base = format!("{}/download/{}{version}", releases_url(), self.tag_prefix());
        let agent = self.agent();
        let download = |name: &str| fetch(&agent, &format!("{base}/{name}"), name);
        let text = |name: &str| {
            String::from_utf8(download(name)?)
                .map_err(|_| UpdateError::Unsigned(format!("{name} is not text")))
        };
        let sums = Sums::verified(
            self,
            &text(SUMS)?,
            &text(&format!("{SUMS}.minisig"))?,
            version,
        )?;
        let installer = download(INSTALLER)?;
        sums.check(INSTALLER, &installer)?;
        let tarball = sums.hash(&tarball(self, version)?)?;

        // The script comes in on stdin, so it never sits in a shared temporary folder.
        let output = || {
            if shown {
                Stdio::inherit()
            } else {
                Stdio::piped()
            }
        };
        let mut child = installer_command(self, version, tarball)
            .stdin(Stdio::piped())
            .stdout(output())
            .stderr(output())
            .spawn()
            .map_err(|error| UpdateError::Installer(format!("cannot run sh: {error}")))?;
        let cannot_run =
            |error| UpdateError::Installer(format!("cannot run the installer: {error}"));
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&installer).map_err(cannot_run)?;
        }
        let output = child.wait_with_output().map_err(cannot_run)?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::info!(%stdout, %stderr, status = %output.status, "ran install.sh");
        if !output.status.success() {
            return Err(UpdateError::Installer(failure_reason(
                self,
                &stderr,
                output.status,
            )));
        }
        Ok(())
    }
}

/// `sh` reading `install.sh` from stdin to install `version`, whose tarball hashes to `tarball`.
/// Variables that would make the script install from a folder, skipping the download and its
/// check, or uninstall instead, are not passed on.
fn installer_command(applet: Applet, version: &Version, tarball: &str) -> Command {
    let prefix = applet.env_prefix();
    let mut command = Command::new("sh");
    command
        .args(["-s", "--", "--force"])
        .env(format!("{prefix}_VERSION"), version.to_string())
        .env(format!("{prefix}_SHA256"), tarball)
        .env_remove(format!("{prefix}_FROM"))
        .env_remove(format!("{prefix}_UNINSTALL"));
    command
}

fn fetch(agent: &ureq::Agent, url: &str, name: &str) -> Result<Vec<u8>, UpdateError> {
    let response = agent
        .get(url)
        .call()
        .map_err(|error| network(name, &error))?;
    read_capped(response.into_body().into_reader(), name)
}

/// All of `reader`, or an error when it holds more than [`MAX_DOWNLOAD`] bytes.
fn read_capped(reader: impl std::io::Read, name: &str) -> Result<Vec<u8>, UpdateError> {
    let mut body = Vec::new();
    reader
        .take(MAX_DOWNLOAD + 1)
        .read_to_end(&mut body)
        .map_err(|error| network(name, &error))?;
    if u64::try_from(body.len()).map_or(true, |length| length > MAX_DOWNLOAD) {
        return Err(UpdateError::TooLarge {
            name: name.to_owned(),
            limit_mb: MAX_DOWNLOAD / 1024 / 1024,
        });
    }
    Ok(body)
}

fn network(name: &str, error: &dyn std::fmt::Display) -> UpdateError {
    UpdateError::Network {
        what: name.to_owned(),
        reason: error.to_string(),
    }
}

/// The tarball `install.sh` downloads for this machine.
fn tarball(applet: Applet, version: &Version) -> Result<String, UpdateError> {
    match std::env::consts::ARCH {
        arch @ ("x86_64" | "aarch64") => {
            Ok(format!("{}-{version}-{arch}-linux.tar.gz", applet.name))
        }
        other => Err(UpdateError::NoBuild(other.to_owned())),
    }
}

/// The installer's own explanation, without its prefix, or else how it ended.
fn failure_reason(applet: Applet, stderr: &str, status: std::process::ExitStatus) -> String {
    let prefix = format!("{} install: ", applet.name);
    stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map_or_else(
            || format!("the installer stopped ({status})"),
            |line| {
                line.strip_prefix(prefix.as_str())
                    .unwrap_or(line)
                    .to_owned()
            },
        )
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::process::ExitStatusExt as _;

    use std::collections::BTreeMap;

    use super::*;

    const VPN: Applet = Applet::new("cosmic-vpn-applet", "0.1.0");

    #[test]
    fn a_failure_is_told_in_the_installers_words() {
        let failed = std::process::ExitStatus::from_raw(256);
        assert_eq!(
            failure_reason(
                VPN,
                "downloading\ncosmic-vpn-applet install: the download does not match its checksum\n\n",
                failed
            ),
            "the download does not match its checksum"
        );
        assert!(failure_reason(VPN, "", failed).starts_with("the installer stopped"));
    }

    #[test]
    fn the_installer_never_inherits_a_way_around_the_check() {
        let command = installer_command(VPN, &Version::new(1, 2, 3), "abc");
        let envs: BTreeMap<_, _> = command.get_envs().collect();
        let env = |name: &str| envs.get(OsStr::new(name)).copied();
        assert_eq!(env("COSMIC_VPN_APPLET_FROM"), Some(None));
        assert_eq!(env("COSMIC_VPN_APPLET_UNINSTALL"), Some(None));
        assert_eq!(
            env("COSMIC_VPN_APPLET_VERSION"),
            Some(Some(OsStr::new("1.2.3")))
        );
        assert_eq!(
            env("COSMIC_VPN_APPLET_SHA256"),
            Some(Some(OsStr::new("abc")))
        );
    }

    #[test]
    fn downloads_past_the_limit_are_refused_not_cut() {
        let bytes = |length| std::io::repeat(7).take(length);
        let whole = read_capped(bytes(MAX_DOWNLOAD), "install.sh").unwrap();
        assert_eq!(whole.len(), usize::try_from(MAX_DOWNLOAD).unwrap());
        let error = read_capped(bytes(MAX_DOWNLOAD + 1), "install.sh").unwrap_err();
        assert_eq!(error.to_string(), "install.sh is larger than 16 MB");
        assert!(error.is_refused());
    }

    #[test]
    fn the_tarball_names_the_machine() {
        let name = tarball(VPN, &Version::new(1, 2, 3)).unwrap();
        assert!(name.starts_with("cosmic-vpn-applet-1.2.3-") && name.ends_with("-linux.tar.gz"));
    }
}
