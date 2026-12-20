#!/bin/sh
# Dump every database of the local Homebrew Neo4j into a timestamped folder
# under assets/neo4j-graph-backup. Neo4j must be stopped: dumps are offline.
# Restore one with: neo4j-admin database load --from-path=<folder> <database> --overwrite-destination
set -eu
umask 077 # dumps hold the private library

bin=/opt/homebrew/opt/neo4j/bin
script_path=$0
while [ -L "$script_path" ]; do
    script_dir=$(CDPATH= cd -P "$(dirname "$script_path")" && pwd)
    link=$(readlink "$script_path")
    case $link in
        /*) script_path=$link ;;
        *) script_path=$script_dir/$link ;;
    esac
done
root=$(CDPATH= cd -P "$(dirname "$script_path")/.." && pwd)
dest="$root/assets/neo4j-graph-backup/$(date +%Y%m%d-%H%M%S)"

if [ ! -x "$bin/neo4j-admin" ]; then
    echo "Neo4j not found at $bin. Install it with: brew install neo4j" >&2
    exit 1
fi

if "$bin/neo4j" status >/dev/null 2>&1; then
    echo "Neo4j is running. Stop it first (Ctrl-C in start-neo4j.sh, or: neo4j stop)." >&2
    exit 1
fi

mkdir -p "$dest"
"$bin/neo4j-admin" database dump '*' --to-path="$dest"
echo "Backup written to $dest"
ls -lh "$dest"
