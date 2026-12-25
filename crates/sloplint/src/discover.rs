use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use globset::GlobSet;
use ignore::{DirEntry, ParallelVisitor, ParallelVisitorBuilder, WalkBuilder, WalkState};
use sloplint_core::Config;
use sloplint_core::facts::ManifestKind;
use sloplint_core::lang::Lang;
use sloplint_core::text::normalize_rel_path;

use crate::error::RunError;
use crate::globs::{Separators, glob_set};

pub struct Entry {
    pub rel: String,
    pub abs: PathBuf,
    pub lang: Lang,
}

pub struct Discovery {
    pub warnings: Vec<String>,
    /// Lintable files in ascending `rel` order; consumers binary-search by `rel`.
    pub entries: Vec<Entry>,
    pub skipped: Vec<(PathBuf, &'static str)>,
    pub manifests: BTreeSet<(ManifestKind, String)>,
}

pub fn discover(
    root: &Path,
    config: &Config,
    threads: usize,
    destination: Option<&str>,
) -> Result<Discovery, RunError> {
    let pruned: Vec<String> = config
        .project
        .exclude
        .iter()
        .chain(&config.project.extend_exclude)
        .cloned()
        .collect();
    let excludes = glob_set(&pruned, "project.exclude", Separators::Any)?;
    let data = glob_set(
        &config.project.data_globs,
        "project.data_globs",
        Separators::Any,
    )?;
    let shared = Mutex::new(Found::default());
    walker(root, excludes)
        .threads(threads)
        .build_parallel()
        .visit(&mut Collect {
            root,
            config,
            data: &data,
            shared: &shared,
        });
    let Found {
        mut entries,
        mut skipped,
        manifests,
        errors,
    } = shared.into_inner().unwrap_or_else(PoisonError::into_inner);
    // The least walk-error message keeps the failure deterministic across thread counts.
    if let Some(message) = errors.into_iter().min() {
        return Err(RunError::Io {
            path: root.to_path_buf(),
            source: io::Error::other(message),
        });
    }
    entries.sort_by(|a, b| a.rel.cmp(&b.rel));
    skipped.sort();
    if let Some(destination) = destination {
        let normalized = normalize_rel_path(Path::new(destination));
        let destination_rel = normalized.as_deref().unwrap_or(destination);
        skipped.retain(|(path, reason)| {
            *reason != "data"
                || (normalize_rel_path(path).as_deref() != Some(destination_rel)
                    && path.as_path() != Path::new(destination))
        });
    }
    Ok(Discovery {
        warnings: ignore_warnings(root),
        entries,
        skipped,
        manifests,
    })
}

pub(crate) fn destination_role(
    config: &Config,
    destination: &str,
) -> Result<Option<&'static str>, RunError> {
    let relative = Path::new(destination);
    let Some(rel) = normalize_rel_path(relative) else {
        return Ok(None);
    };
    let data = glob_set(
        &config.project.data_globs,
        "project.data_globs",
        Separators::Any,
    )?;
    if manifest_boundary(relative, &data).is_some() {
        return Ok(Some("manifest"));
    }
    Ok(enabled_lang(&rel, config).map(|_| "source"))
}

#[derive(Default)]
struct Found {
    entries: Vec<Entry>,
    skipped: Vec<(PathBuf, &'static str)>,
    manifests: BTreeSet<(ManifestKind, String)>,
    errors: Vec<String>,
}

impl Found {
    fn absorb(&mut self, other: &mut Found) {
        self.entries.append(&mut other.entries);
        self.skipped.append(&mut other.skipped);
        self.manifests.append(&mut other.manifests);
        self.errors.append(&mut other.errors);
    }

