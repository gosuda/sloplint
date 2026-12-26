//! `sloplint update`: replace the running binary with the latest GitHub release.
//!
//! Downloads go through the system `curl` and extraction through the system
//! `tar`, both shipped with macOS, Windows 10 and later, and common Linux
//! distributions, so the binary carries no HTTP or TLS stack.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use thiserror::Error;

/// The repository that publishes sloplint releases.
pub const REPO: &str = "https://github.com/gosuda/sloplint";

/// The release target this binary was built for, when a release ships one.
pub const TARGET: Option<&str> = if cfg!(all(
    target_arch = "x86_64",
    target_os = "linux",
    target_env = "gnu"
)) {
    Some("x86_64-unknown-linux-gnu")
} else if cfg!(all(
    target_arch = "aarch64",
    target_os = "linux",
    target_env = "gnu"
)) {
    Some("aarch64-unknown-linux-gnu")
} else if cfg!(all(target_arch = "x86_64", target_os = "macos")) {
    Some("x86_64-apple-darwin")
} else if cfg!(all(target_arch = "aarch64", target_os = "macos")) {
    Some("aarch64-apple-darwin")
} else if cfg!(all(
    target_arch = "x86_64",
    target_os = "windows",
    target_env = "msvc"
)) {
    Some("x86_64-pc-windows-msvc")
} else if cfg!(all(
    target_arch = "aarch64",
    target_os = "windows",
    target_env = "msvc"
)) {
    Some("aarch64-pc-windows-msvc")
} else {
    None
};

/// What to update: the release source, the running version, the binary, and
/// how to prove a downloaded archive came from the release workflow.
pub struct Request<'a> {
    pub repo: &'a str,
    /// `MAJOR.MINOR.PATCH` of the running binary.
    pub current: &'a str,
    pub target: &'a str,
    pub exe: &'a Path,
    /// The CLI uses [`attested`].
    pub verify: fn(&Path) -> Result<(), UpdateError>,
}

