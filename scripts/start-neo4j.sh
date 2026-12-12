#!/bin/sh
# Run the local Homebrew Neo4j in the foreground. Press Ctrl-C to stop it.
set -eu

neo4j=/opt/homebrew/opt/neo4j/bin/neo4j

if [ ! -x "$neo4j" ]; then
    echo "Neo4j not found at $neo4j. Install it with: brew install neo4j" >&2
    exit 1
fi

if "$neo4j" status >/dev/null 2>&1; then
    echo "Neo4j is already running: http://localhost:7474"
    exit 0
fi

exec "$neo4j" console
