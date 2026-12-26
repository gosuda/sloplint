#!/usr/bin/env bash
set -euo pipefail
shopt -s inherit_errexit nullglob

on_exit() {
  local status=$?
  [ "$status" -eq 0 ] || printf '%s\n' "publish: exiting with status $status" >&2
}
trap on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

tag="${RELEASE_TAG:?}"
dir="${RELEASE_DIST_DIR:?}"
repo="${GITHUB_REPOSITORY:?}"
built_sha="${GITHUB_SHA:?}"
die() { printf '%s\n' "publish: $*" >&2; exit 1; }

files=("$dir"/*)
[ "${#files[@]}" -gt 0 ] || die "$dir holds no files"

require_tag_at_sha() {
  local ref type sha
  ref="$(gh api "repos/$repo/git/ref/tags/$tag" --jq '.object.type + " " + .object.sha')"
  type="${ref%% *}"
  sha="${ref##* }"
  if [ "$type" = tag ]; then
    ref="$(gh api "repos/$repo/git/tags/$sha" --jq '.object.type + " " + .object.sha')"
    type="${ref%% *}"
    sha="${ref##* }"
  fi
  [ "$type" = commit ] || die "tag $tag does not resolve to a commit"
  [ "$sha" = "$built_sha" ] || die "tag $tag points at $sha but this run built $built_sha"
}

release=""
load_release() {
  local all matches
  all="$(gh api --paginate --slurp "repos/$repo/releases?per_page=100")"
  matches="$(jq -c --arg tag "$tag" '[.[][] | select(.tag_name == $tag)]' <<<"$all")"
  case "$(jq 'length' <<<"$matches")" in
    0) release="" ;;
    1) release="$(jq -c '.[0]' <<<"$matches")" ;;
    *) die "more than one release uses tag $tag; delete the duplicates by hand" ;;
  esac
}

await_listed_release() {
  local attempt
  for attempt in 1 2 3 4 5 6 7 8 9 10; do
    load_release
    [ -z "$release" ] || return 0
    sleep "$attempt"
  done
  die "release $tag not listed after creating it"
}

reload_release() {
  release="$(gh api "repos/$repo/releases/$(jq -r '.id' <<<"$release")")"
}

require_release_identity() {
  local when="$1" tag_now draft_now
  reload_release
  tag_now="$(jq -r '.tag_name' <<<"$release")"
  [ "$tag_now" = "$tag" ] ||
    die "release $tag was retagged to $tag_now $when; leaving it for review"
  draft_now="$(jq -r '.draft' <<<"$release")"
  [ "$draft_now" = "$is_draft" ] ||
    die "release $tag draft state changed from $is_draft to $draft_now $when; leaving it for review"
}

asset_state=""
classify_asset() {
  local name="$1" file="$2" asset id remote local_digest
  asset="$(jq -c --arg name "$name" '[.assets[] | select(.name == $name)] | .[0] // empty' <<<"$release")"
  if [ -z "$asset" ]; then
    asset_state=missing
    return
  fi
  if [ "$(jq -r '.state' <<<"$asset")" != uploaded ]; then
    asset_state=incomplete
    return
  fi
  local_digest="sha256:$(sha256sum "$file" | cut -d' ' -f1)"
  remote="$(jq -r '.digest // empty' <<<"$asset")"
  if [ -z "$remote" ]; then
    id="$(jq -r '.id' <<<"$asset")"
    remote="sha256:$(gh api -H 'Accept: application/octet-stream' "repos/$repo/releases/assets/$id" | sha256sum | cut -d' ' -f1)"
  fi
  if [ "$remote" = "$local_digest" ]; then
    asset_state=identical
  else
    asset_state=different
  fi
}

require_tag_at_sha
load_release
if [ -z "$release" ]; then
  gh release create "$tag" --draft --verify-tag --title "$tag" --notes ""
  await_listed_release
fi
is_draft="$(jq -r '.draft' <<<"$release")"

names_json="$(for file in "${files[@]}"; do printf '%s\n' "${file##*/}"; done | jq -R . | jq -sc .)"
unexpected="$(jq -r --argjson names "$names_json" '.assets[].name | select(. as $n | $names | index($n) | not)' <<<"$release")"
[ -z "$unexpected" ] || die "release $tag holds assets this run did not build: $(tr '\n' ' ' <<<"$unexpected")"

names=()
states=()
for file in "${files[@]}"; do
  names+=("${file##*/}")
  classify_asset "${file##*/}" "$file"
  [ "$asset_state" != different ] ||
    die "${file##*/} exists on release $tag with different content; delete that asset by hand if this build is the intended one"
  states+=("$asset_state")
done

for ((i = 0; i < ${#files[@]}; i++)); do
  name="${names[i]}"
  case "${states[i]}" in
    identical)
      printf '%s\n' "publish: $name already present and identical"
      ;;
    incomplete)
      [ "$is_draft" = true ] || die "published release $tag holds an incomplete $name"
      gh release delete-asset "$tag" "$name" --yes
      gh release upload "$tag" "${files[i]}"
      ;;
    missing)
      [ "$is_draft" = true ] || die "published release $tag lacks $name; refusing to modify a published release"
      gh release upload "$tag" "${files[i]}"
      ;;
  esac
done

require_tag_at_sha
require_release_identity "during the run"
names_json="$(printf '%s\n' "${names[@]}" | jq -R . | jq -sc .)"
unexpected="$(jq -r --argjson names "$names_json" '.assets[].name | select(. as $n | $names | index($n) | not)' <<<"$release")"
[ -z "$unexpected" ] || die "release $tag holds assets this run did not build after upload: $(tr '\n' ' ' <<<"$unexpected")"
for file in "${files[@]}"; do
  classify_asset "${file##*/}" "$file"
  [ "$asset_state" = identical ] || die "${file##*/} is $asset_state on release $tag after upload"
done

if [ "$is_draft" = true ]; then
  require_release_identity "immediately before publication"
  gh api --method PATCH "repos/$repo/releases/$(jq -r '.id' <<<"$release")" \
    -f tag_name="$tag" -F draft=false --silent
  printf '%s\n' "publish: published $tag"
else
  printf '%s\n' "publish: $tag was already published with identical assets"
fi
