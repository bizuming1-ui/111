#!/usr/bin/env bash
# rebuild every native stage by hand (same flags the notebook uses)
set -e
gcc -O3 -march=native -ffp-contract=off -shared -fPIC -o libterrain.so terrain.c -lm
g++ -O3 -march=native -std=c++17 -shared -fPIC -o librelief.so relief.cpp
rustc -C opt-level=3 -C target-cpu=native -C codegen-units=1 --edition 2021 -o decor_bin decor.rs
tsc --target ES2019 --outDir . photo.ts
echo built