    fn record(&mut self, root: &Path, config: &Config, data: &GlobSet, entry: &DirEntry) {
        let Some(kind) = entry.file_type() else {
            return;
        };
        if kind.is_dir() {
            return;
        }
        let Ok(relative) = entry.path().strip_prefix(root) else {
            return;
        };
        let decision = if kind.is_file() {
            decide_file_name(relative, config, data)
        } else {
            decide_non_file_name(relative, config, data)
        };
        if kind.is_file()
            && let Some((mkind, dir)) = manifest_boundary(relative, data)
        {
            self.manifests.insert((mkind, dir));
        }

        match decision {
            NameDecision::Analyze { rel, lang } => self.entries.push(Entry {
                rel,
                abs: entry.path().to_path_buf(),
                lang,
            }),
            NameDecision::Skipped(reason) => {
                let reason = if kind.is_symlink() {
                    "symlink"
                } else if kind.is_file() {
                    reason
                } else {
                    "non-regular"
                };
                self.skipped.push((relative.to_path_buf(), reason));
            }
            NameDecision::Ignored => {}
        }
    }
}

const MANIFESTS: &[(&str, ManifestKind)] = &[
    ("package.json", ManifestKind::JavaScript),
    ("pyproject.toml", ManifestKind::Python),
    ("setup.py", ManifestKind::Python),
    ("pubspec.yaml", ManifestKind::Dart),
];

fn manifest_boundary(relative: &Path, data: &GlobSet) -> Option<(ManifestKind, String)> {
    let name = relative.file_name()?.to_str()?;
    let kind = MANIFESTS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, kind)| *kind)?;
    let rel = normalize_rel_path(relative)?;
    if is_data_path(&rel, data) {
        return None;
    }
    match rel.rfind('/') {
        Some(i) => Some((kind, rel[..i].to_string())),
        None => Some((kind, String::new())),
    }
}

pub(crate) enum NameDecision {
    Analyze { rel: String, lang: Lang },
    Skipped(&'static str),
    Ignored,
}

pub(crate) fn decide_file_name(relative: &Path, config: &Config, data: &GlobSet) -> NameDecision {
    decide_name(relative, true, config, data)
}

pub(crate) fn decide_non_file_name(
    relative: &Path,
    config: &Config,
    data: &GlobSet,
) -> NameDecision {
    decide_name(relative, false, config, data)
}

// Decides from the name text alone, never the filesystem: callers hold names of entries that may not exist.
fn decide_name(relative: &Path, is_file: bool, config: &Config, data: &GlobSet) -> NameDecision {
    match normalize_rel_path(relative) {
        Some(rel) => match enabled_lang(&rel, config) {
            Some(_) if is_data_path(&rel, data) => NameDecision::Skipped("data"),
            Some(lang) if is_file => NameDecision::Analyze { rel, lang },
            Some(_) => NameDecision::Skipped("non-regular"),
            None => NameDecision::Ignored,
        },
        None => {
            if enabled_lang(&lossy_rel(relative), config).is_some() {
                NameDecision::Skipped("non-utf8-name")
            } else {
                NameDecision::Ignored
            }
        }
    }
}

/// A directory-only pattern such as `fixtures` used to prune the whole
/// subtree in the walker. Data paths are now visited so their skips are
/// counted, so the pattern must also match descendants by path prefix.
fn is_data_path(rel: &str, data: &GlobSet) -> bool {
    if data.is_match(rel) {
        return true;
    }
    rel.bytes()
        .enumerate()
        .filter(|(_, byte)| *byte == b'/')
        .any(|(index, _)| data.is_match(&rel[..index]))
}

struct Collect<'a> {
    root: &'a Path,
    config: &'a Config,
    data: &'a GlobSet,
    shared: &'a Mutex<Found>,
}

impl<'a> ParallelVisitorBuilder<'a> for Collect<'a> {
    fn build(&mut self) -> Box<dyn ParallelVisitor + 'a> {
        Box::new(Visitor {
            root: self.root,
            config: self.config,
            data: self.data,
            local: Found::default(),
            shared: self.shared,
        })
    }
}

struct Visitor<'a> {
    root: &'a Path,
    config: &'a Config,
    data: &'a GlobSet,
    local: Found,
    shared: &'a Mutex<Found>,
}

impl ParallelVisitor for Visitor<'_> {
    fn visit(&mut self, result: Result<DirEntry, ignore::Error>) -> WalkState {
        match result {
            Ok(entry) => self.local.record(self.root, self.config, self.data, &entry),
            Err(error) => match data_error_path(self.root, &error, self.data) {
                Some(relative) => self.local.skipped.push((relative.to_path_buf(), "data")),
                None => self.local.errors.push(error.to_string()),
            },
        }
        WalkState::Continue
    }
}

