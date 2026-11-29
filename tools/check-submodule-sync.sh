#!/usr/bin/env bash
# tools/check-submodule-sync.sh — CI Submodule Drift Guard (spec §7 Risk #5).
#
# Prevents `openpencil/vendor/jian` from drifting into orphaned consumer-only
# commits or silent uncommitted edits that never flow back to `ZSeven-W/jian`.
#
# Checks:
#   1. `.gitmodules` declares `vendor/jian` and `vendor/jian` is initialized.
#   2. The gitlink commit recorded by `openpencil` resolves to a real commit
#      object in `vendor/jian` AND (when a sibling `../jian` checkout exists)
#      also exists as a valid commit in `../jian`.
#   3. In CI / `--strict` mode (or when no sibling `../jian` exists),
#      `vendor/jian` MUST have a 100% clean working tree.
#   4. In local development when sibling `../jian` exists:
#      - If `vendor/jian` is dirty while `../jian` is clean -> FAIL (consumer-only edit).
#      - If both have mirrored uncommitted changes -> verify byte-for-byte
#        parity (excluding `.git`, `target`, `.DS_Store`, `node_modules`).
#
# Usage:
#   bash tools/check-submodule-sync.sh [--strict] [--repo <openpencil-dir>] [--upstream <jian-dir>]
#
# Exit semantics:
#   0  Submodule pointer & working tree are valid and in sync.
#   1  Submodule drift, missing declaration, orphaned commit, or dirty vendor tree.

set -euo pipefail

STRICT=0
if [ "${CI:-}" = "true" ] || [ "${CI:-}" = "1" ]; then
  STRICT=1
fi

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
UPSTREAM_JIAN=""

while [ $# -gt 0 ]; do
  case "$1" in
    --strict)
      STRICT=1
      shift
      ;;
    --repo)
      REPO_ROOT="$(cd "$2" && pwd)"
      shift 2
      ;;
    --upstream)
      UPSTREAM_JIAN="$(cd "$2" && pwd)"
      shift 2
      ;;
    *)
      printf 'Usage: %s [--strict] [--repo <openpencil-dir>] [--upstream <jian-dir>]\n' "$0" >&2
      exit 2
      ;;
  esac
done

if [ -z "${UPSTREAM_JIAN}" ] && [ -d "${REPO_ROOT}/../jian/.git" ]; then
  UPSTREAM_JIAN="$(cd "${REPO_ROOT}/../jian" && pwd)"
fi

SUBMOD_REL="vendor/jian"
SUBMOD_DIR="${REPO_ROOT}/${SUBMOD_REL}"

fail() {
  printf 'FAIL [check-submodule-sync]: %s\n' "$1" >&2
  exit 1
}

# 1. Verify .gitmodules declares vendor/jian and submodule is initialized.
if [ ! -f "${REPO_ROOT}/.gitmodules" ]; then
  fail "missing ${REPO_ROOT}/.gitmodules"
fi
if ! git -C "${REPO_ROOT}" config --file .gitmodules --get "submodule.${SUBMOD_REL}.path" >/dev/null 2>&1; then
  fail ".gitmodules does not declare submodule '${SUBMOD_REL}'"
fi
if [ ! -e "${SUBMOD_DIR}/.git" ]; then
  fail "${SUBMOD_REL} is not initialized (missing ${SUBMOD_DIR}/.git); run 'git submodule update --init ${SUBMOD_REL}'"
fi

# 2. Verify pinned commit SHA is valid in vendor/jian and matches gitlink.
submod_head="$(git -C "${SUBMOD_DIR}" rev-parse --verify HEAD 2>/dev/null || true)"
if ! printf '%s\n' "${submod_head}" | grep -Eq '^[0-9a-f]{40}$'; then
  fail "${SUBMOD_REL} HEAD is not a valid 40-char commit SHA (got '${submod_head}')"
fi

