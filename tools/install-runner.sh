#!/bin/bash
# Builds epd-runner on this computer and installs it on a Raspberry Pi.
#
# Run this yourself, as it needs your own login and sudo on the Raspberry Pi.
# The tuning agent should have neither.
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "Usage: $0 USER@HOST   (for example pi@raspberrypi.local)" >&2
    exit 1
fi
login=$1
host=${login#*@}
key=$HOME/.ssh/epd-agent
cd "$(dirname "$0")/.."

case $(ssh "$login" uname -m) in
aarch64) target=aarch64-unknown-linux-musl ;;
armv7l) target=armv7-unknown-linux-musleabihf ;;
*)
    echo "Only Raspberry Pi 2 and newer are supported" >&2
    exit 1
    ;;
esac

# Static binaries, linked by Rust itself. No cross compiler needed.
rustup target add "$target"
linker=CARGO_TARGET_$(echo "$target" | tr 'a-z-' 'A-Z_')_LINKER
env "$linker=rust-lld" cargo build --release -p epd-runner --target "$target"

if [ ! -e "$key" ]; then
    ssh-keygen -q -t ed25519 -N '' -C epd-agent -f "$key"
fi

files=$(mktemp -d)
trap 'rm -rf "$files"' EXIT
cp tools/epd-runner/pi/* "target/$target/release/epd-runner" "$files/"
cp "$key.pub" "$files/agent-key.pub"

remote=$(ssh "$login" mktemp -d)
scp -q "$files"/* "$login:$remote/"
ssh -t "$login" "sudo bash '$remote/setup.sh'; result=\$?; rm -rf '$remote'; exit \$result"

if [ ! -e tuning/panel-test.toml ]; then
    sed -e "s|@KEY@|$key|" -e "s|@HOST@|$host|" tuning/panel-test.example.toml >tuning/panel-test.toml
fi
echo "Next: cargo run -p panel-test -- photo"
