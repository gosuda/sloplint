#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
work="$(mktemp -d)"
passed=0
failed=0

cleanup() {
  rm -rf -- "${work:?}"
}
on_exit() {
  local status=$?
  cleanup
  if [ "$failed" -ne 0 ]; then
    printf '%s\n' "selftest-release-scripts: $failed failed, $passed passed" >&2
    exit 1
  fi
  if [ "$status" -eq 0 ]; then
    printf '%s\n' "selftest-release-scripts: $passed passed"
  fi
}
trap on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

record() {
  if [ "$1" = ok ]; then
    passed=$((passed + 1))
  else
    failed=$((failed + 1))
    printf '%s\n' "FAIL: $2" >&2
  fi
}

expect_ok() {
  local name="$1"
  shift
  if "$@" >"$work/out.log" 2>&1; then
    record ok "$name"
  else
    record bad "$name (expected success)"
    sed 's/^/    /' "$work/out.log" >&2
  fi
}

expect_fail() {
  local name="$1" want="$2"
  shift 2
  if "$@" >"$work/out.log" 2>&1; then
    record bad "$name (expected failure)"
  elif grep -qF -- "$want" "$work/out.log"; then
    record ok "$name"
  else
    record bad "$name (missing '$want' in output)"
    sed 's/^/    /' "$work/out.log" >&2
  fi
}

bin="$work/bin"
state="$work/state"
mkdir -p "$bin" "$work/pub"
export STUB_STATE="$state"
export PATH="$bin:$PATH"

cat >"$bin/cargo" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
[ ! -e "$STUB_STATE/cargo-fail" ] || exit 101
manifest=""
prev=""
for arg in "$@"; do
  [ "$prev" = "--manifest-path" ] && manifest="$arg"
  prev="$arg"
done
if [ -n "$manifest" ] && [ -f "${STUB_UNITS:-/nonexistent}/$(basename "$(dirname "$manifest")").json" ]; then
  cat "${STUB_UNITS}/$(basename "$(dirname "$manifest")").json"
else
  cat "$STUB_STATE/metadata.json"
fi
STUB

cat >"$bin/gh" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
state="$STUB_STATE"
printf '%s\n' "$*" >>"$state/calls.log"
edit() {
  jq -c "$@" "$state/releases.json" >"$state/releases.tmp"
  mv "$state/releases.tmp" "$state/releases.json"
}
case "$1" in
  api)
    shift
    path=""
    expr="."
    paginate=0
    slurp=0
    method=GET
    fields='{}'
    while [ "$#" -gt 0 ]; do
      case "$1" in
        --paginate) paginate=1; shift ;;
        --slurp) slurp=1; shift ;;
        --jq) expr="$2"; shift 2 ;;
        -H) shift 2 ;;
        --method) method="$2"; shift 2 ;;
        -f) fields="$(jq -c --arg k "${2%%=*}" --arg v "${2#*=}" '.[$k] = $v' <<<"$fields")"; shift 2 ;;
        -F) fields="$(jq -c --arg k "${2%%=*}" --argjson v "${2#*=}" '.[$k] = $v' <<<"$fields")"; shift 2 ;;
        --silent) shift ;;
        *) path="$1"; shift ;;
      esac
    done
    fail_if() {
      if [ -e "$state/$1" ]; then
        printf '%s\n' "gh: HTTP 401: Bad credentials" >&2
        exit 1
      fi
    }
    case "$path" in
      repos/*/git/ref/tags/*)
        fail_if ref-fail
        if [ -e "$state/ref-moving" ]; then
          n="$(cat "$state/ref-moving-count" 2>/dev/null || echo 0)"
          n=$((n + 1))
          printf '%s\n' "$n" >"$state/ref-moving-count"
          if [ "$n" -gt 1 ]; then
            printf '{"object":{"type":"commit","sha":"2222222222222222222222222222222222222222"}}\n' | jq -r "$expr"
          else
            jq -r "$expr" "$state/ref.json"
          fi
        else
          jq -r "$expr" "$state/ref.json"
        fi
        ;;
      repos/*/git/tags/*) jq -r "$expr" "$state/tagobj.json" ;;
      repos/*/releases\?*)
        fail_if list-fail
        if [ "$paginate" != 1 ] || [ "$slurp" != 1 ]; then
          printf '%s\n' "gh: releases list requires --paginate --slurp" >&2
          exit 1
        fi
        lagging='.'
        lag="$(cat "$state/list-lag" 2>/dev/null || echo 0)"
        if [ "$lag" -gt 0 ]; then
          printf '%s\n' "$((lag - 1))" >"$state/list-lag"
          lagging='map(select(.id != 1))'
        fi
        if [ -e "$state/two-pages" ]; then
          jq -c "[[] , ($lagging)]" "$state/releases.json"
        else
          jq -c "[$lagging]" "$state/releases.json"
        fi
        ;;
      repos/*/releases/assets/*) cat "$state/blobs/${path##*/}" ;;
      repos/*/releases/*)
        if [ "$method" = PATCH ]; then
          edit --argjson id "${path##*/}" --argjson f "$fields" 'map(if .id == $id then . + {tag_name: "untagged"} + $f else . end)'
        else
          jq -c --argjson id "${path##*/}" '.[] | select(.id == $id)' "$state/releases.json"
          if [ -e "$state/after-verified.jq" ]; then
            edit -f "$state/after-verified.jq"
          fi
        fi
        ;;
      *) exit 1 ;;
    esac
    ;;
  release)
    sub="$2"
    tag="$3"
    case "$sub" in
      create)
        edit --arg t "$tag" '. + [{id: 1, tag_name: $t, draft: true, assets: []}]'
        if [ -e "$state/lag-on-create" ]; then
          printf '%s\n' 2 >"$state/list-lag"
        fi
        ;;
      upload)
        file="$4"
        name="${file##*/}"
        if [ -e "$state/upload-conflict" ] && [ "$(cat "$state/upload-conflict")" = "$name" ]; then
          printf '%s\n' "HTTP 409: conflict on $name" >&2
          exit 1
        fi
        if jq -e --arg t "$tag" --arg n "$name" '.[] | select(.tag_name == $t) | .assets[] | select(.name == $n)' "$state/releases.json" >/dev/null; then
          printf '%s\n' "HTTP 422: already_exists" >&2
          exit 1
        fi
        id="$(wc -l <"$state/calls.log" | tr -d ' ')"
        digest="${STUB_UPLOAD_DIGEST:-sha256:$(sha256sum "$file" | cut -d' ' -f1)}"
        cp "$file" "$state/blobs/$id"
        edit --arg t "$tag" --arg n "$name" --arg d "$digest" --argjson id "$id" \
          'map(if .tag_name == $t then .assets += [{id: $id, name: $n, state: "uploaded", digest: $d}] else . end)'
        if [ -e "$state/after-upload.jq" ] && [ "$name" = b.txt ]; then
          edit -f "$state/after-upload.jq"
        fi
        ;;
      delete-asset)
        edit --arg t "$tag" --arg n "$4" \
          'map(if .tag_name == $t then .assets |= map(select(.name != $n)) else . end)'
        ;;
      edit) edit --arg t "$tag" '([.[] | select(.tag_name == $t) | .id] | max) as $id | map(if .id == $id then .draft = false else . end)' ;;
      *) exit 1 ;;
    esac
    ;;
  *) exit 1 ;;
