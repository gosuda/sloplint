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

/// Spawns this test binary as a fresh process so the global Rayon pool starts
/// unused, then runs the ignored `cache_pool_probe_subprocess` test inside it
/// with the probe mode and worker count in the environment.
fn probe_subprocess(mode: &str, workers: usize) -> std::process::Output {
    let project_root = tempfile::tempdir().unwrap();
    std::fs::write(project_root.path().join("main.rs"), "fn main() {}").unwrap();
    let cache_home = tempfile::tempdir().unwrap();
    // Canonicalize both tempdir paths, as in `cache_home()`, because tempdirs
    // can sit under group-writable parents that `vet_existing` refuses.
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

/// The probe runs in a subprocess; inside one it only verifies the environment
/// marker and exits through `pool_probe`.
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
    let output = probe_subprocess("open", 1);
    assert!(
        output.status.success(),
        "one-worker probe failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn cache_open_inside_parallel_pool_matches_cold_results() {
    let output = probe_subprocess("parallel", 4);
    assert!(
        output.status.success(),
        "parallel probe failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn global_pool_first_is_detected_by_the_same_assertion() {
    let output = probe_subprocess("control_first", 1);
    assert!(
        output.status.success(),
        "the control must succeed: the probe verifies using the global pool first makes the \
         second build_global() call fail internally, after which it exits 0"
    );
}
