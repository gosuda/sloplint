use std::fs;
use std::io::{self, Read};
use std::path::Path;

#[derive(Clone, Copy)]
pub(crate) enum Links {
    Follow,
    NoFollow,
}

pub(crate) enum Capped {
    Bytes(Vec<u8>, u64),
    TooLarge(u64),
    NotRegular(io::Error),
}

pub(crate) fn read_capped(path: &Path, max: u64, links: Links) -> io::Result<Capped> {
    let (file, len) = match open_checked(path, links)? {
        Ok(opened) => opened,
        Err(source) => return Ok(Capped::NotRegular(source)),
    };
    if len > max {
        return Ok(Capped::TooLarge(len));
    }
    let cap = usize::try_from(len.min(max.saturating_add(1))).unwrap_or(usize::MAX);
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(cap).map_err(|_| {
        io::Error::new(
            io::ErrorKind::OutOfMemory,
            format!("file of {len} bytes does not fit in memory"),
        )
    })?;
    file.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max {
        return Ok(Capped::TooLarge(len));
    }
    Ok(Capped::Bytes(bytes, len))
}

pub(crate) fn read_capped_string(path: &Path, max: u64, links: Links) -> io::Result<String> {
    let (bytes, len) = match read_capped(path, max, links)? {
        Capped::Bytes(bytes, len) => (bytes, len),
        Capped::TooLarge(len) if len > max => {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!("file of {len} bytes exceeds ceiling of {max} bytes"),
            ));
        }
        Capped::TooLarge(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "file grew while being read",
            ));
        }
        Capped::NotRegular(source) => return Err(source),
    };
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > len {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file grew while being read",
        ));
    }
    String::from_utf8(bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "stream did not contain valid UTF-8",
        )
    })
}

fn open_checked(path: &Path, links: Links) -> io::Result<Result<(fs::File, u64), io::Error>> {
    let opened = match links {
        Links::Follow => open_for_read(path),
        Links::NoFollow => open_for_read_nofollow(path),
    };
    let file = match opened {
        Ok(file) => file,
        Err(source) if refused_without_following(path, &source) => return Ok(Err(source)),
        Err(source) => return Err(source),
    };
    let meta = file.metadata()?;
    if let Err(source) = require_regular(&file, &meta) {
        if refused_without_following(path, &source) {
            return Ok(Err(source));
        }
        return Err(source);
    }
    Ok(Ok((file, meta.len())))
}

#[cfg(unix)]
fn open_for_read(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
}

#[cfg(not(unix))]
fn open_for_read(path: &Path) -> io::Result<fs::File> {
    fs::File::open(path)
}

#[cfg(unix)]
fn open_for_read_nofollow(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_NOFOLLOW)
        .open(path)
}

#[cfg(windows)]
fn open_for_read_nofollow(path: &Path) -> io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    // Opens the reparse point itself so the handle's own metadata decides; a link swapped in later is refused, not followed.
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if is_reparse_point(&file.metadata()?) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    Ok(file)
}

// No nofollow open exists here: the pre-check is best-effort, so a link swapped in after it is still followed.
#[cfg(not(any(unix, windows)))]
fn open_for_read_nofollow(path: &Path) -> io::Result<fs::File> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    if is_reparse_point(&meta) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    fs::File::open(path)
}

fn refused_without_following(path: &Path, error: &io::Error) -> bool {
    if is_symlink_loop(error) {
        return true;
    }
    if refused_socket_open(path, error) {
        return true;
    }
    error.kind() == io::ErrorKind::InvalidInput
        && fs::symlink_metadata(path)
            .is_ok_and(|meta| (!meta.is_file() && !meta.is_dir()) || is_reparse_point(&meta))
}

#[cfg(windows)]
fn is_reparse_point(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_meta: &fs::Metadata) -> bool {
    false
}

#[cfg(unix)]
fn is_symlink_loop(error: &io::Error) -> bool {
    error.raw_os_error() == Some(libc::ELOOP)
}