esac
STUB
chmod +x "$bin/cargo" "$bin/gh"

fresh_state() {
  if [ -f "$state/calls.log" ]; then
    cat "$state/calls.log" >>"$work/all-calls.log"
  fi
  rm -rf -- "${state:?}"
  mkdir -p "$state/blobs"
  : >"$state/calls.log"
}

metadata() {
  fresh_state
  printf '%s\n' "$1" >"$state/metadata.json"
}

verify_tag() {
  bash "$here/verify-release.sh" tag "$1"
}

same='{"packages":[{"name":"sloplint","version":"0.1.0","dependencies":[{"name":"sloplint-core","path":"crates/sloplint-core"}]},{"name":"sloplint-core","version":"0.1.0","dependencies":[]}]}'
mixed='{"packages":[{"name":"sloplint","version":"0.1.0","dependencies":[{"name":"sloplint-core","path":"crates/sloplint-core"}]},{"name":"sloplint-core","version":"9.9.9","dependencies":[]}]}'
units="$work/units"
grammars="$work/vendor"
export STUB_UNITS="$units"
export SLOPLINT_VENDOR_DIR="$grammars"
mkdir -p "$units" "$grammars/tree-sitter-fake"
: >"$grammars/tree-sitter-fake/Cargo.toml"
printf '%s\n' '{"packages":[{"name":"sloplint-grammar-fake","version":"0.1.0"}]}' >"$units/tree-sitter-fake.json"
metadata "$same"
expect_ok "a consistent workspace passes the tag check" verify_tag v0.1.0
metadata "$mixed"
expect_fail "a workspace member at another version is rejected" "sloplint-core has version 9.9.9, expected 0.1.0" verify_tag v0.1.0
if [ -s "$state/calls.log" ]; then
  record bad "a rejected tag wrote to the host"
else
  record ok "a rejected tag writes nothing"
fi
metadata "$same"
expect_ok "a matching grammar version passes" verify_tag v0.1.0
printf '%s\n' '{"packages":[{"name":"sloplint-grammar-fake","version":"0.0.9"}]}' >"$units/tree-sitter-fake.json"
expect_fail "a grammar at another version is rejected" "sloplint-grammar-fake has version 0.0.9, expected 0.1.0" verify_tag v0.1.0
printf '%s\n' '{"packages":[{"name":"sloplint-grammar-fake","version":"0.1.0"}]}' >"$units/tree-sitter-fake.json"
one="$same"
expect_fail "tag with another version is rejected" "expected 0.2.0" verify_tag v0.2.0
expect_fail "tag without v prefix is rejected" "must be v followed by" verify_tag 0.1.0
expect_fail "empty version after v is rejected" "must be v followed by" verify_tag v
metadata '{"packages":[{"name":"sloplint-core","version":"0.1.0"}]}'
expect_fail "missing sloplint package is rejected" "expected exactly one sloplint package" verify_tag v0.1.0
metadata '{"packages":[{"name":"sloplint","version":"0.1.0"},{"name":"sloplint","version":"0.1.0"}]}'
expect_fail "two sloplint packages are rejected" "expected exactly one sloplint package" verify_tag v0.1.0
metadata "$one"
touch "$state/cargo-fail"
expect_fail "cargo metadata failure is not swallowed" "release-units: cargo metadata failed" verify_tag v0.1.0

