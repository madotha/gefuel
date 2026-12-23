#!/bin/sh
# The wiki: docs/wiki/ is the source, GitHub's wiki a copy. Plain POSIX tools and git.
#
#   check                  dead links in README.md and docs/wiki/ (part of scripts/repo-check.sh; no
#                          network): relative links, anchors, page names, full addresses into this
#                          repo or its wiki, the help address in the app, pages missing in the sidebar
#   build <empty dir>      the pages as GitHub's wiki wants them (links without .md) and the footer
#   publish <git address>  replaces everything in that wiki repository with the pages; pushes only
#                          when something changed. Run by .github/workflows/wiki.yml
#
# In docs/wiki/ a link to another page is written `Page.md#heading`, so it works in the repo too. A
# link to a file of the repo is its full address on GitHub.
set -eu
cd "$(dirname "$0")/.."

PAGES=docs/wiki
PROJECT=https://github.com/madotha/gefuel
APP_LINKS=frontend/src/lib/about/links.ts

die() { echo "wiki: $*" >&2; exit 1; }

# A Markdown file without its code blocks (also indented or quoted ones).
prose() { awk '/^[ >]*```/ { code = !code; next } !code' "$1"; }

# The anchors GitHub gives the headings of a file: lower case, punctuation gone, spaces to
# hyphens, -1, -2 ... for a heading that is there again.
anchors() {
  prose "$1" | awk '
    /^#+ / {
      sub(/^#+ +/, ""); sub(/ +#* *$/, "")
      while (match($0, /\]\([^)]*\)/)) $0 = substr($0, 1, RSTART - 1) substr($0, RSTART + RLENGTH)
      $0 = tolower($0); gsub(/[^a-z0-9 _-]/, ""); gsub(/ /, "-")
      n = seen[$0]++; print (n ? $0 "-" n : $0)
    }'
}

# Every link target of a file, one per line: [text](target), <a href>, <img src>, srcset.
targets() {
  prose "$1" | sed 's/`[^`]*`//g' | awk '
    {
      line = $0
      while (match(line, /\]\([^) ]*/)) { print substr(line, RSTART + 2, RLENGTH - 2); line = substr(line, RSTART + RLENGTH) }
      line = $0
      while (match(line, /(href|src|srcset)="[^" ]*/)) {
        t = substr(line, RSTART, RLENGTH); sub(/^[a-z]*="/, "", t); print t; line = substr(line, RSTART + RLENGTH)
      }
    }'
}

# problem <file> <target>: says what is wrong with the link, nothing when it is fine.
problem() {
  file="$1"; target="$2"
  path="${target%%#*}"; anchor=""
  case "$target" in *'#'*) anchor="${target#*#}" ;; esac
  case "$target" in
    "$PROJECT/blob/main/"* | "$PROJECT/tree/main/"*)
      path="${path#"$PROJECT"/*/main/}" ;;
    "$PROJECT/wiki" | "$PROJECT/wiki/"*)
      path="${path#"$PROJECT/wiki"}"; path="${path#/}"; path="$PAGES/${path:-Home}.md" ;;
    http://* | https://* | mailto:*) return 0 ;;
    '#'*) path="$file" ;;
    *)
      case "$file" in
        "$PAGES"/*)
          case "$path" in
            */* | *[!A-Za-z0-9-]*.md) echo "not a page of the wiki (use the full address for a file of the repo)"; return 0 ;;
            *.md) ;;
            *) echo "write a page as Page.md"; return 0 ;;
          esac ;;
      esac
      path="$(dirname "$file")/$path" ;;
  esac
  [ -e "$path" ] || { echo "$path does not exist"; return 0; }
  [ -n "$anchor" ] || return 0
  case "$path" in *.md) ;; *) return 0 ;; esac
  anchors "$path" | grep -qxF -e "$anchor" || echo "no heading #$anchor in $path"
}

# Everything that is wrong, one line each. (A function of its own: the sh of macOS cannot read a
# `case` inside "$(...)".)
problems() {
  for f in README.md "$PAGES"/*.md; do
    targets "$f" | sort -u | while IFS= read -r t; do
      why="$(problem "$f" "$t")"
      [ -z "$why" ] || echo "$f: $t: $why"
    done
  done
  for f in "$PAGES"/*.md; do
    page="${f##*/}"
    case "$page" in
      _Sidebar.md) ;;
      _*) echo "$f: this name is taken by the wiki" ;;
      *) grep -qF "]($page)" "$PAGES/_Sidebar.md" || echo "$f: not in _Sidebar.md" ;;
    esac
  done
  # shellcheck disable=SC2016 # the template string of the app
  sed -n 's|.*`${PROJECT}\(/wiki/[^`]*\)`.*|\1|p' "$APP_LINKS" | while IFS= read -r t; do
    why="$(problem "$APP_LINKS" "$PROJECT$t")"
    [ -z "$why" ] || echo "$APP_LINKS: $t: $why"
  done
}

cmd_check() {
  [ -f "$PAGES/Home.md" ] && [ -f "$PAGES/_Sidebar.md" ] || die "$PAGES needs Home.md and _Sidebar.md"
  bad="$(problems)"
  [ -z "$bad" ] || { printf 'wiki: dead links:\n%s\n' "$bad" | sed '2,$s/^/    /' >&2; exit 1; }
}

cmd_build() {
  out="$1"
  mkdir -p "$out"
  for f in "$PAGES"/*.md; do
    # Page.md and Page.md#heading become Page and Page#heading; addresses with a scheme stay.
    sed -E 's/\]\(([A-Za-z0-9-]+)\.md(#[^)]*)?\)/](\1\2)/g' "$f" > "$out/${f##*/}"
  done
  cat > "$out/_Footer.md" <<EOF
These pages are a copy and are replaced with every release. Please do not edit them here: they are kept in
[docs/wiki]($PROJECT/tree/main/$PAGES) of the repository.
EOF
}

cmd_publish() {
  address="$1"
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  GIT_TERMINAL_PROMPT=0 git clone --quiet --depth 1 "$address" "$work/wiki" ||
    die "the wiki cannot be read. If it has no page yet: open the tab \"Wiki\" of the repository in the browser, save a first page (its text does not matter, it is replaced), then run this again."
  git -C "$work/wiki" rm -r --quiet --ignore-unmatch .
  cmd_build "$work/wiki"
  git -C "$work/wiki" add --all
  if git -C "$work/wiki" diff --cached --quiet; then
    echo "wiki: already up to date"
    return 0
  fi
  git -C "$work/wiki" -c user.name="github-actions[bot]" \
    -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
    commit --quiet -m "Pages of $(git describe --tags --always)"
  git -C "$work/wiki" push --quiet origin HEAD
  echo "wiki: published"
}

case "${1:-}" in
  check) cmd_check ;;
  build) [ $# = 2 ] || die "build <empty dir>"; cmd_build "$2" ;;
  publish) [ $# = 2 ] || die "publish <git address>"; cmd_publish "$2" ;;
  *) die "usage: scripts/wiki.sh check | build <empty dir> | publish <git address>" ;;
esac
