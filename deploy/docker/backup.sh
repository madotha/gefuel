#!/bin/sh
# Nightly database dump with rotation: keeps 30 daily and 12 monthly dumps.
# Runs inside the `backup` service (the PostgreSQL image; pg_dump is already there).
# Settings come from the environment; PGHOST, PGUSER, PGPASSWORD and PGDATABASE are read by pg_dump itself.
#   BACKUP_DIR            where the dumps go (default /backups)
#   BACKUP_HOUR           hour of the day (UTC, 0-23) for the nightly dump (default 3)
#   BACKUP_KEEP_DAILY     default 30
#   BACKUP_KEEP_MONTHLY   default 12
#   BACKUP_ONCE=1         dump once and exit (for manual runs and tests)
set -eu

dir="${BACKUP_DIR:-/backups}"
hour="${BACKUP_HOUR:-3}"
keep_daily="${BACKUP_KEEP_DAILY:-30}"
keep_monthly="${BACKUP_KEEP_MONTHLY:-12}"
umask 077
mkdir -p "$dir/daily" "$dir/monthly"

dump() {
  day="$(date -u +%Y-%m-%d)"
  target="$dir/daily/gefuel-$day.dump"
  # Custom format (compressed, restorable with pg_restore). Written under a temporary
  # name first, so an interrupted dump never looks like a good one.
  pg_dump --format=custom --no-owner --file="$target.tmp"
  mv "$target.tmp" "$target"
  # The first dump of a month is also kept as the monthly one.
  month="$(date -u +%Y-%m)"
  [ -e "$dir/monthly/gefuel-$month.dump" ] || cp "$target" "$dir/monthly/gefuel-$month.dump"
  prune "$dir/daily" "$keep_daily"
  prune "$dir/monthly" "$keep_monthly"
  echo "backup: wrote $target"
}

# prune <directory> <how many to keep>: deletes the oldest dumps (names sort by date).
prune() {
  ls -1 "$1"/gefuel-*.dump 2>/dev/null | sort -r | tail -n +"$(($2 + 1))" | while IFS= read -r old; do
    rm -f -- "$old"
  done
}

if [ "${BACKUP_ONCE:-}" = 1 ]; then
  dump
  exit 0
fi

while true; do
  now="$(date -u +%s)"
  today="$(date -u +%Y-%m-%d)"
  # Seconds until the next BACKUP_HOUR:00 UTC (busybox date: use an explicit format).
  next="$(date -u -d "$today $(printf '%02d' "$hour"):00:00" +%s)"
  [ "$next" -gt "$now" ] || next=$((next + 86400))
  sleep "$((next - now))"
  dump || echo "backup: FAILED" >&2
done