targets=(x86_64-unknown-linux-gnu x86_64-pc-windows-msvc)
dist="$work/dist"
workflow="$here/../.github/workflows/release.yml"

sbom_json() {
  jq -n --arg version "$1" '{
    bomFormat: "CycloneDX",
    specVersion: "1.5",
    metadata: {component: {name: "sloplint", version: $version}},
    components: [{name: "clap", version: "4.6.7"}]}'
}

build_dist() {
  local tag="$1" stage="$work/stage" target
  rm -rf -- "${dist:?}" "${stage:?}"
  mkdir -p "$dist" "$stage"
  printf '%s\n' binary >"$stage/sloplint"
  printf '%s\n' binary >"$stage/sloplint.exe"
  chmod 0755 "$stage/sloplint" "$stage/sloplint.exe"
  printf '%s\n' license >"$stage/LICENSE"
  local unix="sloplint-$tag-x86_64-unknown-linux-gnu.tar.gz" win="sloplint-$tag-x86_64-pc-windows-msvc.zip"
  tar -czf "$dist/$unix" -C "$stage" sloplint LICENSE
  (cd "$dist" && shasum -a 256 "$unix" >"$unix.sha256")
  python3 - "$dist/$win" "$stage" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], "w") as z:
    z.write(sys.argv[2] + "/sloplint.exe", "sloplint.exe")
    z.write(sys.argv[2] + "/LICENSE", "LICENSE")
PY
  printf '%s  %s' "$(sha256sum "$dist/$win" | cut -d' ' -f1)" "$win" >"$dist/$win.sha256"
  for target in "${targets[@]}"; do
    sbom_json "${tag#v}" >"$dist/sloplint-$tag-$target.cdx.json"
  done
}

verify_dist() {
  bash "$here/verify-release.sh" dist v1.0.0 "$dist" "${targets[@]}"
}

build_dist v1.0.0
expect_ok "complete dist passes, including a checksum file without trailing newline" verify_dist
build_dist v1.0.0
rm "$dist/sloplint-v1.0.0-x86_64-pc-windows-msvc.zip.sha256"
expect_fail "missing checksum file is rejected" "does not hold exactly the expected" verify_dist
build_dist v1.0.0
printf '%s\n' extra >"$dist/stray.txt"
expect_fail "unexpected file is rejected" "does not hold exactly the expected" verify_dist
build_dist v1.0.0
printf '%s' tampered >>"$dist/sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz"
expect_fail "archive that no longer matches its checksum is rejected" "sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz does not match sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz.sha256" verify_dist
build_dist v1.0.0
(cd "$dist" && printf '%s  %s\n' "$(sha256sum sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz | cut -d' ' -f1)" other.tar.gz >sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz.sha256)
expect_fail "checksum file naming another archive is rejected" ".sha256 names '" verify_dist
build_dist v1.0.0
mkdir "$work/stage2"
printf '%s\n' binary >"$work/stage2/sloplint"
chmod 0755 "$work/stage2/sloplint"
tar -czf "$dist/sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz" -C "$work/stage2" sloplint
(cd "$dist" && shasum -a 256 sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz >sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz.sha256)
expect_fail "archive without LICENSE is rejected" "sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz holds [sloplint ] instead of [LICENSE sloplint ]" verify_dist
build_dist v1.0.0
python3 - "$dist/sloplint-v1.0.0-x86_64-pc-windows-msvc.zip" "$work/stage" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], "w") as z:
    z.write(sys.argv[2] + "/sloplint.exe", "sloplint.exe")
PY
(cd "$dist" && shasum -a 256 sloplint-v1.0.0-x86_64-pc-windows-msvc.zip >sloplint-v1.0.0-x86_64-pc-windows-msvc.zip.sha256)
expect_fail "msvc zip without LICENSE is rejected" "sloplint-v1.0.0-x86_64-pc-windows-msvc.zip holds [sloplint.exe ] instead of [LICENSE sloplint.exe ]" verify_dist
build_dist v1.0.0
printf '%s\n' extra >"$work/stage/extra.txt"
python3 - "$dist/sloplint-v1.0.0-x86_64-pc-windows-msvc.zip" "$work/stage" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], "w") as z:
    z.write(sys.argv[2] + "/sloplint.exe", "sloplint.exe")
    z.write(sys.argv[2] + "/LICENSE", "LICENSE")
    z.write(sys.argv[2] + "/extra.txt", "extra.txt")
