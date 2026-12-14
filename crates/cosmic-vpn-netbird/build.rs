//! Compiles NetBird's daemon.proto with protox, so the build needs no protoc. With the
//! `test-server` feature it also generates a server for the calls the applet makes, which the
//! tests run as a stand-in daemon.

use std::path::PathBuf;

/// The calls the applet makes; the test server implements only these.
const USED: &[&str] = &[
    "Login",
    "WaitSSOLogin",
    "Up",
    "Down",
    "Status",
    "SubscribeStatus",
    "GetConfig",
    "SetConfig",
    "ListNetworks",
    "SelectNetworks",
    "DeselectNetworks",
    "ListProfiles",
    "SwitchProfile",
    "GetActiveProfile",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=proto/daemon.proto");
    let files = protox::compile(["proto/daemon.proto"], ["proto"])?;
    tonic_prost_build::configure()
        .build_server(false)
        .build_transport(false)
        .compile_fds(files.clone())?;

    if std::env::var_os("CARGO_FEATURE_TEST_SERVER").is_some() {
        let out = PathBuf::from(std::env::var("OUT_DIR")?).join("test_server");
        std::fs::create_dir_all(&out)?;
        let mut trimmed = files;
        for file in &mut trimmed.file {
            for service in &mut file.service {
                service.method.retain(|method| {
                    method
                        .name
                        .as_deref()
                        .is_some_and(|name| USED.contains(&name))
                });
            }
        }
        tonic_prost_build::configure()
            .build_client(false)
            .build_server(true)
            .build_transport(false)
            .extern_path(".daemon", "crate::proto")
            .out_dir(out)
            .compile_fds(trimmed)?;
    }
    Ok(())
}