fn data_error_path<'a>(root: &Path, error: &'a ignore::Error, data: &GlobSet) -> Option<&'a Path> {
    match error {
        ignore::Error::WithPath { path, err } if err.is_io() => {
            let relative = path.strip_prefix(root).ok()?;
            if relative.as_os_str().is_empty() {
                return None;
            }
            let mut rel = normalize_rel_path(relative).unwrap_or_else(|| lossy_rel(relative));
            if is_data_path(&rel, data) {
                return Some(relative);
            }
            // Recursive globs such as `data/**` include `data/`, not `data`.
            // Only a directory gets this probe; ordinary file names retain
            // their existing matching semantics.
            if !path.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
                return None;
            }
            rel.push('/');
            data.is_match(&rel).then_some(relative)
        }
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            data_error_path(root, err, data)
        }
        ignore::Error::Partial(errors) => match errors.as_slice() {
            [error] => data_error_path(root, error, data),
            _ => None,
        },
        _ => None,
    }
}

impl Drop for Visitor<'_> {
    fn drop(&mut self) {
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .absorb(&mut self.local);
    }
}

fn ignore_warnings(root: &Path) -> Vec<String> {
    let mut warnings = Vec::new();
    for name in [".ignore", ".gitignore"] {
        let path = root.join(name);
        if !path.is_file() {
            continue;
        }
        let mut builder = ignore::gitignore::GitignoreBuilder::new(root);
        let error = builder.add(&path).or_else(|| builder.build().err());
        if let Some(error) = error {
            warnings.push(warning_text(root, &error));
        }
    }
    warnings.sort();
    warnings.dedup();
    warnings
}

fn warning_text(root: &Path, error: &ignore::Error) -> String {
    match error {
        ignore::Error::WithPath { path, err } => match path.strip_prefix(root).ok() {
            Some(relative) if !relative.as_os_str().is_empty() => {
                format!("{}: {}", lossy_rel(relative), warning_message(root, err))
            }
            _ => warning_message(root, err),
        },
        _ => warning_message(root, error),
    }
}

fn warning_message(root: &Path, error: &ignore::Error) -> String {
    match error {
        ignore::Error::WithPath { .. } => warning_text(root, error),
        ignore::Error::WithDepth { err, .. } => warning_message(root, err),
        ignore::Error::WithLineNumber { line, err } => {
            format!("line {line}: {}", warning_message(root, err))
        }
        ignore::Error::Partial(errors) => errors
            .iter()
            .map(|error| warning_message(root, error))
            .collect::<Vec<_>>()
            .join("; "),
        other => other.to_string(),
    }
}