PY
(cd "$dist" && shasum -a 256 sloplint-v1.0.0-x86_64-pc-windows-msvc.zip >sloplint-v1.0.0-x86_64-pc-windows-msvc.zip.sha256)
expect_fail "msvc zip with an extra entry is rejected" "sloplint-v1.0.0-x86_64-pc-windows-msvc.zip holds [LICENSE extra.txt sloplint.exe ] instead of [LICENSE sloplint.exe ]" verify_dist
build_dist v1.0.0
printf '%s\n' extra >"$work/stage/zzz"
tar -czf "$dist/sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz" -C "$work/stage" sloplint LICENSE zzz
(cd "$dist" && shasum -a 256 sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz >sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz.sha256)
expect_fail "linux tar with an extra member is rejected" "sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz holds [LICENSE sloplint zzz ] instead of [LICENSE sloplint ]" verify_dist
build_dist v0.9.0
expect_fail "archives named for another tag are rejected" "does not hold exactly the expected" verify_dist

verify_archive() {
  bash "$here/verify-archive.sh" "$@"
}

repack_unix() {
  tar -czf "$dist/sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz.part" -C "$work/stage" sloplint LICENSE
  mv -f "$dist/sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz.part" "$dist/sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz"
  (cd "$dist" && shasum -a 256 sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz >sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz.sha256)
}

repack_win() {
  python3 - "$dist/sloplint-v1.0.0-x86_64-pc-windows-msvc.zip.part" "$work/stage" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], "w") as z:
    z.write(sys.argv[2] + "/sloplint.exe", "sloplint.exe")
    z.write(sys.argv[2] + "/LICENSE", "LICENSE")
PY
  mv -f "$dist/sloplint-v1.0.0-x86_64-pc-windows-msvc.zip.part" "$dist/sloplint-v1.0.0-x86_64-pc-windows-msvc.zip"
  (cd "$dist" && shasum -a 256 sloplint-v1.0.0-x86_64-pc-windows-msvc.zip >sloplint-v1.0.0-x86_64-pc-windows-msvc.zip.sha256)
}

unix_archive="$dist/sloplint-v1.0.0-x86_64-unknown-linux-gnu.tar.gz"
win_archive="$dist/sloplint-v1.0.0-x86_64-pc-windows-msvc.zip"

build_dist v1.0.0
expect_ok "archive executable matches the build output" \
  verify_archive "$unix_archive" sloplint --reference "$work/stage/sloplint"
expect_ok "windows archive executable matches the build output" \
  verify_archive "$win_archive" sloplint.exe --reference "$work/stage/sloplint.exe"

cat >"$work/fakebin" <<'FAKE'
#!/usr/bin/env bash
case "$1" in
  --version) printf 'sloplint 1.0.0\n' ;;
  check) exit 0 ;;
  *) exit 1 ;;
esac
FAKE
chmod +x "$work/fakebin"
build_dist v1.0.0
cp "$work/fakebin" "$work/stage/sloplint"
cp "$work/fakebin" "$work/stage/sloplint.exe"
chmod +x "$work/stage/sloplint" "$work/stage/sloplint.exe"
cp "$work/stage/sloplint" "$work/orig-unix"
cp "$work/stage/sloplint.exe" "$work/orig-win"
cmp -s "$work/stage/sloplint" "$work/orig-unix" ||
  { printf '%s\n' "selftest-release-scripts: fixture broke its own reference before archiving" >&2; exit 1; }
repack_unix
repack_win
expect_ok "unpacked executables pass version and self-lint" \
  verify_archive "$unix_archive" sloplint --reference "$work/orig-unix" \
    --version "sloplint 1.0.0" --self-lint
expect_ok "unpacked windows executable passes version and self-lint" \
  verify_archive "$win_archive" sloplint.exe --reference "$work/orig-win" \
    --version "sloplint 1.0.0" --self-lint

build_dist v1.0.0
: >"$work/stage/sloplint"
chmod 0755 "$work/stage/sloplint"
repack_unix
expect_fail "zero-length archive executable is rejected" "is empty" \
  verify_archive "$unix_archive" sloplint

build_dist v1.0.0
chmod 0644 "$work/stage/sloplint"
repack_unix
expect_fail "archive executable without the execute bit is rejected by dist verification" \
  "is not a nonempty executable" verify_dist

build_dist v1.0.0
printf '%s\n' different >"$work/stage/sloplint"
chmod 0755 "$work/stage/sloplint"
repack_unix
expect_fail "archive executable that differs from the build output is rejected" \
  "differs from the build output" \
  verify_archive "$unix_archive" sloplint --reference "$work/orig-unix"

build_dist v1.0.0
printf '%s\n' different >"$work/stage/sloplint.exe"
chmod 0755 "$work/stage/sloplint.exe"
repack_win
expect_fail "windows archive executable that differs from the build output is rejected" \
  "differs from the build output" \
  verify_archive "$win_archive" sloplint.exe --reference "$work/orig-win"

