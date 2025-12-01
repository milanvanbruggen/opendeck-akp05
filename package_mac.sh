#!/bin/bash
set -e

PLUGIN_ID="com.github.milanvanbruggen.opendeck-akp05.sdPlugin"
BUILD_DIR="build"
TARGET_DIR="$BUILD_DIR/$PLUGIN_ID"

# Clean previous build
rm -rf "$BUILD_DIR"
mkdir -p "$TARGET_DIR"

# Copy assets and manifest
cp -r assets "$TARGET_DIR/"
cp manifest.json "$TARGET_DIR/"

# Copy binary (renaming to match manifest)
# Assuming the binary was built with `cargo +nightly build` (debug)
# If release was used, change to target/release/opendeck-akp05
cp target/debug/opendeck-akp05 "$TARGET_DIR/opendeck-akp05-mac"

# Zip it up
cd "$BUILD_DIR"
zip -r "../opendeck-akp05.opendeck" "$PLUGIN_ID"

echo "Package created at opendeck-akp05.opendeck"
