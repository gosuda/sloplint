use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use globset::GlobSet;
use ignore::WalkBuilder;
use serde::Deserialize;
use sloplint_core::config::{
    Config, ConfigError, Mode, Strictness, finish_config, parse_config_deferred,
};
use sloplint_core::finding::Confidence;
use sloplint_core::text::normalize_rel_path;
use sloplint_core::{CustomRuleSpec, FailOn};

use crate::discover;
use crate::error::{RunError, io_error};
use crate::fileio::{Capped, Links, read_capped, read_capped_string};
use crate::globs::{Separators, glob_set};

/// Measured: this repository's own `sloplint.toml` is 65 bytes; the cap stops oversized hostile input at the read.
pub const MAX_CONFIG_FILE_BYTES: u64 = 1_048_576;

/// 16 files at the single-file maximum.
pub const MAX_CUSTOM_RULES_TOTAL_BYTES: u64 = 16_777_216;

/// Measured ~186-209 bytes per v1 entry and `severity` adds at most 22; 512 MiB gives 2.3x headroom at the 1,000,000 entry ceiling.
pub const MAX_BASELINE_BYTES: u64 = 536_870_912;

pub const CONFIG_FILE: &str = "sloplint.toml";

#[derive(Debug, Clone)]
pub struct Location {
    pub root: PathBuf,
    pub config_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Overrides {
    pub strictness: Option<Strictness>,
    pub mode: Option<Mode>,
    pub fail_on: Option<FailOn>,
    pub min_confidence: Option<Confidence>,
}

pub struct Loaded {
    pub config: Config,
    /// Custom-rule files as `(relative path, text)`, sorted by path.
    pub custom_sources: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct Peek {
    project: Option<PeekProject>,
}

#[derive(Deserialize)]
struct PeekProject {
    #[serde(default)]
    custom_rule_files: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CustomRuleFile {
    #[serde(default)]
    custom_rules: Vec<CustomRuleSpec>,
}

pub fn locate(
    cwd: &Path,
    root: Option<&Path>,
    config: Option<&Path>,
) -> Result<Location, RunError> {
    let config_path = config.map(|path| cwd.join(path));
    let location = match (root, config_path) {
        (Some(root), config_path) => Location {
            root: cwd.join(root),
            config_path,
        },
        (None, Some(config_path)) => Location {
            root: config_path
                .parent()
                .map_or_else(|| cwd.to_path_buf(), Path::to_path_buf),
            config_path: Some(config_path),
        },
        (None, None) => Location {
            root: find_root(cwd)?,
            config_path: None,
        },
    };
    let resolved = fs::canonicalize(&location.root).map_err(|source| {
        if (source.kind() == io::ErrorKind::NotFound
            || source.kind() == io::ErrorKind::NotADirectory)
            && (root.is_some() || location.config_path.is_some())
        {
            RunError::PathNotFound {
                path: location.root.clone(),
            }
        } else {
            io_error(&location.root, source)
        }
    })?;
    if root.is_some() && !resolved.is_dir() {
        return Err(RunError::NotADirectory { path: resolved });
    }
    Ok(Location {
        root: resolved,
        config_path: location.config_path,
    })
}

/// Load the config without relying on metadata from root discovery. The default config
/// is opened no-follow, like a custom rule file. An explicit `-c` path is read as given.
pub fn load(location: &Location, overrides: Overrides) -> Result<Loaded, RunError> {
    let (main, origin) = match &location.config_path {
        Some(path) => (read_required(path)?, origin_name(path)),
        None => {
            let path = location.root.join(CONFIG_FILE);
            match read_capped_string(&path, MAX_CONFIG_FILE_BYTES, Links::NoFollow) {
                Ok(text) => (text, origin_name(&path)),
                Err(source) if source.kind() == io::ErrorKind::NotFound => {
                    match fs::symlink_metadata(&path) {
                        Ok(meta) if meta.file_type().is_symlink() => {
                            return Err(RunError::Io { path, source });
                        }
                        Ok(_) => {}
                        Err(meta_err) if meta_err.kind() == io::ErrorKind::NotFound => {}
                        Err(meta_err) => {
                            return Err(RunError::Io {
                                path,
                                source: meta_err,
                            });
                        }
                    }
                    (String::new(), origin_name(&path))
                }
                Err(source) => {
                    return Err(RunError::Io { path, source });
                }
            }
        }
    };
    let custom_sources = read_custom_sources(&location.root, &custom_rule_patterns(&main))?;
    let mut config = parse_config_deferred(&main, &origin)?;
    merge_custom_rules(&mut config, &custom_sources, &origin)?;
    finish_config(&config, &origin)?;
    if let Some(strictness) = overrides.strictness {
        config.project.strictness = strictness;
    }
    if let Some(mode) = overrides.mode {
        config.project.mode = mode;
    }
    if let Some(fail_on) = overrides.fail_on {
        config.project.fail_on = fail_on;
    }
    if let Some(min_confidence) = overrides.min_confidence {
        config.project.min_confidence = min_confidence;
    }
    Ok(Loaded {
        config,
        custom_sources,
    })
}

/// Symlink chains are canonicalized whole and rejected outside `root`; a dangling leaf is refused unfollowed; `root` must arrive canonical; creates nothing.
pub fn resolve_within_root(root: &Path, name: &str) -> Result<PathBuf, RunError> {
    let rel = Path::new(name);
    if name.is_empty() || rel.is_absolute() {
        return Err(RunError::BaselineOutsideRoot {
            path: PathBuf::from(name),
        });
    }
    let candidate = root.join(rel);
    match fs::canonicalize(&candidate) {
        Ok(resolved) => {
            if !resolved.starts_with(root) {
                return Err(RunError::BaselineOutsideRoot {
                    path: PathBuf::from(name),
                });
            }
            Ok(resolved)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match fs::symlink_metadata(&candidate) {
                Ok(meta) if meta.file_type().is_symlink() => Err(RunError::BaselineOutsideRoot {
                    path: PathBuf::from(name),
                }),
                Ok(_) => Err(RunError::Io {
                    path: candidate.clone(),
                    source: error,
                }),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    let parent = candidate.parent().unwrap_or(root);
                    let canonical = fs::canonicalize(parent).map_err(|source| RunError::Io {
                        path: parent.to_path_buf(),
                        source,
                    })?;
                    let resolved = match candidate.file_name() {
                        Some(file) => canonical.join(file),
                        None => canonical,
                    };
                    if !resolved.starts_with(root) {
                        return Err(RunError::BaselineOutsideRoot {
                            path: PathBuf::from(name),
                        });
                    }
                    Ok(resolved)
                }
                Err(source) => Err(RunError::Io {
                    path: candidate.clone(),
                    source,
                }),
            }
        }
        Err(source) => Err(RunError::Io {
            path: candidate.clone(),
            source,
        }),
    }
}

fn find_root(cwd: &Path) -> Result<PathBuf, RunError> {
    for dir in cwd.ancestors() {
        let path = dir.join(CONFIG_FILE);
        // Even an unusable config marks the project. Let load report it at this root.
        match fs::symlink_metadata(&path) {
            Ok(_) => return Ok(dir.to_path_buf()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(source) => return Err(RunError::Io { path, source }),
        }
        if dir.join(".git").exists() {
            return Ok(dir.to_path_buf());
        }
    }
    Ok(cwd.to_path_buf())
}

fn read_required(path: &Path) -> Result<String, RunError> {
    read_capped_string(path, MAX_CONFIG_FILE_BYTES, Links::Follow).map_err(|source| {
        if source.kind() == io::ErrorKind::NotFound || source.kind() == io::ErrorKind::NotADirectory
        {
            RunError::PathNotFound {
                path: path.to_path_buf(),
            }
        } else {
            RunError::Io {
                path: path.to_path_buf(),
                source,
            }
        }
    })
}

fn origin_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || CONFIG_FILE.to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn custom_rule_patterns(text: &str) -> Vec<String> {
    toml::from_str::<Peek>(text)
        .ok()
        .and_then(|peek| peek.project)
        .map(|project| project.custom_rule_files)
        .unwrap_or_default()
}

/// Validation runs on the pattern as written so errors keep the author's spelling;
/// stripping `./`/`.\\` prefixes is only for matching and root discovery.
fn normalize_custom_pattern(pattern: &str) -> String {
    let mut rest = pattern;
    while let Some(stripped) = rest.strip_prefix("./").or_else(|| rest.strip_prefix(".\\")) {
        rest = stripped;
    }
    rest.to_string()
}

fn read_custom_sources(
    root: &Path,
    patterns: &[String],
) -> Result<Vec<(String, String)>, RunError> {
    if patterns.is_empty() {
        return Ok(Vec::new());
    }
    let mut normalized = Vec::with_capacity(patterns.len());
    for pattern in patterns {
        custom_selection(pattern)?;
        normalized.push(normalize_custom_pattern(pattern));
    }
    let matcher = glob_set(&normalized, "project.custom_rule_files", Separators::Any)?;
    let roots = custom_source_roots(root, &normalized)?;
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    let mut total_bytes: u64 = 0;
    for base in &roots {
        read_custom_root(root, base, &matcher, &mut sources, &mut total_bytes)?;
    }
    Ok(sources.into_iter().collect())
}

enum CustomSelection<'a> {
    Literal(&'a str),
    Prefix(&'a str),
}

fn custom_selection(pattern: &str) -> Result<CustomSelection<'_>, ConfigError> {
    if pattern.starts_with('/') || pattern.starts_with('\\') || Path::new(pattern).is_absolute() {
        return Err(ConfigError::Glob {
            key: "project.custom_rule_files".to_string(),
            glob: pattern.to_string(),
            message: "pattern must be relative".to_string(),
        });
    }
    if pattern.split(['/', '\\']).any(|part| part == "..") {
        return Err(ConfigError::Glob {
            key: "project.custom_rule_files".to_string(),
            glob: pattern.to_string(),
            message: "pattern cannot contain `..`".to_string(),
        });
    }
    let mut end = None;
    for (index, c) in pattern.char_indices() {
        if matches!(c, '*' | '?' | '[' | '{' | '\\') {
            end = Some(index);
            break;
        }
    }
    match end {
        None => Ok(CustomSelection::Literal(pattern)),
        Some(index) => match pattern[..index].rfind('/') {
            Some(pos) => Ok(CustomSelection::Prefix(&pattern[..index][..pos])),
            None => Ok(CustomSelection::Prefix("")),
        },
    }
}

fn custom_source_roots(root: &Path, patterns: &[String]) -> Result<BTreeSet<PathBuf>, ConfigError> {
    let mut roots = BTreeSet::new();
    for pattern in patterns {
        match custom_selection(pattern)? {
            CustomSelection::Literal(rel) => {
                roots.insert(root.join(rel));
            }
            CustomSelection::Prefix(dir) => {
                if dir.is_empty() {
                    roots.insert(root.to_path_buf());
                } else {
                    roots.insert(root.join(dir));
                }
            }
        }
    }
    Ok(roots)
}

fn read_custom_root(
    root: &Path,
    base: &Path,
    matcher: &GlobSet,
    sources: &mut BTreeMap<String, String>,
    total_bytes: &mut u64,
) -> Result<(), RunError> {
    let symlink_refusal = |glob: &str| ConfigError::Glob {
        key: "project.custom_rule_files".to_string(),
        glob: glob.to_string(),
        message: "custom rule file cannot be a symlink".to_string(),
    };
    let is_root = base == root;
    if !is_root {
        match has_dir_symlink(root, base) {
            Ok(true) => {
                let rel = base
                    .strip_prefix(root)
                    .ok()
                    .and_then(normalize_rel_path)
                    .unwrap_or_else(|| base.display().to_string());
                return Err(RunError::Config(symlink_refusal(&rel)));
            }
            Ok(false) => {}
            Err((_, source))
                if source.kind() == io::ErrorKind::NotFound
                    || source.kind() == io::ErrorKind::NotADirectory =>
            {
                return Ok(());
            }
            Err((path, source)) => return Err(RunError::Io { path, source }),
        }
    }
    match fs::symlink_metadata(base) {
        Ok(meta) if meta.file_type().is_symlink() => {
            if !is_root {
                let rel = base
                    .strip_prefix(root)
                    .ok()
                    .and_then(normalize_rel_path)
                    .unwrap_or_else(|| base.display().to_string());
                return Err(RunError::Config(symlink_refusal(&rel)));
            }
        }
        Ok(_) => {}
        Err(source)
            if source.kind() == io::ErrorKind::NotFound
                || source.kind() == io::ErrorKind::NotADirectory =>
        {
            return Ok(());
        }
        Err(source) => {
            return Err(RunError::Io {
                path: base.to_path_buf(),
                source,
            });
        }
    }
    let mut builder = WalkBuilder::new(base);
    builder
        .standard_filters(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|entry| {
            entry
                .path()
                .file_name()
                .is_none_or(|name| name != std::ffi::OsStr::new(".git"))
        });
    for result in builder.build() {
        let entry = result.map_err(|error| discover::walk_error(root, error))?;
        let Some(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            continue;
        }
        let Ok(relative) = entry.path().strip_prefix(root) else {
            continue;
        };
        let Some(rel) = normalize_rel_path(relative) else {
            continue;
        };
        if rel.is_empty() || !matcher.is_match(rel.as_str()) || sources.contains_key(&rel) {
            continue;
        }
        if kind.is_symlink() {
            return Err(RunError::Config(symlink_refusal(&rel)));
        }
        let bytes = read_custom_file(entry.path()).map_err(|source| RunError::Io {
            path: entry.path().to_path_buf(),
            source,
        })?;
        let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let next_total = total_bytes.saturating_add(len);
        if next_total > MAX_CUSTOM_RULES_TOTAL_BYTES {
            return Err(RunError::Io {
                path: entry.path().to_path_buf(),
                source: io::Error::new(
                    io::ErrorKind::FileTooLarge,
                    format!(
                        "custom rule files exceed total ceiling of {MAX_CUSTOM_RULES_TOTAL_BYTES} bytes"
                    ),
                ),
            });
        }
        let text = String::from_utf8(bytes).map_err(|_| RunError::Io {
            path: entry.path().to_path_buf(),
            source: io::Error::new(
                io::ErrorKind::InvalidData,
                "stream did not contain valid UTF-8",
            ),
        })?;
        *total_bytes = next_total;
        sources.insert(rel, text);
    }
    Ok(())
}

fn has_dir_symlink(root: &Path, candidate: &Path) -> Result<bool, (PathBuf, io::Error)> {
    let mut current = candidate.parent();
    while let Some(dir) = current {
        if dir == root {
            break;
        }
        if !dir.starts_with(root) {
            return Ok(true);
        }
        match fs::symlink_metadata(dir) {
            Ok(meta) if meta.file_type().is_symlink() => return Ok(true),
            Ok(_) => {}
            Err(source) => return Err((dir.to_path_buf(), source)),
        }
        current = dir.parent();
    }
    Ok(false)
}

fn merge_custom_rules(
    config: &mut Config,
    sources: &[(String, String)],
    origin: &str,
) -> Result<(), ConfigError> {
    let mut origins: BTreeMap<String, String> = config
        .custom_rules
        .iter()
        .map(|spec| (spec.id.clone(), origin.to_string()))
        .collect();
    for (rel, text) in sources {
        let file: CustomRuleFile =
            toml::from_str(text).map_err(|error| ConfigError::from_toml(rel, text, &error))?;
        for spec in file.custom_rules {
            if let Some(previous) = origins.get(&spec.id) {
                return Err(ConfigError::CustomRule {
                    id: spec.id.clone(),
                    message: format!("{previous} and {rel} both define this id"),
                });
            }
            origins.insert(spec.id.clone(), rel.clone());
            config.custom_rules.push(spec);
        }
    }
    Ok(())
}

fn read_custom_file(path: &Path) -> io::Result<Vec<u8>> {
    match read_capped(path, MAX_CONFIG_FILE_BYTES, Links::NoFollow) {
        Ok(Capped::Bytes(bytes, _)) => Ok(bytes),
        Ok(Capped::TooLarge(len)) if len > MAX_CONFIG_FILE_BYTES => Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            format!("file of {len} bytes exceeds ceiling of {MAX_CONFIG_FILE_BYTES} bytes"),
        )),
        Ok(Capped::TooLarge(_)) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file grew while being read",
        )),
        Ok(Capped::NotRegular(source)) | Err(source) => Err(source),
    }
}