check_verify_step() {
  local verify_workflow="$1"
  local verify_step
  verify_step="$(yq '.jobs.build.steps[] | select(.name == "Verify archive contents") | .run' "$verify_workflow")"
  if [ -z "$verify_step" ]; then
    printf '%s\n' "selftest-release-scripts: Verify archive contents step not found in $verify_workflow"
    return 1
  fi
  local problems=0
  if ! grep -qF 'scripts/verify-archive.sh' <<<"$verify_step" || ! grep -qF -- '--reference' <<<"$verify_step" || ! grep -qF -- '--self-lint' <<<"$verify_step"; then
    problems=$((problems + 1))
  fi
  if ! grep -qF 'aarch64-pc-windows-msvc' <<<"$verify_step" || yq '.jobs.build.steps[] | select(.name == "Smoke-test binary")' "$verify_workflow" | grep -q .; then
    problems=$((problems + 1))
  fi
  [ "$problems" -eq 0 ]
}

expect_ok "build job verifies each archive against its build output" \
  check_verify_step "$workflow"

yq 'del(.jobs.build.steps[] | select(.name == "Verify archive contents"))' "$workflow" >"$work/release-noverify.yml"
expect_fail "a workflow without the archive verification step fails the check" \
  "selftest-release-scripts: Verify archive contents step not found" \
  check_verify_step "$work/release-noverify.yml"

sbom_path="$dist/sloplint-v1.0.0-x86_64-unknown-linux-gnu.cdx.json"
break_sbom() {
  build_dist v1.0.0
  jq "$1" "$sbom_path" >"$work/sbom.tmp"
  mv -- "$work/sbom.tmp" "$sbom_path"
}

build_dist v1.0.0
rm "$sbom_path"
expect_fail "missing SBOM is rejected" "does not hold exactly the expected" verify_dist
build_dist v1.0.0
printf '%s\n' 'not json' >"$sbom_path"
expect_fail "SBOM that is not JSON is rejected" "is not a CycloneDX 1.5 SBOM" verify_dist
break_sbom '.bomFormat = "SPDX"'
expect_fail "SBOM with another format is rejected" "is not a CycloneDX 1.5 SBOM" verify_dist
break_sbom '.specVersion = "1.3"'
expect_fail "SBOM with another spec version is rejected" "is not a CycloneDX 1.5 SBOM" verify_dist
break_sbom '.metadata.component.name = "other"'
expect_fail "SBOM describing another package is rejected" "is not a CycloneDX 1.5 SBOM" verify_dist
break_sbom '.metadata.component.version = "9.9.9"'
expect_fail "SBOM describing another version is rejected" "is not a CycloneDX 1.5 SBOM" verify_dist
break_sbom '.components = []'
expect_fail "SBOM without components is rejected" "is not a CycloneDX 1.5 SBOM" verify_dist
break_sbom 'del(.components)'
expect_fail "SBOM without a components array is rejected" "is not a CycloneDX 1.5 SBOM" verify_dist

sha="1111111111111111111111111111111111111111"
export GITHUB_REPOSITORY=owner/repo GITHUB_SHA="$sha"
printf '%s\n' alpha >"$work/pub/a.txt"
printf '%s\n' beta >"$work/pub/b.txt"
sum_a="sha256:$(sha256sum "$work/pub/a.txt" | cut -d' ' -f1)"
sum_b="sha256:$(sha256sum "$work/pub/b.txt" | cut -d' ' -f1)"

yq '.jobs.publish.steps[] | select(.name == "Publish release") | .run' "$workflow" >"$work/publish.sh"
[ -s "$work/publish.sh" ] || { printf '%s\n' "selftest-release-scripts: Publish release step not found in $workflow" >&2; exit 1; }

publish() {
  (cd "$here/.." && RELEASE_TAG=v1.0.0 RELEASE_DIST_DIR="$work/pub" bash --noprofile --norc -eo pipefail "$work/publish.sh")
}

scenario() {
  fresh_state
  printf '{"object":{"type":"commit","sha":"%s"}}\n' "$sha" >"$state/ref.json"
  printf '%s\n' "$1" >"$state/releases.json"
}

called() {
  grep -qF -- "$1" "$state/calls.log"
}
last_called() {
  tail -n 1 "$state/calls.log" | grep -qF -- "$1"
}
edited() {
  called "release edit" || called "--method PATCH"
}

asset() {
  printf '{"id":%s,"name":"%s","state":"%s","digest":%s}' "$1" "$2" "$3" "$4"
}

scenario '[]'
expect_ok "absent release is created as draft, filled, and published" publish
if called "release create v1.0.0 --draft --verify-tag" && called "--method PATCH repos/owner/repo/releases/1 "; then
  record ok "creation uses a verified-tag draft and ends with publication"
else
  record bad "creation flow calls"
fi

scenario '[]'
touch "$state/lag-on-create"
expect_ok "a new draft missing from the lagging release list is awaited" publish
if called "--method PATCH repos/owner/repo/releases/1 " && grep -qxF "api repos/owner/repo/releases/1" "$state/calls.log"; then
  record ok "lagging list still ends with publication, checked by release id"