#[cfg(not(unix))]
fn is_symlink_loop(_error: &io::Error) -> bool {
    false
}

#[cfg(unix)]
fn refused_socket_open(path: &Path, error: &io::Error) -> bool {
    use std::os::unix::fs::FileTypeExt;
    let errno = error.raw_os_error();
    let socket_open_errno = errno == Some(libc::ENXIO) || errno == Some(libc::EOPNOTSUPP);
    socket_open_errno && fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_socket())
}

#[cfg(not(unix))]
fn refused_socket_open(_path: &Path, _error: &io::Error) -> bool {
    false
}

fn require_regular(file: &fs::File, meta: &fs::Metadata) -> io::Result<()> {
    if meta.is_file() {
        return Ok(());
    }
    if meta.is_dir() {
        let mut probe = file;
        let mut byte = [0u8; 1];
        let _ = probe.read(&mut byte)?;
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "not a regular file",
    ))
}

#[cfg(all(test, unix))]
mod tests {
    use super::refused_without_following;
    use std::io;

    #[derive(Debug, PartialEq, Eq)]
    enum SocketOutcome {
        Skip,
        Fail,
    }

    /// The private shared body for `socket_bind_outcome_permitted` and
    /// `socket_bind_outcome_required`: `Skip` when a capability skip is allowed
    /// and the error is a recognized restriction, otherwise `Fail`.
    fn socket_bind_outcome_impl(require_caps: bool, error: &io::Error) -> SocketOutcome {
        if !require_caps && socket_bind_restricted(error) {
            SocketOutcome::Skip
        } else {
            SocketOutcome::Fail
        }
    }

    /// `socket_bind_outcome_permitted`: the bind-denial decision when `SLOPLINT_REQUIRE_FS_CAPS` is unset: a recognized restriction skips, anything else fails.
    fn socket_bind_outcome_permitted(error: &io::Error) -> SocketOutcome {
        socket_bind_outcome_impl(false, error)
    }

    /// `socket_bind_outcome_required`: the same decision when the environment demands the capability: every bind error fails.
    fn socket_bind_outcome_required(error: &io::Error) -> SocketOutcome {
        socket_bind_outcome_impl(true, error)
    }

    /// Whether SLOPLINT_REQUIRE_FS_CAPS demands the fixture capability; an empty
    /// value counts as unset, matching `skip_unless_fs_caps_required`.
    fn require_fs_caps() -> bool {
        std::env::var_os("SLOPLINT_REQUIRE_FS_CAPS").is_some_and(|value| !value.is_empty())
    }

    /// Whether a `bind` failure is a recognized setup restriction rather than a
    /// defect: the sandbox refused the operation (`EPERM`/`EACCES`) or the
    /// platform reports no unix-socket support at all (`EOPNOTSUPP`/`ENOSYS`).
    /// Every other errno still surfaces as a test failure.
    fn socket_bind_restricted(error: &io::Error) -> bool {
        match error.raw_os_error() {
            Some(libc::EPERM) | Some(libc::EACCES) => true,
            #[cfg(any(target_os = "linux", target_os = "android"))]
            Some(libc::EOPNOTSUPP) | Some(libc::ENOSYS) => true,
            _ => error.kind() == io::ErrorKind::PermissionDenied,
        }
    }

    /// Creates a fresh temporary directory and binds `sock.rs` inside it. Returns
    /// `None` only when the environment allows a capability skip and the bind
    /// failure is a recognized setup restriction (`socket_bind_outcome`); with
    /// `SLOPLINT_REQUIRE_FS_CAPS` set, or on any other error, it panics.
    fn bind_test_socket() -> Option<(tempfile::TempDir, std::os::unix::net::UnixListener)> {
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let sock = tmp.path().join("sock.rs");
        match std::os::unix::net::UnixListener::bind(&sock) {
            Ok(listener) => Some((tmp, listener)),
            Err(e) => match if require_fs_caps() {
                socket_bind_outcome_required(&e)
            } else {
                socket_bind_outcome_permitted(&e)
            } {
                SocketOutcome::Skip => {
                    eprintln!("SKIP (capability unavailable) bind unix socket fixture: {e}");
                    None
                }
                SocketOutcome::Fail => panic!("bind socket: {e}"),
            },
        }
    }

