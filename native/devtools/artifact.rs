use crate::{
    compat::hash::sha256,
    error::{NumeraError, Result},
    files::paths::safe_relative,
};
use serde::Deserialize;
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// Executable members of an already validated distribution inventory. Only the
/// root POSIX launcher is executable outside the bin directory.
pub fn executable_member(name: &str) -> bool {
    name == "run.sh" || name.starts_with("bin/")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: String,
    pub target: String,
    pub source_sha: String,
    pub publisher: String,
    pub binary_sha256: String,
    pub files: Vec<Member>,
}
pub struct Prepared {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub manifest_bytes: Vec<u8>,
}
fn invalid() -> NumeraError {
    NumeraError::new(
        "invalid_artifact",
        "Prepared artifact identity, signature, target or member integrity is invalid; no installation was changed.",
    )
}
fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
pub fn target() -> &'static str {
    match (std::env::consts::ARCH, std::env::consts::OS) {
        ("x86_64", "windows") => "x86_64-pc-windows-msvc",
        ("aarch64", "windows") => "aarch64-pc-windows-msvc",
        ("x86_64", "linux") => "x86_64-unknown-linux-gnu",
        ("aarch64", "linux") => "aarch64-unknown-linux-gnu",
        _ => "unsupported",
    }
}
pub fn read(root: &Path, name: &str, limit: u64) -> Result<Vec<u8>> {
    safe_relative(name).map_err(|_| invalid())?;
    if name.contains('\\') {
        return Err(invalid());
    }
    let mut path = root.to_path_buf();
    for part in name.split('/') {
        path.push(part);
        let info = fs::symlink_metadata(&path).map_err(|_| invalid())?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if info.file_attributes() & 0x400 != 0 {
                return Err(invalid());
            }
        }
        if info.is_symlink() {
            return Err(invalid());
        }
    }
    let before = fs::symlink_metadata(&path).map_err(|_| invalid())?;
    if !before.is_file() || before.len() > limit {
        return Err(invalid());
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000);
    }
    let file = options.open(&path).map_err(|_| invalid())?;
    let info = file.metadata().map_err(|_| invalid())?;
    if !info.is_file() || info.len() > limit {
        return Err(invalid());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let current = fs::symlink_metadata(&path).map_err(|_| invalid())?;
        if info.nlink() != 1 || current.dev() != info.dev() || current.ino() != info.ino() {
            return Err(invalid());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if info.file_attributes() & 0x400 != 0
            || crate::files::windows_identity::links(&file).map_err(|_| invalid())? != 1
        {
            return Err(invalid());
        }
    }
    if !fs::canonicalize(&path)
        .map_err(|_| invalid())?
        .starts_with(root)
    {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    if bytes.len() as u64 > limit {
        return Err(invalid());
    }
    Ok(bytes)
}
fn public_key() -> &'static [u8] {
    // The approved public key is a reviewed build input, never taken from the prepared artifact.
    include_bytes!("../../docs/signing/publisher-key.der")
}
fn valid_version(version: &str) -> bool {
    let parts = version.split('.').collect::<Vec<_>>();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && part.parse::<u32>().is_ok()
        })
}
pub fn verify_native(path: &Path) -> Result<()> {
    #[cfg(windows)]
    super::signature_windows::verify(path)?;
    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}

pub fn verify_activation(directory: &Path) -> Result<Prepared> {
    verify_activation_observed(directory, &mut |_, _| {})
}

/// Same verification as `verify_activation`; `phase` receives each step name when it starts
/// (false) and finishes (true) so slow activation can be attributed without changing checks.
pub fn verify_activation_observed(
    directory: &Path,
    phase: &mut dyn FnMut(&str, bool),
) -> Result<Prepared> {
    phase("manifest-and-member-digests", false);
    let prepared = verify(directory)?;
    phase("manifest-and-member-digests", true);
    for member in &prepared.manifest.files {
        if member.path.starts_with("bin/") {
            let path = prepared.root.join(&member.path);
            phase("native-signature", false);
            verify_native(&path)?;
            phase("native-signature", true);
        }
    }
    // Pin the same bytes again after native verification, before any installation mutation.
    phase("manifest-repin", false);
    let after = verify(directory)?;
    phase("manifest-repin", true);
    if after.manifest_bytes != prepared.manifest_bytes {
        return Err(invalid());
    }
    Ok(after)
}

