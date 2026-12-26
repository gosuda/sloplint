use super::{Config, config_key};
use sloplint_core::{Confidence, FailOn, config::Mode};

#[test]
fn gate_only_settings_keep_the_cache_key() {
    let base = Config::default();
    let mut gated = Config::default();
    gated.project.fail_on = FailOn::Never;
    gated.project.min_confidence = Confidence::High;
    gated.project.mode = Mode::Ratchet;
    gated.project.baseline = String::from("other-baseline.json");
    let custom_sources = vec![("rel".to_string(), "text".to_string())];
    let uncut = config_key(&base, &custom_sources).unwrap();
    let regated = config_key(&gated, &custom_sources).unwrap();
    assert_eq!(
        uncut, regated,
        "fail_on, min_confidence, mode, and baseline must not invalidate the cache"
    );
}

#[test]
fn rule_level_changes_the_cache_key() {
    let base = Config::default();
    let mut changed = Config::default();
    let mut table = toml::Table::new();
    table.insert("level".to_string(), toml::Value::String("off".to_string()));
    changed.rules.insert("grep/generic-name".to_string(), table);
    let custom_sources = vec![("rel".to_string(), "text".to_string())];
    let uncut = config_key(&base, &custom_sources).unwrap();
    let releveled = config_key(&changed, &custom_sources).unwrap();
    assert_ne!(
        uncut, releveled,
        "a rule level changes analysis and must invalidate the cache"
    );
}

#[test]
fn support_globs_change_the_cache_key() {
    let base = Config::default();
    let mut changed = Config::default();
    changed.project.support_globs = vec!["**/helpers/**".to_string()];
    let custom_sources = vec![("rel".to_string(), "text".to_string())];
    let uncut = config_key(&base, &custom_sources).unwrap();
    let releveled = config_key(&changed, &custom_sources).unwrap();
    assert_ne!(
        uncut, releveled,
        "support globs change file roles and must invalidate the cache"
    );
}

#[test]
fn stale_format_and_foreign_config_shards_are_pruned() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("cache");
    let shards = dir.join(super::SHARD_DIR);
    super::dirs::create_private(&shards).unwrap();
    let key = [7u8; 32];
    let cache = super::Cache {
        dir: dir.clone(),
        key,
    };
    let stale_byte = 0x11u8;
    let stale_payload = postcard::to_allocvec(&super::ShardWrite {
        version: super::VERSION + 1,
        config_key: &key,
        files: &[],
    })
    .unwrap();
    let mut stale_file = Vec::with_capacity(32 + stale_payload.len());
    stale_file.extend_from_slice(blake3::hash(&stale_payload).as_bytes());
    stale_file.extend_from_slice(&stale_payload);
    std::fs::write(shards.join(super::shard_file(stale_byte)), &stale_file).unwrap();
    let foreign_byte = 0x22u8;
    let foreign_key = [9u8; 32];
    let foreign_payload = postcard::to_allocvec(&super::ShardWrite {
        version: super::VERSION,
        config_key: &foreign_key,
        files: &[],
    })
    .unwrap();
    let mut foreign_file = Vec::with_capacity(32 + foreign_payload.len());
    foreign_file.extend_from_slice(blake3::hash(&foreign_payload).as_bytes());
    foreign_file.extend_from_slice(&foreign_payload);
    std::fs::write(shards.join(super::shard_file(foreign_byte)), &foreign_file).unwrap();
    let (stale_decoded, stale_observed) = cache.decode_shard(&shards, stale_byte);
    assert!(
        stale_decoded.is_none(),
        "a version+1 shard must be rejected"
    );
    assert!(
        stale_observed.is_some(),
        "a rejected shard must report an observation for pruning"
    );
    let (foreign_decoded, foreign_observed) = cache.decode_shard(&shards, foreign_byte);
    assert!(
        foreign_decoded.is_none(),
        "a foreign config_key shard must be rejected"
    );
    assert!(
        foreign_observed.is_some(),
        "a rejected shard must report an observation for pruning"
    );
    let loaded = cache.load();
    assert_eq!(
        loaded.entry_count(),
        0,
        "rejected shards must load no entries"
    );
    assert!(
        !shards.join(super::shard_file(stale_byte)).exists(),
        "a stale-format shard must be pruned"
    );
    assert!(
        !shards.join(super::shard_file(foreign_byte)).exists(),
        "a foreign-config shard must be pruned"
    );
}