else
  record bad "lagging list flow calls"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[$(asset 11 a.txt uploaded "\"$sum_a\"")]}]"
printf 'alpha\n' >"$state/blobs/11"
expect_ok "draft with one identical asset completes the rest" publish
if ! called "release upload v1.0.0 $work/pub/a.txt" && called "release upload v1.0.0 $work/pub/b.txt"; then
  record ok "identical asset is skipped, missing asset uploaded"
else
  record bad "skip-or-upload decision"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[$(asset 11 a.txt uploaded '"sha256:deadbeef"')]}]"
expect_fail "draft asset with different content fails" "with different content" publish
if ! called "release upload" && ! edited && ! called "delete-asset"; then
  record ok "mismatch changes nothing"
else
  record bad "mismatch mutated the release"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":false,\"assets\":[$(asset 11 a.txt uploaded "\"$sum_a\""),$(asset 12 b.txt uploaded "\"$sum_b\"")]}]"
expect_ok "published release with identical assets is a no-op" publish
if ! called "release create" && ! called "release upload" && ! edited; then
  record ok "published release is untouched"
else
  record bad "published release was modified"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":false,\"assets\":[$(asset 11 a.txt uploaded "\"$sum_a\"")]}]"
expect_fail "published release missing an asset fails" "refusing to modify a published release" publish
if ! called "release upload"; then
  record ok "published release gets no upload"
else
  record bad "uploaded into a published release"
fi

scenario '[]'
touch "$state/list-fail"
expect_fail "release listing failure is not treated as a missing release" "Bad credentials" publish
if ! called "release create"; then
  record ok "no draft is created after a listing failure"
else
  record bad "created a release after listing failure"
fi
if last_called "repos/owner/repo/releases?per_page=100"; then
  record ok "listing failure stops at the release listing"
else
  record bad "listing failure did not stop at the release listing"
fi

scenario '[]'
touch "$state/ref-fail"
expect_fail "tag lookup failure stops before any release call" "Bad credentials" publish
if ! called "release create"; then
  record ok "no draft is created after a tag lookup failure"
else
  record bad "created a release after tag lookup failure"
fi
if last_called "repos/owner/repo/git/ref/tags/v1.0.0"; then
  record ok "tag lookup failure stops at the tag lookup"
else
  record bad "tag lookup failure did not stop at the tag lookup"
fi

scenario '[]'
printf '{"object":{"type":"commit","sha":"%s"}}\n' 2222222222222222222222222222222222222222 >"$state/ref.json"
expect_fail "tag that moved off the built commit fails" "but this run built" publish
if ! called "release create"; then
  record ok "moved tag blocks creation"
else
  record bad "created a release for a moved tag"
fi

scenario '[]'
printf '{"object":{"type":"tag","sha":"3333333333333333333333333333333333333333"}}\n' >"$state/ref.json"
printf '{"object":{"type":"commit","sha":"%s"}}\n' "$sha" >"$state/tagobj.json"
expect_ok "annotated tag is dereferenced to its commit" publish

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[$(asset 11 a.txt starter null)]}]"
expect_ok "incomplete draft asset is replaced" publish
if called "release delete-asset v1.0.0 a.txt --yes" && called "release upload v1.0.0 $work/pub/a.txt"; then
  record ok "incomplete asset is deleted then re-uploaded"
else
  record bad "incomplete asset handling"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[$(asset 11 old.txt uploaded '"sha256:00"')]}]"
expect_fail "unexpected asset on the draft fails" "holds assets this run did not build" publish
if ! edited; then
  record ok "unexpected asset blocks publication"
else
  record bad "published with unexpected asset"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[$(asset 11 a.txt starter null),$(asset 12 b.txt uploaded '"sha256:deadbeef"')]}]"
expect_fail "a known conflict on a later asset fails before any upload" "with different content" publish
if ! called "release upload" && ! called "delete-asset" && ! edited; then
  record ok "known late conflict produces zero uploads and zero deletions"
else
  record bad "known late conflict still mutated the release"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[]}]"
printf '%s\n' b.txt >"$state/upload-conflict"
expect_fail "an upload-time conflict aborts the run" "conflict on b.txt" publish
rm -f "$state/upload-conflict"
if ! edited; then
  record ok "upload-time conflict blocks publication"
else
  record bad "published after an upload conflict"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[]}]"
echo '.[0].assets += [{id: 999, name: "old.txt", state: "uploaded", digest: "sha256:00"}]' >"$state/after-upload.jq"
expect_fail "an asset appearing during upload blocks publication" "holds assets this run did not build after upload: old.txt" publish
if called "release upload v1.0.0 $work/pub/a.txt" && called "release upload v1.0.0 $work/pub/b.txt" && ! edited; then
  record ok "an asset appearing during upload leaves the draft unpublished"
else
  record bad "unexpected refreshed asset was not handled"
fi
if ! called "delete-asset" && jq -e '.[0] | .draft and any(.assets[]; .name == "old.txt")' "$state/releases.json" >/dev/null; then
  record ok "unexpected refreshed asset is preserved on the draft"
