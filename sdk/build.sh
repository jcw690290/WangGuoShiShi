#!/bin/sh
set -eu
cd "$(dirname "$0")"
sh build-rust.sh
mkdir -p dist
clang-19 --target=wasm32-unknown-unknown -mcpu=mvp -ffreestanding -nostdlib -Oz -Ic \
  -Wl,--no-entry,--export-memory,--max-memory=4194304,--strip-all \
  counter-c/counter.c -o dist/counter-c.wasm
python3 pack.py counter.json dist/counter-c.wasm dist/counter-c.wgss-plugin
python3 pack.py counter.json target/wasm32v1-none/release/counter_rust.wasm dist/counter-rust.wgss-plugin
python3 pack.py observer.json target/wasm32v1-none/release/observer.wasm dist/observer.wgss-plugin
python3 pack.py observer-standalone.json target/wasm32v1-none/release/observer.wasm dist/observer-standalone.wgss-plugin
python3 pack.py stock-a.json target/wasm32v1-none/release/counter_rust.wasm dist/stock-a.wgss-plugin
python3 pack.py stock-b.json dist/counter-c.wasm dist/stock-b.wgss-plugin
python3 pack.py consumer.json target/wasm32v1-none/release/consumer.wasm dist/consumer.wgss-plugin
for id in production warehouse a b c; do
  case "$id" in
    a|b|c) guest=buyer ;;
    *) guest=$id ;;
  esac
  python3 pack.py "world/$id.json" "target/wasm32v1-none/release/examples/$guest.wasm" "dist/world-$id.wgss-plugin"
done
python3 scale/build.py
python3 pack.py world/production-v2.json target/wasm32v1-none/release/examples/production_v2.wasm dist/production-v2.wgss-plugin
python3 scale/regions.py
