#!/usr/bin/env bash
set -euo pipefail

version=$(sed -nE 's/^version = "([0-9]+\.[0-9]+\.[0-9]+)"$/\1/p' Cargo.toml)
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$stage/Pulso" dist
install -m755 target/release/pulso "$stage/Pulso/pulso"
install -m755 Instalar-linux.sh "$stage/Pulso/Instalar-linux.sh"
install -m644 README-Linux.md "$stage/Pulso/README-Linux.md"
tar -czf "dist/Pulso-$version-Linux-x86_64.tar.gz" -C "$stage" Pulso