else
  record bad "unexpected refreshed asset was removed"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[]}]"
echo '.[0].tag_name = "v1.0.0-retagged" | . + [{id: 8, tag_name: "v1.0.0", draft: true, assets: []}]' >"$state/after-upload.jq"
expect_fail "a draft retagged during the run fails" "was retagged to v1.0.0-retagged during the run" publish
if ! edited && ! called "release create" && jq -e 'length == 2 and all(.[]; .draft)' "$state/releases.json" >/dev/null; then
  record ok "neither the retagged draft nor the new draft on its old tag is published"
else
  record bad "published after the draft tag changed"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[]}]"
echo '. + [{id: 8, tag_name: "v1.0.0", draft: true, assets: []}]' >"$state/after-upload.jq"
expect_ok "a second release on the same tag during the run is left alone" publish
if jq -e 'map([.id, .tag_name, .draft]) == [[7, "v1.0.0", false], [8, "v1.0.0", true]]' "$state/releases.json" >/dev/null; then
  record ok "only the verified release is published, and it keeps its tag"
else
  record bad "expected only release 7 published, got $(jq -c 'map([.id, .tag_name, .draft])' "$state/releases.json")"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[]}]"
echo '.[0].tag_name = "v1.0.1"' >"$state/after-verified.jq"
expect_fail "a draft retagged after verification fails" "immediately before publication" publish
if ! edited && jq -e '.[0] | .draft and .tag_name == "v1.0.1"' "$state/releases.json" >/dev/null; then
  record ok "a draft retagged after verification stays unpublished on its new tag"
else
  record bad "published over a post-verification retag"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[]}]"
echo '.[0].draft = false' >"$state/after-upload.jq"
expect_fail "a draft published by someone else during the run fails" "draft state changed from true to false during the run" publish
if ! edited; then
  record ok "a changed draft state is not published over"
else
  record bad "edited a release whose draft state changed"
fi

scenario '[{"id":7,"tag_name":"v1.0.0","draft":true,"assets":[]},{"id":8,"tag_name":"v1.0.0","draft":true,"assets":[]}]'
expect_fail "duplicate releases for one tag fail" "more than one release uses tag" publish
if ! called "release create" && ! edited; then
  record ok "duplicate releases change nothing"
else
  record bad "duplicate releases mutated the release"
fi

scenario '[]'
export STUB_UPLOAD_DIGEST="sha256:ffff"
expect_fail "upload that lands with another digest fails" "after upload" publish
unset STUB_UPLOAD_DIGEST
if ! edited; then
  record ok "bad upload digest blocks publication"
else
  record bad "published after bad digest"
fi

scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[$(asset 11 a.txt uploaded null)]}]"
printf 'alpha\n' >"$state/blobs/11"
expect_ok "asset without API digest is compared by downloading it" publish
if ! called "release upload v1.0.0 $work/pub/a.txt"; then
  record ok "downloaded identical asset is skipped"
else
  record bad "re-uploaded identical asset"
fi
if called "releases/assets/11"; then
  record ok "identical blob without digest is compared via asset download"
else
  record bad "identical blob without digest skipped the asset download"
fi
scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":true,\"assets\":[$(asset 11 a.txt uploaded null),$(asset 12 b.txt uploaded "\"$sum_b\"")]}]"
printf '%s\n' stale >"$state/blobs/11"
expect_fail "draft asset without digest but different content fails" "with different content" publish
if ! called "release upload" && ! called "delete-asset" && ! edited; then
  record ok "mismatched download changes nothing"
else
  record bad "mismatched download mutated the release"
fi
scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":false,\"assets\":[$(asset 11 a.txt starter null),$(asset 12 b.txt uploaded "\"$sum_b\"")]}]"
expect_fail "published release with an incomplete asset fails" "holds an incomplete" publish
if ! called "delete-asset" && ! called "release upload"; then
  record ok "incomplete published asset changes nothing"
else
  record bad "incomplete published asset mutated the release"
fi
scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":false,\"assets\":[$(asset 11 a.txt uploaded '"sha256:deadbeef"'),$(asset 12 b.txt uploaded "\"$sum_b\"")]}]"
expect_fail "published release with different content fails" "with different content" publish
if ! called "release upload" && ! called "delete-asset" && ! edited && ! called --clobber; then
  record ok "different content on a published release changes nothing"
else
  record bad "different content on a published release mutated it"
fi
scenario "[{\"id\":7,\"tag_name\":\"v1.0.0\",\"draft\":false,\"assets\":[$(asset 11 a.txt uploaded "\"$sum_a\""),$(asset 12 b.txt uploaded "\"$sum_b\"")]}]"
touch "$state/two-pages"
expect_ok "release on the second page is found without creating a duplicate" publish
if ! called "release create"; then
  record ok "paginated release lookup needs no creation"
else
  record bad "created a duplicate despite paginated match"
fi
scenario '[]'
touch "$state/ref-moving"
expect_fail "tag that moves mid-run fails before publication" "but this run built" publish
if ! edited; then
  record ok "moved tag blocks publication"