gitlink_sha="$(git -C "${REPO_ROOT}" ls-tree HEAD "${SUBMOD_REL}" | awk '$2 == "commit" { print $3 }')"
if [ -z "${gitlink_sha}" ]; then
  if [ "${STRICT}" -eq 1 ]; then
    fail "${SUBMOD_REL} is not recorded as a 160000 commit gitlink in HEAD"
  fi
elif [ "${gitlink_sha}" != "${submod_head}" ]; then
  if [ "${STRICT}" -eq 1 ]; then
    fail "${SUBMOD_REL} HEAD (${submod_head}) differs from committed gitlink (${gitlink_sha})"
  fi
fi

if [ "$(git -C "${SUBMOD_DIR}" cat-file -t "${submod_head}" 2>/dev/null || true)" != "commit" ]; then
  fail "${SUBMOD_REL} HEAD ${submod_head} is not a valid commit object"
fi

# 3. Verify pinned commit exists in sibling upstream jian repository when present.
if [ -n "${UPSTREAM_JIAN}" ]; then
  if ! git -C "${UPSTREAM_JIAN}" cat-file -e "${submod_head}^{commit}" 2>/dev/null; then
    fail "${SUBMOD_REL} HEAD ${submod_head} does not exist in upstream ${UPSTREAM_JIAN} (orphaned consumer-only submodule commit)"
  fi
  upstream_head="$(git -C "${UPSTREAM_JIAN}" rev-parse --verify HEAD 2>/dev/null || true)"
  if [ "${STRICT}" -eq 1 ] && [ "${submod_head}" != "${upstream_head}" ]; then
    fail "${SUBMOD_REL} HEAD (${submod_head}) lags/diverges from upstream jian HEAD (${upstream_head})"
  fi
fi

# 4. Verify working-tree cleanliness / byte-for-byte mirror parity.
submod_dirty="$(git -C "${SUBMOD_DIR}" status --porcelain)"
if [ -n "${submod_dirty}" ]; then
  if [ "${STRICT}" -eq 1 ]; then
    fail "${SUBMOD_REL} has uncommitted working-tree changes in strict/CI mode:\n${submod_dirty}"
  fi
  if [ -z "${UPSTREAM_JIAN}" ]; then
    fail "${SUBMOD_REL} has uncommitted working-tree changes and no sibling ../jian checkout to verify mirror parity"
  fi
  upstream_dirty="$(git -C "${UPSTREAM_JIAN}" status --porcelain)"
  if [ -z "${upstream_dirty}" ]; then
    fail "${SUBMOD_REL} has consumer-only uncommitted edits while ${UPSTREAM_JIAN} is clean; edit jian upstream and mirror into ${SUBMOD_REL}"
  fi
  if ! diff -rq -x .git -x target -x .DS_Store -x node_modules "${UPSTREAM_JIAN}" "${SUBMOD_DIR}" >/dev/null 2>&1; then
    diff_preview="$(diff -rq -x .git -x target -x .DS_Store -x node_modules "${UPSTREAM_JIAN}" "${SUBMOD_DIR}" | head -n 15 || true)"
    fail "${SUBMOD_REL} working tree drifted from ${UPSTREAM_JIAN}:\n${diff_preview}"
  fi
  printf 'PASS [check-submodule-sync]: %s pinned to valid commit %s (mirrored worktree matches %s byte-for-byte)\n' \
    "${SUBMOD_REL}" "${submod_head:0:12}" "${UPSTREAM_JIAN}"
  exit 0
fi

# Even when vendor/jian is clean, warn/fail if upstream jian has unmirrored dirty edits in strict mode.
if [ -n "${UPSTREAM_JIAN}" ]; then
  upstream_dirty="$(git -C "${UPSTREAM_JIAN}" status --porcelain)"
  if [ -n "${upstream_dirty}" ]; then
    fail "upstream ${UPSTREAM_JIAN} has uncommitted edits not yet mirrored into ${SUBMOD_REL}"
  fi
fi

printf 'PASS [check-submodule-sync]: %s is clean and pinned to valid commit %s\n' \
  "${SUBMOD_REL}" "${submod_head:0:12}"
