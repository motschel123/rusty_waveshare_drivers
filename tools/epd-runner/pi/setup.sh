#!/bin/bash
# Sets up epd-runner on the Raspberry Pi. Started by tools/install-runner.sh as
# root, in a folder with the runner and its files. Can be run again to update.
set -euo pipefail
cd "$(dirname "$0")"

agent=epd-agent
home=/var/lib/epd-runner

apt-get install -y v4l-utils fswebcam nftables
raspi-config nonint do_spi 0

# A user without a password or sudo. It owns nothing but the state folder, so
# it can't change its own SSH restrictions.
if ! id "$agent" >/dev/null 2>&1; then
    useradd --system --home-dir "$home" --no-create-home --shell /bin/sh "$agent"
fi
usermod --password '*' --groups spi,gpio,video "$agent"
install -d -o root -g root -m 755 "$home" "$home/.ssh"
install -d -o "$agent" -g "$agent" -m 700 "$home/state"

# Every connection with this key starts the runner, whatever the client asks for.
printf 'restrict,command="/usr/local/bin/epd-runner" %s\n' "$(cat agent-key.pub)" >authorized_keys
install -o root -g root -m 644 authorized_keys "$home/.ssh/authorized_keys"

install -o root -g root -m 755 epd-runner /usr/local/bin/epd-runner
if [ ! -e /etc/epd-runner.toml ]; then
    install -o root -g root -m 644 epd-runner.toml /etc/epd-runner.toml
fi

install -o root -g root -m 644 firewall.nft /etc/epd-runner.nft
install -o root -g root -m 644 epd-runner-firewall.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable epd-runner-firewall.service
systemctl restart epd-runner-firewall.service

echo
if [ ! -e /dev/spidev0.0 ]; then
    echo "SPI is not available yet. Restart the Raspberry Pi with: sudo reboot"
fi
if [ ! -e /dev/video0 ]; then
    echo "No camera found at /dev/video0. Connect it, or change /etc/epd-runner.toml"
fi
echo "epd-runner is installed."
