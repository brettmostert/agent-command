#!/usr/bin/env bash
# Checks that an acmd binary has the web UI's page in it. A build without the
# page works, and serves a note that says so, so a release must not be one.
# The files are embedded as they are, so this reads another platform's binary too.
#   check-web.sh <acmd>
set -euo pipefail

[[ $# -eq 1 ]] || { sed -n '5p' "$0" >&2; exit 2; }
for part in 'src="/assets/index-' '"short_name": "acmd"'; do
	LC_ALL=C grep -aqF "$part" "$1" || {
		echo "check-web: $1 was built without its web UI: run make web first" >&2
		exit 1
	}
done