pub fn verify(directory: &Path) -> Result<Prepared> {
    if !directory.is_absolute() {
        return Err(invalid());
    }
    let info = fs::symlink_metadata(directory).map_err(|_| invalid())?;
    if !info.is_dir() || info.is_symlink() {
        return Err(invalid());
    }
    let root = fs::canonicalize(directory).map_err(|_| invalid())?;
    let bytes = read(&root, "manifest.json", 1024 * 1024)?;
    let signature = read(&root, "manifest.sig", 1024)?;
    let key = public_key();
    let identity: serde_json::Value =
        serde_json::from_slice(include_bytes!("../../docs/signing/publisher.json"))
            .map_err(|_| invalid())?;
    let date = |name: &str| {
        identity[name]
            .as_str()
            .and_then(crate::time_utc::parse_rfc3339)
            .ok_or_else(invalid)
    };
    let now = crate::time_utc::now();
    if sha256(key) != crate::build_identity::SIGNER
        || identity["publisher"] != crate::build_identity::PUBLISHER
        || now < date("not_before")?
        || now > date("not_after")?
    {
        return Err(invalid());
    }
    ring::signature::UnparsedPublicKey::new(&ring::signature::RSA_PKCS1_2048_8192_SHA256, key)
        .verify(&bytes, &signature)
        .map_err(|_| invalid())?;
    let manifest: Manifest = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if !valid_version(&manifest.version)
        || manifest.publisher != "KiaroSama"
        || manifest.target != target()
        || !hex(&manifest.source_sha, 40)
        || !hex(&manifest.binary_sha256, 64)
        || manifest.files.is_empty()
        || manifest.files.len() > 4096
    {
        return Err(invalid());
    }
    // Historical signed releases keep their authenticated old filename; no bytes are rewritten.
    let previous = manifest.version.starts_with("0.") || manifest.version.starts_with("1.");
    let binary = match (manifest.version.as_str(), cfg!(windows)) {
        ("0.1.0" | "0.2.0", true) => "bin/numera-image-gen-mcp.exe",
        ("0.1.0" | "0.2.0", false) => "bin/numera-image-gen-mcp",
        (_, true) if previous => "bin/numera-gen-mcp.exe",
        (_, false) if previous => "bin/numera-gen-mcp",
        (_, true) => "bin/Numera-Gen.exe",
        (_, false) => "bin/Numera-Gen",
    };
    let mut names = HashSet::new();
    let mut total = 0u64;
    let mut original = false;
    let mut logo = false;
    for member in &manifest.files {
        let first = member.path.split('/').next().unwrap_or("");
        if !names.insert(member.path.to_lowercase())
            || !hex(&member.sha256, 64)
            || member.bytes > MAX_BYTES
            || (!previous && member.path.starts_with("bin/") && member.path != binary)
            || member.path.starts_with('.') && !(previous && member.path == ".env.example")
            || ![
                "bin",
                "docs",
                "schemas",
                "examples",
                "licenses",
                "integrations",
                "skills",
                "README.md",
                "LICENSE",
                "SECURITY.md",
                "Run.ps1",
                "run.sh",
                "Install-NumeraGenCommand.ps1",
                ".env.example",
            ]
            .contains(&first)
                && !(previous && first == "THIRD_PARTY_NOTICES.md")
            || member.path.split('/').any(|part| {
                matches!(
                    part,
                    "secrets.md" | "config.local.json" | "state" | "outputs" | "logs"
                ) || part.starts_with('.') && part != ".env.example"
            })
        {
            return Err(invalid());
        }
        total = total
            .checked_add(member.bytes)
            .filter(|total| *total <= MAX_BYTES)
            .ok_or_else(invalid)?;
        let data = read(&root, &member.path, member.bytes)?;
        if data.len() as u64 != member.bytes || sha256(&data) != member.sha256 {
            return Err(invalid());
        }
        if member.path == binary {
            original = member.sha256 == manifest.binary_sha256;
        }
        if member.path == "docs/assets/logo.png" {
            logo = data == crate::build_identity::LOGO;
        }
    }
    if !original || !logo {
        return Err(invalid());
    }
    Ok(Prepared {
        root,
        manifest,
        manifest_bytes: bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn hex_version_read_and_verify_error_clauses() {
        assert!(hex("0123456789abcdef", 16));
        assert!(!hex("0123456789abcde", 16));
        assert!(!hex("0123456789ABCDEf", 16));
        assert!(!hex("0123456789abcdeg", 16));

        assert!(valid_version("2.0.0"));
        assert!(!valid_version(""));
        assert!(!valid_version("2.0"));
        assert!(!valid_version("2.0.0.1"));
        assert!(!valid_version("2..0"));
        assert!(!valid_version("2.a.0"));
        assert!(!valid_version("2.99999999999999999999.0"));

        let raw_root =
            std::env::temp_dir().join(format!("numera-artifact-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&raw_root).unwrap();
        let root = fs::canonicalize(&raw_root).unwrap();
        assert!(verify(Path::new("relative/path")).is_err());
        let file_path = root.join("sample.bin");
        let mut f = fs::File::create(&file_path).unwrap();
        f.write_all(b"hello").unwrap();
        drop(f);
        assert!(verify(&file_path).is_err());
        assert!(read(&root, "sub\\file", 100).is_err());
        assert!(read(&root, "missing.bin", 100).is_err());
        assert!(read(&root, "sample.bin", 3).is_err());
        assert_eq!(read(&root, "sample.bin", 10).unwrap(), b"hello");

        let sub = root.join("dir");
        fs::create_dir(&sub).unwrap();
        assert!(read(&root, "dir", 100).is_err());

        // Missing manifest / invalid signature / malformed manifest
        assert!(verify(&root).is_err());
        fs::write(root.join("manifest.json"), b"{}").unwrap();
        fs::write(root.join("manifest.sig"), b"bad").unwrap();
        assert!(verify(&root).is_err());
        assert!(verify_activation(&root).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