#[cfg(unix)]
#[test]
fn probe_file_matches_owned_dir_owner() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("ns");
    std::fs::create_dir(&target).unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dir_uid = std::fs::symlink_metadata(&target).unwrap().uid();
    let probe = super::dirs::probe_uid(&target).unwrap();
    assert_eq!(dir_uid, probe, "a probe must share its owned dir uid");
    assert!(
        super::dirs::vet_existing(&target).is_ok(),
        "an owned 0755 dir must vet clean"
    );
}

#[cfg(unix)]
#[test]
fn mismatched_owners_are_refused() {
    assert!(super::dirs::owner_ok(1000, 1000), "matching uids must pass");
    assert!(
        !super::dirs::owner_ok(1000, 1001),
        "mismatched uids must be refused"
    );
}

#[cfg(test)]
mod support {
    use std::fs;
    use std::io::{self, Write as _};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Barrier};

    use sloplint_core::Config;

    use super::super::{Cache, FileOutput, NAMESPACE, ShardWrite, VERSION, open};

    pub(super) fn file_output(tag: &str) -> FileOutput {
        FileOutput {
            hash: *blake3::hash(tag.as_bytes()).as_bytes(),
            parsed: true,
            timed_out: false,
            findings: Vec::new(),
            suppressions: Vec::new(),
            world: sloplint_core::facts::WorldFacts {
                lang: sloplint_core::lang::Lang::Rust,
                role: sloplint_core::role::CodeRole::Library,
                regions: Vec::new(),
                package: String::new(),
                package_from_manifest: false,
                has_inline_tests: false,
                public_functions: 0,
                definitions: Vec::new(),
                abstractions: Vec::new(),
                impls: Vec::new(),
                barrel: None,
                type_module: None,
                imports: Vec::new(),
                reexports: Vec::new(),
            },
            swift_scopes: sloplint_syntax::SwiftScopes::default(),
            implementation: None,
        }
    }

    pub(super) fn write_shard_once(
        cache: &Cache,
        shard_path: &Path,
        entry: (&str, &FileOutput),
        gates: (&Barrier, &Barrier),
    ) -> io::Result<()> {
        let entries = vec![entry];
        let bytes = postcard::to_allocvec(&ShardWrite {
            version: VERSION,
            config_key: &cache.key,
            files: &entries,
        })
        .unwrap();
        let tmp_path = cache
            .stage_shard(shard_path, &bytes)
            .expect("staging must succeed");
        gates.0.wait();
        gates.1.wait();
        Cache::publish_staged_shard(&tmp_path, shard_path)
    }

    pub(super) struct ReaderStop(pub(super) Arc<AtomicBool>);

    impl Drop for ReaderStop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    fn snapshot(root: &Path, skip: &Path) -> Vec<(PathBuf, Option<std::time::SystemTime>, u64)> {
        fn walk(
            dir: &Path,
            skip: &Path,
            out: &mut Vec<(PathBuf, Option<std::time::SystemTime>, u64)>,
        ) {
            let Ok(entries) = fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.starts_with(skip) {
                    continue;
                }
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    walk(&path, skip, out);
                } else if kind.is_file() {
                    let meta = entry.metadata().ok();
                    out.push((
                        path,
                        meta.as_ref().and_then(|m| m.modified().ok()),
                        meta.map(|m| m.len()).unwrap_or(0),
                    ));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, skip, &mut out);
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn probe_mode(args: &[String]) -> String {
        std::env::var("SLOPLINT_CACHE_PROBE_MODE")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| {
                args.iter()
                    .rev()
                    .find_map(|arg| {
                        let value = arg.trim().trim_start_matches('-');
                        let value = value.rsplit('=').next().unwrap_or(value);
                        match value {
                            "open" | "parallel" | "control_first" => Some(value.to_string()),
                            _ => None,
                        }
                    })
                    .unwrap_or_else(|| "open".to_string())
            })
    }

    fn run_control_first(cache_home: PathBuf, project_root: &Path) -> ! {
        rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build_global()
            .expect("first global pool build");
        let mut big = vec![0u8; 4 * 1024 * 1024];
        for (index, byte) in big.iter_mut().enumerate() {
            *byte = (index % 251) as u8;
        }
        let mut hasher = blake3::Hasher::new();
        hasher.update_rayon(&big);
        hasher.finalize();
        assert!(
            rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .build_global()
                .is_err(),
            "control: a second global pool build must fail after global-pool use"
        );
        let config = Config::default();
        let _ = open(Some(cache_home), project_root, &config, &[]);
        std::process::exit(0)
    }

    fn run_parallel_probe(cache_home: &Path, project_root: &Path, workers: usize) {
        let options = |use_cache: bool| crate::RunOptions {
            cwd: project_root.to_path_buf(),
            root: Some(project_root.to_path_buf()),
            use_cache,
            cache_root: Some(cache_home.to_path_buf()),
            jobs: workers,
            ..crate::RunOptions::default()
        };
        let cold = crate::run(&options(false)).expect("cold run");
        let warm = crate::run(&options(true)).expect("warm run");
        assert_eq!(
            format!("{:?}", cold.findings),
            format!("{:?}", warm.findings),
            "cached findings must equal the cold findings"
        );
        let warm_again = crate::run(&options(true)).expect("warm rerun");
        assert_eq!(
            format!("{:?}", warm.findings),
            format!("{:?}", warm_again.findings),
            "a cache hit must equal the cold run"
        );
        let cache_dir = cache_home.join(NAMESPACE);
        let after_warm = snapshot(&cache_dir, project_root);
        assert!(
            !after_warm.is_empty(),
            "the warm run must have stored cache shards"
        );
        let warm_rerun = crate::run(&options(true)).expect("second warm rerun");
        assert_eq!(
            format!("{:?}", warm_again.findings),
            format!("{:?}", warm_rerun.findings),
            "a second cache hit must equal the cold run"
        );
        assert_eq!(
            after_warm,
            snapshot(&cache_dir, project_root),
            "a cache hit must not rewrite shard files"
        );
    }

    pub(crate) fn pool_probe(args: &[String]) {
        let workers = std::env::var("SLOPLINT_CACHE_PROBE_WORKERS")
            .ok()
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(1)
            .max(1);
        let cache_home = std::env::var_os("SLOPLINT_CACHE_PROBE_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let project_root = std::env::var_os("SLOPLINT_CACHE_PROBE_ROOT")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/nonexistent"));

        let mode = probe_mode(args);
        if mode == "control_first" {
            run_control_first(cache_home, &project_root);
        }
        if mode == "parallel" {
            run_parallel_probe(&cache_home, &project_root, workers);
        } else {
            let options = crate::RunOptions {
                cwd: project_root.clone(),
                root: Some(project_root.clone()),
                use_cache: true,
                cache_root: Some(cache_home.clone()),
                jobs: 1,
                ..crate::RunOptions::default()
            };
            crate::run(&options).expect("one-worker cached run");
            assert!(
                !snapshot(&cache_home.join(NAMESPACE), &project_root).is_empty(),
                "the one-worker run must have stored cache shards"
            );
        }
        assert!(
            rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .build_global()
                .is_ok(),
            "cache work must leave the global rayon pool unused"
        );
        let _ = io::stdout().flush();
        std::process::exit(0)
    }

    /// Spawns this test binary as a fresh process so the global Rayon pool starts
    /// unused, then runs the ignored `cache_pool_probe_subprocess` test inside it
    /// with the probe mode and worker count in the environment.
    pub(super) fn probe_subprocess(mode: &str, workers: usize) -> std::process::Output {
        let project_root = tempfile::tempdir().unwrap();
        fs::write(project_root.path().join("main.rs"), "fn main() {}").unwrap();
        let cache_home = tempfile::tempdir().unwrap();
        let cache_home_path = cache_home.path().canonicalize().unwrap();
        let project_root_path = project_root.path().canonicalize().unwrap();
        std::process::Command::new(std::env::current_exe().expect("test binary path"))
            .args(["cache_pool_probe_subprocess", "--ignored"])
            .env("SLOPLINT_CACHE_PROBE", "1")
            .env("SLOPLINT_CACHE_PROBE_MODE", mode)
            .env("SLOPLINT_CACHE_PROBE_WORKERS", workers.to_string())
            .env("SLOPLINT_CACHE_PROBE_HOME", &cache_home_path)
            .env("SLOPLINT_CACHE_PROBE_ROOT", &project_root_path)
            .output()
            .unwrap_or_else(|error| {
                panic!("spawn cache pool probe ({mode}, {workers} workers): {error}")
            })
    }
}

