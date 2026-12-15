//! The release's checksums, trusted once their signature checks out against the release key.

use std::collections::BTreeMap;

use minisign_verify::{PublicKey, Signature};
use semver::Version;
use sha2::{Digest, Sha256};

use crate::{Applet, UpdateError};

/// The release key's public half, which signs every applet's releases: the second line of
/// packaging/minisign.pub. CI checks that the two match. Empty until the key exists; then nothing
/// is installed, as nothing can be checked.
const RELEASE_KEY: &str = "RWS9nPJ9+Jg6gMqSWh7mTdfAZsTHB9I8KbsDYAlCgfacQXjXFxM5iBwz";

/// The checksums of one release, after their signature was checked. The signature's trusted
/// comment names the applet and the version, so neither another applet's signed checksums nor an
/// older release's can stand in for this one's.
#[derive(Debug)]
pub struct Sums(BTreeMap<String, String>);

impl Sums {
    pub fn verified(
        applet: Applet,
        sums: &str,
        signature: &str,
        version: &Version,
    ) -> Result<Self, UpdateError> {
        if RELEASE_KEY.is_empty() {
            return Err(UpdateError::Unsigned(
                "this build has no release key".to_owned(),
            ));
        }
        Self::verified_with(RELEASE_KEY, applet, sums, signature, version)
    }

    fn verified_with(
        key: &str,
        applet: Applet,
        sums: &str,
        signature: &str,
        version: &Version,
    ) -> Result<Self, UpdateError> {
        let key = PublicKey::from_base64(key.trim()).map_err(|error| {
            UpdateError::Unsigned(format!("the release key is unreadable: {error}"))
        })?;
        let signature = Signature::decode(signature).map_err(|error| {
            UpdateError::Unsigned(format!("the signature is unreadable: {error}"))
        })?;
        key.verify(sums.as_bytes(), &signature, false)
            .map_err(|_| UpdateError::Unsigned("the signature does not match".to_owned()))?;
        let expected = format!("{} {version}", applet.name);
        if signature.trusted_comment() != expected {
            return Err(UpdateError::WrongVersion {
                signed: signature.trusted_comment().to_owned(),
                expected,
            });
        }
        Ok(Self(parse(sums)))
    }

    pub fn hash(&self, name: &str) -> Result<&str, UpdateError> {
        self.0
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| UpdateError::Unlisted(name.to_owned()))
    }

    pub fn check(&self, name: &str, content: &[u8]) -> Result<(), UpdateError> {
        if sha256_hex(content) == self.hash(name)? {
            Ok(())
        } else {
            Err(UpdateError::Checksum(name.to_owned()))
        }
    }
}

/// `sha256sum` lines: the hash, a space, then a space (text) or `*` (binary) and the name.
fn parse(sums: &str) -> BTreeMap<String, String> {
    sums.lines()
        .filter_map(|line| {
            let (hash, name) = line.split_once(' ')?;
            let name = name.strip_prefix([' ', '*'])?;
            (hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
                .then(|| (name.to_owned(), hash.to_ascii_lowercase()))
        })
        .collect()
}

fn sha256_hex(content: &[u8]) -> String {
    use std::fmt::Write as _;
    Sha256::digest(content)
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VPN: Applet = Applet::new("cosmic-vpn-applet", "0.1.0");
    const WEATHER: Applet = Applet::new("cosmic-weather-applet", "0.1.0");

    #[test]
    fn release_key_parses() {
        if !RELEASE_KEY.is_empty() {
            assert!(PublicKey::from_base64(RELEASE_KEY).is_ok());
        }
    }

    #[test]
    fn checksum_lines_parse() {
        let hash = "a".repeat(64);
        let sums = parse(&format!(
            "{hash}  install.sh\n{hash} *cosmic-vpn-applet.tar.gz\nnot a line\n{}  short\n",
            "b".repeat(10)
        ));
        assert_eq!(sums.len(), 2);
        assert_eq!(sums["cosmic-vpn-applet.tar.gz"], hash);
    }

    #[test]
    fn hashes_are_lowercase_hex() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    /// A throwaway key made for this test with `minisign -G -W`, not the release key.
    const TEST_KEY: &str = "RWSw3qu/A25EqnUrr3fjRR7l68LCDkLJOJ+f+ifrvEJE7Ot3CzAYGHWH";
    const TEST_SUMS: &str =
        "56a79f3b115448072387c2480044bfa2cf8f90e4f5fddd8c943b4e051b81f80b  install.sh\n";
    const TEST_SIGNATURE: &str = "untrusted comment: signature from minisign secret key
RUSw3qu/A25Eqn+lVuoA73HVJ9q6TgHd8/kYySTDfArhEZS8/tmJF0at8T2scGE3zZYphlXqcgf9LfRKIL2nyKZdzWPwwU6y0A0=
trusted comment: cosmic-vpn-applet 1.2.3
druvN0264dY9FYx+45SMMt8/ovoyPBnmlO2P2BAlv+54bzSY8J/fET8FBAgMRIldM6SaMGY0qrdUE9K1jATGDw==
";

    #[test]
    fn signed_checksums_are_accepted_for_their_version_only() {
        let sums = Sums::verified_with(
            TEST_KEY,
            VPN,
            TEST_SUMS,
            TEST_SIGNATURE,
            &Version::new(1, 2, 3),
        )
        .unwrap();
        assert!(sums.check("install.sh", b"echo hi").is_ok());
        let replayed = Sums::verified_with(
            TEST_KEY,
            VPN,
            TEST_SUMS,
            TEST_SIGNATURE,
            &Version::new(1, 2, 4),
        );
        assert_eq!(
            replayed.unwrap_err(),
            UpdateError::WrongVersion {
                signed: "cosmic-vpn-applet 1.2.3".to_owned(),
                expected: "cosmic-vpn-applet 1.2.4".to_owned(),
            }
        );
        let another_applet = Sums::verified_with(
            TEST_KEY,
            WEATHER,
            TEST_SUMS,
            TEST_SIGNATURE,
            &Version::new(1, 2, 3),
        );
        assert_eq!(
            another_applet.unwrap_err(),
            UpdateError::WrongVersion {
                signed: "cosmic-vpn-applet 1.2.3".to_owned(),
                expected: "cosmic-weather-applet 1.2.3".to_owned(),
            }
        );
        let tampered = TEST_SUMS.replace("install.sh", "install.sh.evil");
        assert!(matches!(
            Sums::verified_with(
                TEST_KEY,
                VPN,
                &tampered,
                TEST_SIGNATURE,
                &Version::new(1, 2, 3)
            ),
            Err(UpdateError::Unsigned(_))
        ));
    }

    #[test]
    fn unsigned_checksums_are_refused() {
        let version = Version::new(1, 2, 3);
        assert!(matches!(
            Sums::verified_with("not a key", VPN, "", "", &version),
            Err(UpdateError::Unsigned(_))
        ));
        assert!(matches!(
            Sums::verified(VPN, TEST_SUMS, TEST_SIGNATURE, &version),
            Err(UpdateError::Unsigned(_))
        ));
        let sums = Sums(parse(&format!("{}  install.sh", sha256_hex(b"echo hi"))));
        assert!(sums.check("install.sh", b"echo hi").is_ok());
        assert_eq!(
            sums.check("install.sh", b"rm -rf /"),
            Err(UpdateError::Checksum("install.sh".to_owned()))
        );
        assert_eq!(
            sums.hash("missing"),
            Err(UpdateError::Unlisted("missing".to_owned()))
        );
    }
}
