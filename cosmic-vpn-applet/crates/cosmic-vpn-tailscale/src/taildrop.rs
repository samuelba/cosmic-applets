//! Taildrop: sending files to other devices and saving the ones that come in.

use std::path::{Path, PathBuf};

use cosmic_vpn_core::Error;
use futures::StreamExt as _;
use hyper::Method;
use tokio::io::AsyncWriteExt as _;

use crate::Tailscale;
use crate::client::{self, escape};
use crate::types::{FileTargetJson, WaitingFileJson};

/// A file waiting in the inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingFile {
    pub name: String,
    pub size: u64,
}

/// A device that accepts files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTarget {
    /// The stable node ID.
    pub id: String,
    pub name: String,
    pub online: bool,
}

impl Tailscale {
    pub async fn waiting_files(&self) -> Result<Vec<WaitingFile>, Error> {
        let files: Vec<WaitingFileJson> = self.client.get_json("files/").await?;
        Ok(files
            .into_iter()
            .map(|file| WaitingFile {
                name: file.name,
                size: file.size,
            })
            .collect())
    }

    pub async fn file_targets(&self) -> Result<Vec<FileTarget>, Error> {
        let targets: Vec<FileTargetJson> = self.client.get_json("file-targets").await?;
        let mut targets: Vec<FileTarget> = targets
            .into_iter()
            .map(|target| {
                let node = target.node;
                let name = Some(node.computed_name)
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| node.name.split('.').next().unwrap_or_default().to_owned());
                FileTarget {
                    id: node.stable_id,
                    name,
                    online: node.online.unwrap_or(true),
                }
            })
            .collect();
        targets.sort_by(|a, b| {
            b.online
                .cmp(&a.online)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(targets)
    }

    /// Sends the file at `path` to the device `target` (its stable ID).
    pub async fn send_file(&self, target: &str, path: &Path) -> Result<(), Error> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::Daemon(format!("{} has no usable file name", path.display())))?;
        let file = tokio::fs::File::open(path)
            .await
            .map_err(|error| Error::Daemon(format!("cannot read {}: {error}", path.display())))?;
        let length = file
            .metadata()
            .await
            .map_err(|error| Error::Daemon(format!("cannot read {}: {error}", path.display())))?
            .len();
        self.client
            .send(
                Method::PUT,
                &format!("file-put/{}/{}", escape(target), escape(name)),
                client::reader_body(file),
                Some(length),
            )
            .await
            .map(drop)
    }

    /// Moves a waiting file into `dir`, under a name no other file there has, and returns
    /// where it went.
    pub async fn save_file(&self, name: &str, dir: &Path) -> Result<PathBuf, Error> {
        check_name(name)?;
        let io = |error: std::io::Error| Error::Daemon(format!("cannot save {name}: {error}"));
        tokio::fs::create_dir_all(dir).await.map_err(io)?;
        let partial = dir.join(format!(".{name}.part"));
        let mut chunks = Box::pin(
            self.client
                .stream(&format!("files/{}", escape(name)))
                .await?,
        );
        let mut file = tokio::fs::File::create(&partial).await.map_err(io)?;
        let written = async {
            while let Some(chunk) = chunks.next().await {
                file.write_all(&chunk?).await.map_err(io)?;
            }
            file.flush().await.map_err(io)
        }
        .await;
        if let Err(error) = written {
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(error);
        }
        let target = unique_path(dir, name);
        tokio::fs::rename(&partial, &target).await.map_err(io)?;
        self.delete_file(name).await?;
        Ok(target)
    }

    pub async fn delete_file(&self, name: &str) -> Result<(), Error> {
        check_name(name)?;
        self.client
            .call(Method::DELETE, &format!("files/{}", escape(name)), None)
            .await
            .map(drop)
    }
}

/// tailscaled only hands out plain names, but a name is a path here, so check.
fn check_name(name: &str) -> Result<(), Error> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err(Error::Protocol(format!("unusable file name {name:?}")));
    }
    Ok(())
}

/// `dir/name`, or `dir/name (1).ext` and so on when that is taken.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    };
    (1..=u32::MAX)
        .map(|n| dir.join(format!("{stem} ({n}){extension}")))
        .find(|path| !path.exists())
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_checked() {
        assert!(check_name("photo.jpg").is_ok());
        assert!(check_name(".hidden").is_ok());
        for bad in ["", ".", "..", "a/b", "../x", "a\0b"] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn unique_paths_number_the_copies() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(unique_path(dir.path(), "a.txt"), dir.path().join("a.txt"));
        std::fs::write(dir.path().join("a.txt"), "").unwrap();
        assert_eq!(
            unique_path(dir.path(), "a.txt"),
            dir.path().join("a (1).txt")
        );
        std::fs::write(dir.path().join("a (1).txt"), "").unwrap();
        assert_eq!(
            unique_path(dir.path(), "a.txt"),
            dir.path().join("a (2).txt")
        );
        std::fs::write(dir.path().join("README"), "").unwrap();
        assert_eq!(
            unique_path(dir.path(), "README"),
            dir.path().join("README (1)")
        );
        std::fs::write(dir.path().join(".env"), "").unwrap();
        assert_eq!(unique_path(dir.path(), ".env"), dir.path().join(".env (1)"));
    }
}