fn lossy_rel(relative: &Path) -> String {
    relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn inside_repository(root: &Path) -> bool {
    root.ancestors().any(|dir| dir.join(".git").exists())
}

fn walker(root: &Path, prune: GlobSet) -> WalkBuilder {
    let base = root.to_path_buf();
    let mut builder = WalkBuilder::new(root);
    builder
        .standard_filters(true)
        .require_git(inside_repository(root))
        .follow_links(false);
    builder
        .filter_entry(move |entry| entry.depth() == 0 || !is_pruned(&base, entry.path(), &prune));
    builder
}

pub fn walk_error(root: &Path, error: ignore::Error) -> RunError {
    RunError::Io {
        path: root.to_path_buf(),
        source: io::Error::other(error.to_string()),
    }
}

fn is_pruned(base: &Path, path: &Path, prune: &GlobSet) -> bool {
    path.strip_prefix(base)
        .ok()
        .map(|relative| normalize_rel_path(relative).unwrap_or_else(|| lossy_rel(relative)))
        .is_some_and(|rel| prune.is_match(rel.as_str()))
}

fn enabled_lang(rel: &str, config: &Config) -> Option<Lang> {
    Lang::from_path(rel).filter(|lang| {
        config
            .project
            .languages
            .iter()
            .any(|key| key == lang.config_key())
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sloplint_core::config::Config;
    use sloplint_core::lang::Lang;

    use super::{NameDecision, decide_file_name, decide_non_file_name, manifest_boundary};
    use crate::globs::{Separators, glob_set};

    fn data_set() -> globset::GlobSet {
        glob_set(
            &Config::default().project.data_globs,
            "project.data_globs",
            Separators::Any,
        )
        .expect("default data globs build")
    }

    #[test]
    fn non_utf8_skip_decision_is_hermetic() {
        let config = Config::default();
        let data = data_set();
        let valid = Path::new("src/lib.rs");
        assert!(
            matches!(
                decide_file_name(valid, &config, &data),
                NameDecision::Analyze { .. }
            ),
            "the valid sibling analyzes"
        );
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let bad = Path::new(std::ffi::OsStr::from_bytes(b"other/bad\xff.rs"));
            assert!(
                matches!(
                    decide_file_name(bad, &config, &data),
                    NameDecision::Skipped("non-utf8-name")
                ),
                "the invalid-byte name is a counted skip"
            );
        }
        #[cfg(not(unix))]
        {
            let standin = Path::new("other/bad\u{FFFD}.rs");
            assert!(
                matches!(
                    decide_file_name(standin, &config, &data),
                    NameDecision::Analyze { .. }
                ),
                "the standin name analyzes"
            );
        }
    }

    #[test]
    fn lossy_equal_file_decision_is_hermetic() {
        let config = Config::default();
        let data = data_set();
        let valid = Path::new("other/bad\u{FFFD}.rs");
        let link = Path::new("other/link.rs");
        assert!(
            matches!(
                decide_file_name(valid, &config, &data),
                NameDecision::Analyze { .. }
            ),
            "the valid name analyzes"
        );
        assert!(
            matches!(
                decide_non_file_name(link, &config, &data),
                NameDecision::Skipped("non-regular")
            ),
            "the link is a counted skip"
        );
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let invalid = Path::new(std::ffi::OsStr::from_bytes(b"other/bad\xff.rs"));
            assert!(
                matches!(
                    decide_file_name(invalid, &config, &data),
                    NameDecision::Skipped("non-utf8-name")
                ),
                "the invalid-byte name is a counted skip"
            );
        }
    }

    #[test]
    fn lossy_equal_dir_decision_is_hermetic() {
        let config = Config::default();
        let data = data_set();
        let pipe = Path::new("parent/scope\u{FFFD}/pipe.rs");
        let child = Path::new("parent/scope\u{FFFD}/b.rs");
        assert!(
            matches!(
                decide_non_file_name(pipe, &config, &data),
                NameDecision::Skipped("non-regular")
            ),
            "the FIFO is a counted skip"
        );
        assert!(
            matches!(
                decide_file_name(child, &config, &data),
                NameDecision::Analyze { .. }
            ),
            "the valid child analyzes"
        );
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let invalid_child = Path::new(std::ffi::OsStr::from_bytes(b"parent/scope\xff/b.rs"));
            assert!(
                matches!(
                    decide_file_name(invalid_child, &config, &data),
                    NameDecision::Skipped("non-utf8-name")
                ),
                "the invalid-byte child is a counted skip"
            );
        }
    }

    #[test]
    fn boundary_non_utf8_skip_decision_is_hermetic() {
        let config = Config::default();
        let data = data_set();
        let valid = Path::new("src/bad\u{FFFD}.rs");
        let NameDecision::Analyze { rel, lang } = decide_file_name(valid, &config, &data) else {
            panic!("valid U+FFFD name must analyze");
        };
        assert_eq!(rel, "src/bad\u{FFFD}.rs");
        assert_eq!(lang, Lang::Rust);
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let bad = Path::new(std::ffi::OsStr::from_bytes(b"src/bad\xff.rs"));
            assert!(
                matches!(
                    decide_file_name(bad, &config, &data),
                    NameDecision::Skipped("non-utf8-name")
                ),
                "invalid-byte name is a counted skip"
            );
        }
        #[cfg(not(unix))]
        {
            let second = Path::new("src/other\u{FFFD}.rs");
            assert!(
                matches!(
                    decide_file_name(second, &config, &data),
                    NameDecision::Analyze { .. }
                ),
                "replacement-character names analyze where raw bytes are unrepresentable"
            );
        }
    }

    #[test]
    fn testdata_file_is_a_counted_data_skip() {
        let config = Config::default();
        let data = data_set();
        assert!(
            matches!(
                decide_file_name(Path::new("sub/testdata/x.lgo"), &config, &data),
                NameDecision::Skipped("data")
            ),
            "a supported file under testdata is a counted skip"
        );
        assert!(
            matches!(
                decide_file_name(Path::new("sub/x.lgo"), &config, &data),
                NameDecision::Analyze { .. }
            ),
            "the sibling outside testdata analyzes"
        );
    }

    #[test]
    fn directory_data_glob_covers_descendants() {
        let config = Config::default();
        let data = glob_set(
            &["fixtures".to_string()],
            "project.data_globs",
            Separators::Any,
        )
        .expect("directory data glob builds");
        assert!(
            matches!(
                decide_file_name(Path::new("fixtures/bad.rs"), &config, &data),
                NameDecision::Skipped("data")
            ),
            "a file under a directory-only data glob is a counted skip"
        );
        assert!(
            matches!(
                decide_file_name(Path::new("src/ok.rs"), &config, &data),
                NameDecision::Analyze { .. }
            ),
            "the sibling outside the data directory analyzes"
        );
    }

    #[test]
    fn data_manifest_is_a_counted_skip() {
        let config = Config::default();
        let data = glob_set(
            &["**/setup.py".to_string()],
            "project.data_globs",
            Separators::Any,
        )
        .expect("manifest data glob builds");
        assert!(
            matches!(
                decide_file_name(Path::new("src/plugin/setup.py"), &config, &data),
                NameDecision::Skipped("data")
            ),
            "a data manifest is a counted skip even though .py is supported"
        );
        assert!(
            matches!(
                decide_file_name(Path::new("src/plugin/other.py"), &config, &data),
                NameDecision::Analyze { .. }
            ),
            "the sibling module still analyzes"
        );
    }

    #[test]
    fn non_source_files_under_data_globs_are_ignored() {
        let config = Config::default();
        let data = data_set();
        for path in [
            "sub/testdata/expected.txt",
            "sub/testdata/input.json",
            "sub/__snapshots__/output.snap",
        ] {
            assert!(
                matches!(
                    decide_file_name(Path::new(path), &config, &data),
                    NameDecision::Ignored
                ),
                "{path} is not source, so it is ignored rather than a counted data skip"
            );
        }
    }

    #[test]
    fn disabled_language_files_under_data_globs_are_ignored() {
        let mut scoped = Config::default();
        scoped
            .project
            .languages
            .retain(|key| key != Lang::Python.config_key());
        let data = data_set();
        assert!(
            matches!(
                decide_file_name(Path::new("sub/testdata/x.py"), &scoped, &data),
                NameDecision::Ignored
            ),
            "a disabled language is ignored even under a data glob"
        );
        let config = Config::default();
        assert!(
            matches!(
                decide_file_name(Path::new("sub/testdata/x.py"), &config, &data),
                NameDecision::Skipped("data")
            ),
            "an enabled language under a data glob stays a counted skip"
        );
    }

    #[test]
    fn data_skipped_manifests_define_no_package() {
        let config = Config::default();
        let data = glob_set(
            &["**/setup.py".to_string()],
            "project.data_globs",
            Separators::Any,
        )
        .expect("manifest data glob builds");
        let rel = Path::new("src/plugin/setup.py");
        let decision = decide_file_name(rel, &config, &data);
        assert!(
            matches!(decision, NameDecision::Skipped("data")),
            "a data manifest is a counted skip even though .py is supported"
        );
        assert!(
            manifest_boundary(rel, &data).is_none(),
            "a data-skipped manifest registers no package boundary"
        );
        assert!(
            manifest_boundary(rel, &data_set()).is_some(),
            "the same manifest outside a data glob still defines its package"
        );
    }
}