    #[test]
    fn socket_bind_outcome_required_fails_every_bind_error() {
        let eperm = io::Error::from_raw_os_error(libc::EPERM);
        assert_eq!(
            socket_bind_outcome_required(&eperm),
            SocketOutcome::Fail,
            "EPERM with required caps must fail"
        );
        let eacces = io::Error::from_raw_os_error(libc::EACCES);
        assert_eq!(
            socket_bind_outcome_required(&eacces),
            SocketOutcome::Fail,
            "EACCES with required caps must fail"
        );
        let einval = io::Error::from_raw_os_error(libc::EINVAL);
        assert_eq!(
            socket_bind_outcome_required(&einval),
            SocketOutcome::Fail,
            "EINVAL with required caps must fail"
        );
        let enxio = io::Error::from_raw_os_error(libc::ENXIO);
        assert_eq!(
            socket_bind_outcome_required(&enxio),
            SocketOutcome::Fail,
            "ENXIO with required caps must fail"
        );
    }

    #[test]
    fn socket_bind_outcome_permitted_classifies_denials_and_defects() {
        let eperm = io::Error::from_raw_os_error(libc::EPERM);
        assert_eq!(
            socket_bind_outcome_permitted(&eperm),
            SocketOutcome::Skip,
            "EPERM without required caps must skip"
        );
        let eacces = io::Error::from_raw_os_error(libc::EACCES);
        assert_eq!(
            socket_bind_outcome_permitted(&eacces),
            SocketOutcome::Skip,
            "EACCES without required caps must skip"
        );
        let enxio = io::Error::from_raw_os_error(libc::ENXIO);
        assert_eq!(
            socket_bind_outcome_permitted(&enxio),
            SocketOutcome::Fail,
            "ENXIO is an open-time refusal, not a bind denial: it must fail even without required caps"
        );
        let einval = io::Error::from_raw_os_error(libc::EINVAL);
        assert_eq!(
            socket_bind_outcome_permitted(&einval),
            SocketOutcome::Fail,
            "EINVAL without required caps must fail"
        );
    }

    #[cfg(unix)]
    fn socket_open_errnos() -> [i32; 2] {
        [libc::ENXIO, libc::EOPNOTSUPP]
    }

    /// Every errno a platform reports when a unix socket is opened must count as the
    /// non-regular refusal, but only when the path really is a socket.
    #[cfg(unix)]
    #[test]
    fn socket_open_errnos_are_refusals_for_a_socket() {
        let Some((tmp, _listener)) = bind_test_socket() else {
            return;
        };
        let sock = tmp.path().join("sock.rs");
        for errno in socket_open_errnos() {
            let error = io::Error::from_raw_os_error(errno);
            assert!(
                refused_without_following(&sock, &error),
                "os error {errno} on a socket must be the counted refusal"
            );
        }
    }

    /// The socket errnos must never launder an unsupported-operation failure on anything
    /// that is not a socket: a regular file keeps its own error, as does a missing path
    /// whose inspection finds no socket at all.
    #[cfg(unix)]
    #[test]
    fn socket_open_errnos_on_a_regular_file_still_surface() {
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let regular = tmp.path().join("regular.rs");
        std::fs::write(&regular, "pub fn regular() {}\n").unwrap_or_else(|e| panic!("write: {e}"));
        let missing = tmp.path().join("missing.rs");
        for errno in socket_open_errnos() {
            let error = io::Error::from_raw_os_error(errno);
            assert!(
                !refused_without_following(&regular, &error),
                "os error {errno} on a regular file must surface, never count as a refusal"
            );
            assert!(
                !refused_without_following(&missing, &error),
                "os error {errno} with no socket present must surface, never count as a refusal"
            );
        }
    }
}
