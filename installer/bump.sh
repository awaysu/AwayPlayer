#!/bin/sh
# Raise the version in Cargo.toml by one:  sh installer/bump.sh
# The third number counts 0-99, then carries: 1.0.99 -> 1.1.0
set -e
cd "$(dirname "$0")/.."
OLD=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1 | tr -d '\r')
NEW=$(echo "$OLD" | awk -F. '{ $3++; if ($3 > 99) { $3 = 0; $2++ } print $1 "." $2 "." $3 }')
sed -i "s/^version = \"$OLD\"/version = \"$NEW\"/" Cargo.toml
echo "$OLD -> $NEW"
