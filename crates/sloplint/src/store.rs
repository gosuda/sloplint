mod prior;

use std::fs;
use std::io;
use std::path::Path;

use crate::error::{RunError, io_error};
use crate::{fileio, project};
use sloplint_core::Finding;
use sloplint_core::baseline::{Baseline, BaselineError, MAX_BASELINE_ENTRIES, SkippedEntry};

pub(crate) fn load_baseline(root: &Path, name: &str) -> Result<Baseline, RunError> {
    let path = project::resolve_within_root(root, name)?;
    let mut text =
        match fileio::read_capped_string(&path, project::MAX_BASELINE_BYTES, fileio::Links::Follow)
        {
            Ok(text) => text,
            Err(source) if source.kind() == io::ErrorKind::NotFound => {
                return Err(RunError::BaselineMissing { path });
            }
            Err(source) => return Err(RunError::Io { path, source }),
        };
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    Baseline::from_json(&text).map_err(|error| RunError::BaselineCorrupt {
        path,
        message: error.to_string(),
    })
}

pub fn read_source(path: &Path, max_bytes: u64) -> Result<String, RunError> {
    let invalid =
        |message: &'static str| io_error(path, io::Error::new(io::ErrorKind::InvalidData, message));
    let bytes = match fileio::read_capped(path, max_bytes, fileio::Links::NoFollow) {
        Ok(fileio::Capped::Bytes(bytes, _)) => bytes,
        Ok(_) => {
            return Err(invalid(
                "file is not regular, or grew past max_file_bytes while being linted",
            ));
        }
        Err(source) => return Err(io_error(path, source)),
    };
    let mut text =
        String::from_utf8(bytes).map_err(|_| invalid("stream did not contain valid UTF-8"))?;
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    // The analysis text always carries a final newline: several vendored
    // grammars require it and `process` normalizes it before hashing, so
    // every re-read (site context, suppression fallback, rendering) must
    // normalize the same way or hashes never match.
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}

pub(crate) fn record_baseline(
    path: &Path,
    findings: &[Finding],
    skipped: &[SkippedEntry],
) -> Result<(), RunError> {
    record_baseline_within(
        path,
        findings,
        skipped,
        MAX_BASELINE_ENTRIES,
        project::MAX_BASELINE_BYTES,
    )
}

pub(crate) fn record_baseline_within(
    path: &Path,
    findings: &[Finding],
    skipped: &[SkippedEntry],
    max_entries: usize,
    max_bytes: u64,
) -> Result<(), RunError> {
    ensure_prior_baseline(path)?;
    let baseline = Baseline::try_from_findings_and_skipped(findings, skipped, max_entries)
        .map_err(|error| RunError::Io {
            path: path.to_path_buf(),
            source: baseline_io(error),
        })?;
    write_json_replacing(path, |file| {
        baseline
            .write_json_within(file, max_entries, max_bytes)
            .map_err(baseline_io)
    })
    .map_err(|source| io_error(path, source))
}

fn baseline_io(error: BaselineError) -> io::Error {
    match error {
        BaselineError::Io(source) => source,
        BaselineError::TooManyEntries { .. } | BaselineError::TooManyBytes { .. } => {
            io::Error::new(io::ErrorKind::FileTooLarge, error.to_string())
        }
        BaselineError::Json(_) | BaselineError::Version(_) | BaselineError::MissingSeverity => {
            io::Error::new(io::ErrorKind::InvalidData, error.to_string())
        }
    }
}

fn ensure_prior_baseline(path: &Path) -> Result<(), RunError> {
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(source) => return Err(io_error(path, source)),
    };
    if !meta.is_file() {
        return Ok(());
    }
    let refused = || RunError::NotABaseline {
        path: path.to_path_buf(),
    };
    let bytes =
        match fileio::read_capped(path, project::MAX_BASELINE_BYTES, fileio::Links::NoFollow) {
            Ok(fileio::Capped::Bytes(bytes, _)) => bytes,
            Ok(_) => return Err(refused()),
            Err(source) => return Err(io_error(path, source)),
        };
    let parses = std::str::from_utf8(&bytes)
        .map(|text| text.strip_prefix('\u{feff}').unwrap_or(text))
        .is_ok_and(prior::can_replace);
    if parses { Ok(()) } else { Err(refused()) }
}