/// The latest release tag and whether the binary was replaced with it.
pub struct Outcome {
    pub latest: String,
    pub updated: bool,
}

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("{tool}: {message}")]
    Tool { tool: &'static str, message: String },
    #[error("latest release resolved to {url}, which names no vMAJOR.MINOR.PATCH tag")]
    Tag { url: String },
    #[error("{asset}: no build provenance attestation from the release workflow: {message}")]
    Provenance { asset: String, message: String },
    #[error("the downloaded binary does not run here, so the installed one stays: {message}")]
    Unrunnable { message: String },
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

fn io_at(path: &Path) -> impl FnOnce(io::Error) -> UpdateError + '_ {
    move |source| UpdateError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Installs the latest release over `request.exe` unless the running version
/// is already at or past it.
pub fn update(request: &Request<'_>) -> Result<Outcome, UpdateError> {
    let work = WorkDir::create()?;
    let resolved = curl(&[
        OsStr::new("--head"),
        OsStr::new("--output"),
        work.0.join("latest.head").as_os_str(),
        OsStr::new("--write-out"),
        OsStr::new("%{url_effective}"),
        OsStr::new(&format!("{}/releases/latest", request.repo)),
    ])?;
    let tag = resolved.rsplit('/').next().unwrap_or_default().to_owned();
    let Some(latest) = tag.strip_prefix('v').and_then(version) else {
        return Err(UpdateError::Tag { url: resolved });
    };
    if version(request.current).is_some_and(|current| current >= latest) {
        return Ok(Outcome {
            latest: tag,
            updated: false,
        });
    }
    let windows = request.target.contains("windows");
    let (extension, binary) = if windows {
        ("zip", "sloplint.exe")
    } else {
        ("tar.gz", "sloplint")
    };
    let asset = format!("sloplint-{tag}-{}.{extension}", request.target);
    let url = format!("{}/releases/download/{tag}/{asset}", request.repo);
    let archive = work.0.join(&asset);
    download(&url, &archive)?;
    (request.verify)(&archive)?;
    run(
        "tar",
        Command::new("tar")
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(&work.0)
            .arg(binary),
    )?;
    install(request.exe, &work.0.join(binary), &tag[1..])?;
    Ok(Outcome {
        latest: tag,
        updated: true,
    })
}

fn version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.split('.');
    let mut version = [0; 3];
    for slot in &mut version {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    parts.next().is_none().then_some(version)
}

fn download(url: &str, path: &Path) -> Result<(), UpdateError> {
    curl(&[OsStr::new("--output"), path.as_os_str(), OsStr::new(url)]).map(drop)
}

fn curl(args: &[&OsStr]) -> Result<String, UpdateError> {
    run(
        "curl",
        Command::new("curl")
            .args([
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--retry",
                "2",
            ])
            .args(args),
    )
}

fn run(tool: &'static str, command: &mut Command) -> Result<String, UpdateError> {
    let output = command.output().map_err(|error| UpdateError::Tool {
        tool,
        message: format!("cannot run it: {error}"),
    })?;
    finish_run(tool, output)
}

fn finish_run(tool: &'static str, output: std::process::Output) -> Result<String, UpdateError> {
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(UpdateError::Tool {
            tool,
            message: format!("{} ({})", stderr.trim(), output.status),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Accepts an archive only when GitHub holds a build provenance attestation
/// for it signed by sloplint's release workflow, checked with the GitHub CLI.
/// A checksum served beside the archive would prove nothing: whoever can
/// replace one can replace both.
pub fn attested(archive: &Path) -> Result<(), UpdateError> {
    let repo = REPO.trim_start_matches("https://github.com/");
    let workflow = format!("{repo}/.github/workflows/release.yml");
    run(
        "gh",
        Command::new("gh")
            .args(["attestation", "verify"])
            .arg(archive)
            .args(["--repo", repo, "--signer-workflow", &workflow]),
    )
    .map(drop)
    .map_err(|error| UpdateError::Provenance {
        asset: archive
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
        message: error.to_string(),
    })
}

/// Copies `next` beside `exe`, runs it, and renames it over `exe`, so a failed
/// update, or a release that cannot run on this system (such as one needing a
/// newer glibc), leaves the old binary in place. Windows cannot replace a
/// running executable but can rename it, so the old binary moves aside to
/// `<exe>.old` first.
fn install(exe: &Path, next: &Path, version: &str) -> Result<(), UpdateError> {
    let exe = fs::canonicalize(exe).map_err(io_at(exe))?;
    let permissions = fs::metadata(&exe).map_err(io_at(&exe))?.permissions();
    let staged = exe.with_file_name(format!(
        ".sloplint-update-{}{}",
        std::process::id(),
        std::env::consts::EXE_SUFFIX
    ));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o700);
    // create_new refuses any existing path, a planted symlink included, so the
    // copy never follows or truncates a file this process did not create.
    let mut file = options.open(&staged).map_err(io_at(&staged))?;
    let copied = fs::File::open(next)
        .and_then(|mut source| io::copy(&mut source, &mut file))
        .and_then(|_| file.set_permissions(permissions))
        .map_err(io_at(&staged));
    // Close before running it: Linux refuses to execute a file open for writing.
    drop(file);
    let result = copied
        .and_then(|()| runs(&staged, version))
        .and_then(|()| swap(&staged, &exe).map_err(io_at(&exe)));
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result
}

fn runs(binary: &Path, version: &str) -> Result<(), UpdateError> {
    let want = format!("sloplint {version}");
    let mut attempt = 0;
    let reported = loop {
        let result = Command::new(binary).arg("--version").output();
        match result {
            Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy && attempt < 19 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(error) => {
                break Err(UpdateError::Tool {
                    tool: "sloplint",
                    message: format!("cannot run it: {error}"),
                });
            }
            Ok(output) => break finish_run("sloplint", output),
        }
    };
    match reported {
        Ok(reported) if reported.trim() == want => Ok(()),
        Ok(reported) => Err(UpdateError::Unrunnable {
            message: format!("it reports {:?}, want {want:?}", reported.trim()),
        }),
        Err(error) => Err(UpdateError::Unrunnable {
            message: error.to_string(),
        }),
    }
}

#[cfg(not(windows))]
fn swap(staged: &Path, exe: &Path) -> io::Result<()> {
    fs::rename(staged, exe)
}

#[cfg(windows)]
fn swap(staged: &Path, exe: &Path) -> io::Result<()> {
    let mut old = exe.as_os_str().to_owned();
    old.push(".old");
    let old = PathBuf::from(old);
    match fs::remove_file(&old) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::rename(exe, &old)?;
    fs::rename(staged, exe).inspect_err(|_| {
        let _ = fs::rename(&old, exe);
    })
}

/// A private download directory, removed when dropped.
struct WorkDir(PathBuf);

impl WorkDir {
    fn create() -> Result<Self, UpdateError> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let path =
            std::env::temp_dir().join(format!("sloplint-update-{}-{nanos}", std::process::id()));
        let builder = fs::DirBuilder::new();
        // Owner-only, so no other local user can swap the extracted binary
        // between its verification and the install.
        #[cfg(unix)]
        let builder = {
            let mut builder = builder;
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder
        };
        builder.create(&path).map_err(io_at(&path))?;
        Ok(Self(path))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::os::unix::fs::PermissionsExt;
    use std::thread;

    use super::*;

    const LATEST: &str = "v9.9.9";
    const TARGET: &str = "x86_64-unknown-linux-gnu";

    /// A release binary that runs and reports the latest version.
    const RUNS: &str = "#!/bin/sh\necho 'sloplint 9.9.9'\n";

    fn write_executable(path: &Path, content: &str) {
        fs::write(path, content).unwrap_or_else(|e| panic!("write: {e}"));
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
            .unwrap_or_else(|e| panic!("chmod: {e}"));
    }

    /// Serves the GitHub release URL shapes for one tag whose archive holds
    /// `binary`.
    fn release(binary: &str) -> String {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        write_executable(&dir.path().join("sloplint"), binary);
        let asset = format!("sloplint-{LATEST}-{TARGET}.tar.gz");
        let archive_path = dir.path().join(&asset);
        let status = Command::new("tar")
            .arg("-czf")
            .arg(&archive_path)
            .arg("-C")
            .arg(dir.path())
            .arg("sloplint")
            .status()
            .unwrap_or_else(|e| panic!("tar: {e}"));
        assert!(status.success(), "tar failed");
        let archive = fs::read(&archive_path).unwrap_or_else(|e| panic!("read: {e}"));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("bind: {e}"));
        let base = format!(
            "http://{}",
            listener
                .local_addr()
                .unwrap_or_else(|e| panic!("addr: {e}"))
        );
        let download = format!("/releases/download/{LATEST}/{asset}");
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let mut request = String::new();
                let _ = reader.read_line(&mut request);
                let mut header = String::new();
                while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                    header.clear();
                }
                let mut parts = request.split_whitespace();
                let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                let (head, body): (String, Vec<u8>) = if path == "/releases/latest" {
                    (
                        format!("302 Found\r\nLocation: /releases/tag/{LATEST}"),
                        Vec::new(),
                    )
                } else if path == format!("/releases/tag/{LATEST}") {
                    ("200 OK".into(), b"release page".to_vec())
                } else if path == download {
                    ("200 OK".into(), archive.clone())
                } else {
                    ("404 Not Found".into(), Vec::new())
                };
                let mut out = &stream;
                let _ = write!(
                    out,
                    "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                if method != "HEAD" {
                    let _ = out.write_all(&body);
                }
            }
        });
        base
    }

    fn accept(_: &Path) -> Result<(), UpdateError> {
        Ok(())
    }

    fn run_update(
        base: &str,
        current: &str,
        verify: fn(&Path) -> Result<(), UpdateError>,
    ) -> (Result<Outcome, UpdateError>, String) {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let exe = dir.path().join("sloplint");
        write_executable(&exe, "old binary");
        let request = Request {
            repo: base,
            current,
            target: TARGET,
            exe: &exe,
            verify,
        };
        let result = update(&request);
        (
            result,
            fs::read_to_string(&exe).unwrap_or_else(|e| panic!("read: {e}")),
        )
    }

    #[test]
    fn older_binary_is_replaced_by_the_archived_one() {
        let (result, binary) = run_update(&release(RUNS), "0.1.0", accept);
        let outcome = result.unwrap_or_else(|e| panic!("update: {e}"));
        assert!(outcome.updated);
        assert_eq!(outcome.latest, LATEST);
        assert_eq!(binary, RUNS);
    }

    #[test]
    fn binary_at_or_past_latest_stays() {
        let base = release(RUNS);
        for current in ["9.9.9", "10.0.0", "9.10.0"] {
            let (result, binary) = run_update(&base, current, accept);
            assert!(result.is_ok_and(|o| !o.updated), "{current}");
            assert_eq!(binary, "old binary", "{current}");
        }
    }

    #[test]
    fn unattested_archive_keeps_the_old_binary() {
        fn reject(archive: &Path) -> Result<(), UpdateError> {
            Err(UpdateError::Provenance {
                asset: archive.display().to_string(),
                message: "no attestation".into(),
            })
        }
        let (result, binary) = run_update(&release(RUNS), "0.1.0", reject);
        assert!(matches!(result, Err(UpdateError::Provenance { .. })));
        assert_eq!(binary, "old binary");
    }

    #[test]
    fn planted_staging_symlink_is_never_followed() {
        let base = release(RUNS);
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let exe = dir.path().join("sloplint");
        write_executable(&exe, "old binary");
        let victim = dir.path().join("victim");
        fs::write(&victim, "victim").unwrap_or_else(|e| panic!("write: {e}"));
        let staged = dir
            .path()
            .join(format!(".sloplint-update-{}", std::process::id()));
        std::os::unix::fs::symlink(&victim, &staged).unwrap_or_else(|e| panic!("symlink: {e}"));
        let request = Request {
            repo: &base,
            current: "0.1.0",
            target: TARGET,
            exe: &exe,
            verify: accept,
        };
        let result = update(&request);
        assert!(matches!(result, Err(UpdateError::Io { .. })));
        let read = |path: &Path| fs::read_to_string(path).unwrap_or_else(|e| panic!("read: {e}"));
        assert_eq!(read(&victim), "victim");
        assert_eq!(read(&exe), "old binary");
    }

    #[test]
    fn release_that_cannot_run_keeps_the_old_binary() {
        let missing_glibc = "#!/bin/sh\necho 'GLIBC_2.39 not found' >&2\nexit 1\n";
        let wrong_version = "#!/bin/sh\necho 'sloplint 0.0.1'\n";
        for broken in [missing_glibc, wrong_version] {
            let (result, binary) = run_update(&release(broken), "0.1.0", accept);
            assert!(
                matches!(result, Err(UpdateError::Unrunnable { .. })),
                "{broken}"
            );
            assert_eq!(binary, "old binary", "{broken}");
        }
    }
}
