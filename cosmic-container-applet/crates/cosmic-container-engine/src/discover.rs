//! Where each engine's socket is, and whether the engine is installed at all.

use std::ffi::OsString;
use std::path::PathBuf;

use cosmic_container_core::Engine;

const DOCKER_SYSTEM: &str = "/var/run/docker.sock";

/// An engine's socket, which may be off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub engine: Engine,
    pub socket: PathBuf,
    /// Its socket is there, or its program is: the applet then shows the engine.
    pub installed: bool,
}

/// What finding the sockets reads, which the tests make up.
#[derive(Debug, Clone, Default)]
pub struct Env {
    pub docker_host: Option<String>,
    pub container_host: Option<String>,
    pub runtime_dir: Option<PathBuf>,
    pub path: Option<OsString>,
    /// Where Docker's system socket is.
    pub docker_system: PathBuf,
}

impl Env {
    pub fn current() -> Self {
        Self {
            docker_host: std::env::var("DOCKER_HOST").ok(),
            container_host: std::env::var("CONTAINER_HOST").ok(),
            runtime_dir: std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from),
            path: std::env::var_os("PATH"),
            docker_system: PathBuf::from(DOCKER_SYSTEM),
        }
    }

    fn has_program(&self, name: &str) -> bool {
        find_program(self.path.as_ref(), name).is_some()
    }
}

/// Docker's and Podman's sockets on this computer.
pub fn sockets() -> Vec<Found> {
    sockets_in(&Env::current())
}

pub fn sockets_in(env: &Env) -> Vec<Found> {
    Engine::ALL
        .into_iter()
        .map(|engine| {
            let socket = match engine {
                Engine::Docker => docker(env),
                Engine::Podman => podman(env),
            };
            let installed = socket.exists() || env.has_program(engine.program());
            Found {
                engine,
                socket,
                installed,
            }
        })
        .collect()
}

/// A `unix://` address; other kinds, such as `tcp://` or `ssh://`, are not for this applet.
fn unix(address: Option<&String>) -> Option<PathBuf> {
    let path = address?.strip_prefix("unix://")?;
    (!path.is_empty()).then(|| PathBuf::from(path))
}

fn docker(env: &Env) -> PathBuf {
    if let Some(path) = unix(env.docker_host.as_ref()) {
        return path;
    }
    let rootless = env.runtime_dir.as_ref().map(|dir| dir.join("docker.sock"));
    match rootless {
        Some(rootless) if !env.docker_system.exists() && rootless.exists() => rootless,
        _ => env.docker_system.clone(),
    }
}

fn podman(env: &Env) -> PathBuf {
    if let Some(path) = unix(env.container_host.as_ref()) {
        return path;
    }
    env.runtime_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from("/run/user").join(uid()))
        .join("podman/podman.sock")
}

/// This user's ID, from the runtime directory systemd made for it.
fn uid() -> String {
    std::fs::metadata("/proc/self")
        .ok()
        .map(|meta| std::os::unix::fs::MetadataExt::uid(&meta).to_string())
        .unwrap_or_default()
}

pub fn find_program(path: Option<&OsString>, name: &str) -> Option<PathBuf> {
    path.into_iter()
        .flat_map(std::env::split_paths)
        .chain(["/usr/bin".into(), "/usr/local/bin".into()])
        .map(|dir: PathBuf| dir.join(name))
        .find(|file| file.is_file())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn env(dir: &Path) -> Env {
        Env {
            runtime_dir: Some(dir.join("run")),
            path: Some(OsString::from(dir.join("bin"))),
            docker_system: dir.join("docker.sock"),
            ..Env::default()
        }
    }

    #[test]
    fn sockets_are_where_the_engines_put_them() {
        let dir = tempfile::tempdir().unwrap();
        let found = sockets_in(&env(dir.path()));
        assert_eq!(found[0].engine, Engine::Docker);
        assert_eq!(found[0].socket, dir.path().join("docker.sock"));
        assert_eq!(found[1].socket, dir.path().join("run/podman/podman.sock"));
    }

    #[test]
    fn the_environment_points_elsewhere() {
        let dir = tempfile::tempdir().unwrap();
        let env = Env {
            docker_host: Some("unix:///tmp/d.sock".into()),
            container_host: Some("unix:///tmp/p.sock".into()),
            ..env(dir.path())
        };
        let found = sockets_in(&env);
        assert_eq!(found[0].socket, PathBuf::from("/tmp/d.sock"));
        assert_eq!(found[1].socket, PathBuf::from("/tmp/p.sock"));
        let remote = Env {
            docker_host: Some("tcp://10.0.0.2:2375".into()),
            ..env.clone()
        };
        assert_eq!(
            sockets_in(&remote)[0].socket,
            dir.path().join("docker.sock")
        );
    }

    #[test]
    fn rootless_docker_is_used_without_the_system_one() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("run")).unwrap();
        std::fs::write(dir.path().join("run/docker.sock"), "").unwrap();
        let found = sockets_in(&env(dir.path()));
        assert_eq!(found[0].socket, dir.path().join("run/docker.sock"));
        assert!(found[0].installed);
    }

    #[test]
    fn a_program_or_a_socket_makes_an_engine_installed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("bin")).unwrap();
        std::fs::write(dir.path().join("bin/podman"), "").unwrap();
        let found = sockets_in(&Env {
            path: Some(OsString::from(dir.path().join("bin"))),
            ..env(dir.path())
        });
        assert!(found[1].installed);
        assert_eq!(
            find_program(Some(&OsString::from(dir.path().join("bin"))), "podman"),
            Some(dir.path().join("bin/podman"))
        );
        assert!(find_program(None, "surely-no-such-program").is_none());
    }
}