// sync_all before the rename: a crash never exposes a partially written baseline.
fn write_json_replacing(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let existing = fs::symlink_metadata(path).map(Some).or_else(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            Ok(None)
        } else {
            Err(error)
        }
    })?;
    if let Some(meta) = &existing {
        if !meta.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a regular file",
            ));
        }
        probe_writable(path)?;
    }
    let permissions = existing.map(|meta| meta.permissions());
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.{}.{stamp}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let written = write(&mut file)
        .and_then(|()| match permissions {
            Some(permissions) => file.set_permissions(permissions),
            None => Ok(()),
        })
        .and_then(|()| file.sync_all());
    drop(file);
    written
        .and_then(|()| fs::rename(&tmp, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })
}

// O_NONBLOCK | O_NOCTTY | O_NOFOLLOW: a FIFO or symlink swapped in after the metadata check fails at once instead of blocking or opening an outside target.
#[cfg(unix)]
fn probe_writable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = fs::OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_NOFOLLOW)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
fn probe_writable(path: &Path) -> io::Result<()> {
    fs::OpenOptions::new().write(true).open(path).map(|_| ())
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn a_symlink_at_a_source_path_is_a_skip_and_its_target_is_never_read() {
        use crate::fileio::{Capped, Links, read_capped};
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let outside = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let target = outside.path().join("target.rs");
        std::fs::write(&target, "pub fn outside() {}\n").unwrap_or_else(|e| panic!("write: {e}"));
        let link = tmp.path().join("link.rs");
        std::os::unix::fs::symlink(&target, &link).unwrap_or_else(|e| panic!("symlink: {e}"));
        let refused = read_capped(&link, 4096, Links::NoFollow).unwrap_or_else(|e| {
            panic!("a symlink at a source path must be a counted skip, not an IO error: {e}")
        });
        assert!(
            matches!(refused, Capped::NotRegular(_)),
            "a symlink must never be followed to the outside file's bytes"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_fifo_at_a_source_path_is_a_skip() {
        use crate::fileio::{Capped, Links, read_capped};
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let fifo = tmp.path().join("pipe.rs");
        let status = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap_or_else(|e| panic!("spawn mkfifo: {e}"));
        assert!(
            status.success(),
            "mkfifo {} failed: {status}",
            fifo.display()
        );
        let refused = read_capped(&fifo, 4096, Links::NoFollow).unwrap_or_else(|e| {
            panic!("a FIFO at a source path must be a counted skip, not an IO error: {e}")
        });
        assert!(
            matches!(refused, Capped::NotRegular(_)),
            "a FIFO at a source path must be skipped, never read"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_directory_at_a_source_path_keeps_its_platform_error() {
        use crate::fileio::{Links, read_capped};
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let dir = tmp.path().join("dir.rs");
        std::fs::create_dir(&dir).unwrap_or_else(|e| panic!("mkdir: {e}"));
        assert!(
            read_capped(&dir, 4096, Links::NoFollow).is_err(),
            "a directory keeps the platform's own error, not a counted skip"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_path_the_opener_cannot_name_keeps_its_error() {
        use crate::fileio::{Links, read_capped};
        use std::os::unix::ffi::OsStrExt;
        let unnamable = std::path::Path::new(std::ffi::OsStr::from_bytes(b"bad\0name.rs"));
        assert!(
            read_capped(unnamable, 4096, Links::NoFollow).is_err(),
            "a path the opener cannot name is an invalid-input error, not a counted skip"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_regular_source_at_a_source_path_is_read_in_full() {
        use crate::fileio::{Capped, Links, read_capped};
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let file = tmp.path().join("inside.rs");
        std::fs::write(&file, "pub fn inside() {}\n").unwrap_or_else(|e| panic!("write: {e}"));
        let read = read_capped(&file, 4096, Links::NoFollow)
            .unwrap_or_else(|e| panic!("a regular source must still read: {e}"));
        let Capped::Bytes(bytes, _) = read else {
            panic!("a regular source must still read in full");
        };
        assert_eq!(
            bytes, b"pub fn inside() {}\n",
            "the regular file must be read in full"
        );
    }

    #[cfg(unix)]
    #[test]
    fn probe_writable_and_write_replacing_refuse_symlinks() {
        use super::{probe_writable, write_json_replacing};
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let target = tmp.path().join("target.json");
        std::fs::write(&target, "sentinel\n").unwrap_or_else(|e| panic!("write: {e}"));
        let live_link = tmp.path().join("live-link.json");
        std::os::unix::fs::symlink(&target, &live_link).unwrap_or_else(|e| panic!("symlink: {e}"));
        assert!(
            probe_writable(&live_link).is_err(),
            "probe_writable must refuse a symlink without opening its target"
        );
        assert!(
            write_json_replacing(&live_link, |_| Ok(())).is_err(),
            "write_json_replacing must refuse a symlink to an existing target"
        );
        let dangling = tmp.path().join("dangling.json");
        let missing = tmp.path().join("missing.json");
        std::os::unix::fs::symlink(&missing, &dangling).unwrap_or_else(|e| panic!("symlink: {e}"));
        assert!(
            write_json_replacing(&dangling, |_| Ok(())).is_err(),
            "write_json_replacing must refuse a dangling symlink"
        );
        assert!(!missing.exists(), "dangling target must never be created");
        assert_eq!(
            std::fs::read_to_string(&target).unwrap_or_else(|e| panic!("read: {e}")),
            "sentinel\n"
        );
    }

    #[test]
    fn a_recorded_baseline_roundtrips_through_the_load_parser_and_deduplicates() {
        use super::{Baseline, record_baseline};
        use sloplint_core::finding::{Confidence, Finding, Severity};
        let finding = Finding {
            rule: "generic-name".into(),
            owner: None,
            severity: Severity::Minor,
            confidence: Confidence::Medium,
            path: "first.rs".into(),
            line: 1,
            column: 7,
            message: "rename handle".to_string(),
            fix: String::new(),
            context: "fn handle".into(),
            identity: Box::from(""),
            fingerprint: "0123456789abcdef0123456789abcdef".into(),
            context_pending: false,
            file_wide: false,
        };
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let path = tmp.path().join("baseline.json");
        record_baseline(&path, &[finding.clone(), finding.clone()], &[])
            .unwrap_or_else(|e| panic!("record: {e}"));
        let stored = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read: {e}"));
        let parsed = Baseline::from_json(&stored)
            .unwrap_or_else(|e| panic!("the recorded baseline must reload: {e}"));
        assert_eq!(parsed.entries.len(), 1, "identical identities deduplicate");
        assert_eq!(
            parsed,
            Baseline::from_findings(&[finding]),
            "the recorded document must roundtrip through the load parser"
        );
        record_baseline(&path, &[], &[]).unwrap_or_else(|e| panic!("re-record: {e}"));
        let replaced = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read: {e}"));
        assert!(
            Baseline::from_json(&replaced)
                .unwrap_or_else(|e| panic!("the replacement must reload: {e}"))
                .entries
                .is_empty(),
            "re-recording must replace the prior baseline"
        );
    }

    #[test]
    fn a_baseline_carrying_a_cap_owner_can_be_replaced() {
        use super::{Baseline, record_baseline};
        use sloplint_core::finding::{Confidence, Finding, Severity};
        let cap = Finding {
            rule: "meta/custom-cap".into(),
            owner: Some("custom/a".into()),
            severity: Severity::Major,
            confidence: Confidence::High,
            path: "first.rs".into(),
            line: 1,
            column: 1,
            message: "custom/a returned 1025 matches, more than the cap of 1024".to_string(),
            fix: String::new(),
            context: "".into(),
            identity: Box::from(""),
            fingerprint: "fedcba9876543210fedcba9876543210".into(),
            context_pending: false,
            file_wide: false,
        };
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let path = tmp.path().join("baseline.json");
        record_baseline(&path, std::slice::from_ref(&cap), &[])
            .unwrap_or_else(|e| panic!("record: {e}"));
        let stored = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read: {e}"));
        assert!(
            stored.contains("\"owner\": \"custom/a\""),
            "the owner must reach the document: {stored}"
        );
        record_baseline(&path, &[], &[])
            .expect("a baseline this writer produced must be replaceable");
        let replaced = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read: {e}"));
        assert!(
            Baseline::from_json(&replaced)
                .unwrap_or_else(|e| panic!("the replacement must reload: {e}"))
                .entries
                .is_empty(),
            "re-recording must replace the cap baseline"
        );
    }
}
