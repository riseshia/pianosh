#!/bin/sh
# After an edit: format the Rust file.
f=$(jq -r '.tool_response.filePath // .tool_input.file_path // empty')
case $f in *.rs) rustfmt --edition 2024 --config-path "$CLAUDE_PROJECT_DIR/rustfmt.toml" "$f" ;; esac