pub(crate) use support::pool_probe;

/// Two same-process writers of one shard stage under barriers: each stages fully, both wait,
/// then each publishes. A shared staging path lets one rename consume the other's file, so the
/// loser used to fail `ENOENT` or publish an empty shard. Readers racing the renames must see
/// only the old shard or one complete new shard, never a torn or mixed one.
#[test]
fn concurrent_writers_stage_independent_shards() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Barrier};
    use support::{ReaderStop, file_output, write_shard_once};

    let tmp = tempfile::tempdir().unwrap();
    let shards = tmp.path().join(super::SHARD_DIR);
    super::dirs::create_private(&shards).unwrap();
    let cache = super::Cache {
        dir: tmp.path().to_path_buf(),
        key: [7u8; 32],
    };
    let rel = "src/a.rs";
    let byte = super::shard_byte(rel);
    let shard_path = shards.join(super::shard_file(byte));

    let old = file_output("old");
    let old_entries = vec![(rel, &old)];
    cache.write_shard(&shard_path, &old_entries).unwrap();
    let (old_decoded, _) = cache.decode_shard(&shards, byte);
    let old_decoded = old_decoded.expect("the seeded shard must decode");

    let staged = Barrier::new(2);
    let publish = Barrier::new(2);
    let stop = Arc::new(AtomicBool::new(false));
    let reader_stop = Arc::clone(&stop);
    let cache_ref = &cache;
    let shard_ref = &shard_path;
    let staged_ref = &staged;
    let publish_ref = &publish;
    let results: Vec<std::io::Result<()>> = std::thread::scope(|scope| {
        let reader = scope.spawn(|| {
            while !reader_stop.load(Ordering::Relaxed) {
                let (decoded, _) = cache.decode_shard(&shards, byte);
                if let Some(entries) = decoded {
                    assert!(
                        entries.values().all(|slot| slot.output.is_some()),
                        "a committed shard must decode every staged output"
                    );
                    let matches_old = entries.len() == old_decoded.len()
                        && entries.iter().all(|(name, slot)| {
                            old_decoded
                                .get(name.as_ref())
                                .is_some_and(|old_slot| old_slot.hash == slot.hash)
                        });
                    let is_new = entries.len() == 1
                        && entries.values().all(|slot| {
                            slot.hash == *blake3::hash(b"new-a").as_bytes()
                                || slot.hash == *blake3::hash(b"new-b").as_bytes()
                        });
                    assert!(
                        matches_old || is_new,
                        "a reader must see the old shard or one complete new shard"
                    );
                } else {
                    assert!(
                        std::fs::symlink_metadata(&shard_path).is_err(),
                        "an undecodable read must mean the shard file is absent"
                    );
                }
            }
        });
        let new_a = file_output("new-a");
        let new_b = file_output("new-b");
        let a = scope.spawn(move || {
            write_shard_once(
                cache_ref,
                shard_ref,
                (rel, &new_a),
                (staged_ref, publish_ref),
            )
        });
        let b = scope.spawn(move || {
            write_shard_once(
                cache_ref,
                shard_ref,
                (rel, &new_b),
                (staged_ref, publish_ref),
            )
        });
        let results = {
            let _stop_on_exit = ReaderStop(Arc::clone(&stop));
            vec![
                a.join().unwrap_or_else(|_| panic!("writer a panicked")),
                b.join().unwrap_or_else(|_| panic!("writer b panicked")),
            ]
        };
        reader.join().unwrap_or_else(|_| panic!("reader panicked"));
        results
    });
    for result in results {
        result.unwrap_or_else(|error| panic!("both writers must publish: {error}"));
    }

    let leftovers: Vec<_> = std::fs::read_dir(&shards)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "no staging file may be abandoned");
    let (decoded, _) = cache.decode_shard(&shards, byte);
    let decoded = decoded.expect("the winning shard must still decode");
    assert_eq!(decoded.len(), 1);
    let slot = decoded.values().next().unwrap();
    assert!(
        slot.hash == *blake3::hash(b"new-a").as_bytes()
            || slot.hash == *blake3::hash(b"new-b").as_bytes(),
        "the published shard must be one writer's complete output"
    );
}

#[test]
#[ignore = "only meaningful as a fresh subprocess of the cache pool probe"]
fn cache_pool_probe_subprocess() {
    if std::env::var("SLOPLINT_CACHE_PROBE").as_deref() != Ok("1") {
        return;
    }
    let args: Vec<String> = std::env::args().collect();
    crate::cache_pool_probe(&args);
}

#[test]
fn cache_open_inside_one_worker_pool_leaves_global_pool_unused() {
    let output = support::probe_subprocess("open", 1);
    assert!(
        output.status.success(),
        "one-worker probe failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn cache_open_inside_parallel_pool_matches_cold_results() {
    let output = support::probe_subprocess("parallel", 4);
    assert!(
        output.status.success(),
        "parallel probe failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn global_pool_first_is_detected_by_the_same_assertion() {
    let output = support::probe_subprocess("control_first", 1);
    assert!(
        output.status.success(),
        "the control must succeed: the probe verifies using the global pool first makes the \
         second build_global() call fail internally, after which it exits 0"
    );
}