else
  record bad "published after the tag moved"
fi

fresh_state
if grep -qF -- "--clobber" "$work/all-calls.log"; then
  record bad "a publish scenario passed --clobber"
else
  record ok "no publish scenario ever passes --clobber"
fi

packer="$here/archive-release.py"
repack="$work/repack"
mkdir -p "$repack/src"
printf '%s\n' "sloplint binary" >"$repack/src/sloplint"
printf '%s\n' "license text" >"$repack/src/LICENSE"
chmod 0755 "$repack/src/sloplint"
chmod 0644 "$repack/src/LICENSE"

pack() {
  local mtime="$1" output="$2"
  python3 "$packer" --mtime "$mtime" "$output" "sloplint=$repack/src/sloplint" "LICENSE=$repack/src/LICENSE"
}

pack 1700000000 "$repack/a.tar.gz"
pack 1700000000 "$repack/a.zip"
touch -d @1800000000 "$repack/src/sloplint" "$repack/src/LICENSE"
pack 1700000000 "$repack/b.tar.gz"
pack 1700000000 "$repack/b.zip"

expect_ok "repacking identical tar.gz inputs yields identical bytes" cmp -s "$repack/a.tar.gz" "$repack/b.tar.gz"
expect_ok "repacking identical zip inputs yields identical bytes" cmp -s "$repack/a.zip" "$repack/b.zip"
expect_ok "tar members carry the fixed mtime, root owner, and 0644/0755 mode" python3 -c '
import sys, tarfile
with tarfile.open(sys.argv[1], "r:gz") as tf:
    members = tf.getmembers()
    assert len(members) == 2, members
    for m in members:
        assert m.mtime == 1700000000, (m.name, m.mtime)
        assert m.uid == 0 and m.gid == 0, (m.name, m.uid, m.gid)
        assert m.uname == "" and m.gname == "", (m.name, m.uname, m.gname)
        expected = 0o755 if m.name == "sloplint" else 0o644
        assert m.mode == expected, (m.name, oct(m.mode))
' "$repack/a.tar.gz"
expect_ok "gzip header records no name and no time" python3 -c '
import sys
with open(sys.argv[1], "rb") as f:
    header = f.read(10)
assert len(header) == 10, header
assert header[3] == 0, header
assert header[4:8] == b"\0\0\0\0", header
' "$repack/a.tar.gz"
expect_ok "zip members carry the fixed timestamp and sorted names" python3 -c '
import sys, time, zipfile
expected = time.gmtime(1700000000)[:6]
with zipfile.ZipFile(sys.argv[1]) as zf:
    infos = zf.infolist()
    assert [info.filename for info in infos] == ["LICENSE", "sloplint"]
    for info in infos:
        assert info.date_time == expected, (info.filename, info.date_time)
' "$repack/a.zip"
pack 4354819199 "$repack/latest.zip"
expect_ok "zip rounds the last second of 2107 down to its final two-second tick" python3 -c '
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as zf:
    for name in ("LICENSE", "sloplint"):
        timestamp = zf.getinfo(name).date_time
        if timestamp != (2107, 12, 31, 23, 59, 58):
            raise SystemExit(f"{name}: unexpected timestamp {timestamp}")
' "$repack/latest.zip"
expect_fail "zip rejects the first second of 2108" "archive-release: --mtime must be before 2108-01-01" \
  pack 4354819200 "$repack/a.zip"
expect_ok "rejected zip timestamp preserves the existing archive" cmp -s "$repack/a.zip" "$repack/b.zip"
expect_fail "unsupported archive suffix is rejected" "unsupported archive" python3 "$packer" --mtime 1 "$repack/c.rar" "sloplint=$repack/src/sloplint"
expect_fail "member without a path is rejected" "must be NAME=PATH" python3 "$packer" --mtime 1 "$repack/d.tar.gz" "sloplint"
expect_fail "missing member file is rejected" "missing member file" python3 "$packer" --mtime 1 "$repack/e.tar.gz" "sloplint=$repack/src/none"

for suffix in tar.gz zip; do
  member="$repack/member.$suffix"
  ln -s "$member" "$repack/link.$suffix"
  : >"$member"
  ln "$member" "$repack/hardlink.$suffix"
  for output in "$member" "$repack/link.$suffix" "$repack/hardlink.$suffix"; do
    cp "$repack/src/LICENSE" "$member"
    expect_fail "rejects an output alias of a member: ${output##*/}" "output aliases member" \
      python3 "$packer" --mtime 1700000000 "$output" "sloplint=$repack/src/sloplint" "LICENSE=$member"
    expect_ok "preserves member bytes after rejecting ${output##*/}" cmp -s "$member" "$repack/src/LICENSE"
  done
  printf '%s\n' stale >"$repack/a.$suffix"
  expect_ok "can overwrite an unrelated $suffix archive" pack 1700000000 "$repack/a.$suffix"
  expect_ok "replaces stale $suffix bytes" cmp -s "$repack/a.$suffix" "$repack/b.$suffix"
done
