# Publish the pushed commit, never the developer's checkout or local binary.
set -eu
sha=$1
eligible() {
    [ "$(git config --bool alpha.linuxPrerelease)" = true ] &&
    [ "$(git symbolic-ref -q HEAD)" = refs/heads/master ] &&
    [ "$(git rev-parse HEAD)" = "$sha" ]
}
eligible || exit 0
remote=$(gh api --hostname github.com repos/alpha-code/alpha-code/git/ref/heads/master --jq .object.sha)
[ "$remote" = "$sha" ] || { echo 'Snapshot skipped: commit is not the pushed master tip.' >&2; exit 0; }
eligible || exit 0
notes=${2-}
set -- gh workflow run selfdev-snapshot.yml --repo alpha-code/alpha-code --ref master -f "sha=$sha"
if [ -n "$notes" ]; then set -- "$@" -f "release_notes=$notes"; fi
# Use the monitor embedded in the running binary, not a local working-tree script.
if [ -n "${ALPHA_EMBEDDED_RELEASE_MONITOR:-}" ]; then
    exec python3 -c "$ALPHA_EMBEDDED_RELEASE_MONITOR" "$sha" "$@"
fi
exec "$@"
