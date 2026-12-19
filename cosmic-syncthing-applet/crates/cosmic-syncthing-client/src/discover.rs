//! The Syncthing of this user, from its own `config.xml`: where its GUI listens and its API key.
//! The key is read from there each time, so it never has to be copied anywhere.

use std::path::{Path, PathBuf};

use cosmic_syncthing_core::Error;
use serde::Deserialize;
use tokio_rustls::rustls::pki_types::CertificateDer;
use tokio_rustls::rustls::pki_types::pem::PemObject as _;

/// The GUI's certificate, next to `config.xml`.
const CERTIFICATE: &str = "https-cert.pem";

#[derive(Clone, PartialEq, Eq)]
pub struct Local {
    pub url: String,
    pub api_key: String,
    pub config: PathBuf,
    /// The fingerprint of the GUI's own certificate, when it uses HTTPS.
    pub cert_sha256: Option<String>,
}

impl std::fmt::Debug for Local {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Local")
            .field("url", &self.url)
            .field("config", &self.config)
            .field("cert_sha256", &self.cert_sha256)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Configuration {
    gui: Gui,
}

#[derive(Deserialize)]
struct Gui {
    #[serde(rename = "@enabled", default = "yes")]
    enabled: bool,
    #[serde(rename = "@tls", default)]
    tls: bool,
    #[serde(default)]
    address: String,
    #[serde(default)]
    apikey: String,
}

fn yes() -> bool {
    true
}

/// Where Syncthing keeps its config, newest layout first: `STHOMEDIR`, then the state
/// directory that Syncthing 1.27 moved to, then the config directory it used before.
pub fn candidates(env: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let var = |name: &str| {
        env(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let home = var("HOME");
    let mut folders = Vec::new();
    folders.extend(var("STHOMEDIR"));
    folders.extend(
        var("XDG_STATE_HOME")
            .or_else(|| home.as_ref().map(|home| home.join(".local/state")))
            .map(|state| state.join("syncthing")),
    );
    folders.extend(
        var("XDG_CONFIG_HOME")
            .or_else(|| home.as_ref().map(|home| home.join(".config")))
            .map(|config| config.join("syncthing")),
    );
    folders
        .into_iter()
        .map(|folder| folder.join("config.xml"))
        .collect()
}

/// This user's Syncthing, when one is set up and its GUI listens on TCP.
pub fn discover() -> Option<Local> {
    discover_in(&candidates(|name| std::env::var(name).ok()))
}

pub fn discover_in(candidates: &[PathBuf]) -> Option<Local> {
    candidates.iter().find_map(|path| {
        let text = std::fs::read_to_string(path).ok()?;
        read(&text, path)
            .inspect_err(|error| tracing::info!(%error, path = %path.display(), "Syncthing config"))
            .ok()
    })
}

pub fn read(xml: &str, path: &Path) -> Result<Local, Error> {
    let config: Configuration = quick_xml::de::from_str(xml)
        .map_err(|error| Error::Protocol(format!("config.xml: {error}")))?;
    let gui = config.gui;
    if !gui.enabled {
        return Err(Error::Service("Syncthing's GUI is turned off".to_owned()));
    }
    if gui.apikey.trim().is_empty() {
        return Err(Error::NoKey);
    }
    let url = url(gui.address.trim(), gui.tls).ok_or_else(|| {
        Error::Service(format!("Syncthing's GUI listens at {}", gui.address.trim()))
    })?;
    let cert_sha256 = path.parent().filter(|_| gui.tls).and_then(certificate_pin);
    Ok(Local {
        url,
        api_key: gui.apikey.trim().to_owned(),
        config: path.to_owned(),
        cert_sha256,
    })
}

/// The fingerprint of the certificate Syncthing keeps in `folder` for its GUI.
fn certificate_pin(folder: &Path) -> Option<String> {
    let path = folder.join(CERTIFICATE);
    CertificateDer::from_pem_file(&path)
        .inspect_err(|error| tracing::info!(%error, path = %path.display(), "no GUI certificate"))
        .ok()
        .map(|certificate| crate::fingerprint(&certificate))
}

/// The address to reach a GUI that listens at `address`; none for a Unix socket.
fn url(address: &str, tls: bool) -> Option<String> {
    if address.is_empty() || address.starts_with("unix") || address.starts_with('/') {
        return None;
    }
    let (host, port) = address.rsplit_once(':')?;
    let host = match host {
        "" | "0.0.0.0" => "127.0.0.1",
        "[::]" => "[::1]",
        host => host,
    };
    let scheme = if tls { "https" } else { "http" };
    Some(format!("{scheme}://{host}:{port}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"<configuration version="51">
    <folder id="abc" label="Docs" path="/home/user/Docs" type="sendreceive">
        <device id="AAAAAAA"></device>
    </folder>
    <device id="AAAAAAA" name="desktop"><address>dynamic</address></device>
    <gui enabled="true" tls="false" sendBasicAuthPrompt="false">
        <address>127.0.0.1:8384</address>
        <user>user</user>
        <apikey>made-up-key</apikey>
        <theme>default</theme>
    </gui>
    <options><listenAddress>default</listenAddress></options>
</configuration>"#;

    fn local(xml: &str) -> Result<Local, Error> {
        read(xml, Path::new("/config.xml"))
    }

    #[test]
    fn the_gui_address_and_key_are_found() {
        let local = local(CONFIG).unwrap();
        assert_eq!(local.url, "http://127.0.0.1:8384");
        assert_eq!(local.api_key, "made-up-key");
        assert!(!format!("{local:?}").contains("made-up-key"));
    }

    #[test]
    fn any_address_means_this_machine() {
        assert_eq!(url("0.0.0.0:8384", true).unwrap(), "https://127.0.0.1:8384");
        assert_eq!(url("[::]:8384", false).unwrap(), "http://[::1]:8384");
        assert_eq!(url(":8384", false).unwrap(), "http://127.0.0.1:8384");
        assert_eq!(url("nas.lan:8384", false).unwrap(), "http://nas.lan:8384");
        assert_eq!(url("unix:///run/st.sock", false), None);
        assert_eq!(url("/run/st.sock", false), None);
        assert_eq!(url("", false), None);
    }

    #[test]
    fn a_gui_that_is_off_or_keyless_is_no_use() {
        let off = CONFIG.replace(r#"enabled="true""#, r#"enabled="false""#);
        assert!(matches!(local(&off), Err(Error::Service(_))));
        let keyless = CONFIG.replace("<apikey>made-up-key</apikey>", "");
        assert_eq!(local(&keyless), Err(Error::NoKey));
        let socket = CONFIG.replace("127.0.0.1:8384", "unix:///run/st.sock");
        assert!(matches!(local(&socket), Err(Error::Service(_))));
        assert!(matches!(local("<nonsense"), Err(Error::Protocol(_))));
    }

    #[test]
    fn the_state_directory_comes_before_the_config_directory() {
        let env = |name: &str| match name {
            "HOME" => Some("/home/user".to_owned()),
            "XDG_CONFIG_HOME" => Some(String::new()),
            _ => None,
        };
        assert_eq!(
            candidates(env),
            [
                PathBuf::from("/home/user/.local/state/syncthing/config.xml"),
                PathBuf::from("/home/user/.config/syncthing/config.xml"),
            ]
        );
        let custom = |name: &str| (name == "STHOMEDIR").then(|| "/srv/st".to_owned());
        assert_eq!(candidates(custom), [PathBuf::from("/srv/st/config.xml")]);
    }

    #[test]
    fn a_gui_with_tls_is_pinned_to_its_own_certificate() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config.xml");
        std::fs::write(&config, CONFIG.replace(r#"tls="false""#, r#"tls="true""#)).unwrap();
        assert_eq!(
            discover_in(std::slice::from_ref(&config))
                .unwrap()
                .cert_sha256,
            None
        );

        let made = rcgen::generate_simple_self_signed(vec!["syncthing".to_owned()]).unwrap();
        std::fs::write(dir.path().join(CERTIFICATE), made.cert.pem()).unwrap();
        let local = discover_in(std::slice::from_ref(&config)).unwrap();
        assert_eq!(local.url, "https://127.0.0.1:8384");
        assert_eq!(local.cert_sha256, Some(crate::fingerprint(made.cert.der())));

        std::fs::write(&config, CONFIG).unwrap();
        assert_eq!(discover_in(&[config]).unwrap().cert_sha256, None);
    }

    #[test]
    fn a_broken_certificate_pins_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(CERTIFICATE), "not a certificate").unwrap();
        assert_eq!(certificate_pin(dir.path()), None);
    }

    #[test]
    fn the_first_readable_config_wins() {
        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("broken.xml");
        std::fs::write(&broken, "<configuration/>").unwrap();
        let good = dir.path().join("config.xml");
        std::fs::write(&good, CONFIG).unwrap();
        let missing = dir.path().join("missing.xml");
        let found = discover_in(&[missing, broken, good.clone()]).unwrap();
        assert_eq!(found.config, good);
        assert_eq!(discover_in(&[]), None);
    }
}
