#!/usr/bin/env bash
# Деплой admin-v2: build + копирование в prod-директорию + рестарт.
# Prod-директория: ~/.config/ai-1c-server/admin-v2
# Порт: 9010 (дефолт)
# SQLite БД: общая с prod :9224 (~/.config/ai-1c-server/adminka/data/db.sqlite)

set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROD="${ADMIN_V2_DIR:-$HOME/.config/ai-1c-server/admin-v2}"

echo "== Build admin-v2 =="
cd "$REPO/admin-v2"
cargo build --release

echo "== Копирование в $PROD =="
mkdir -p "$PROD"
cp target/release/ai-1c-admin-v2 "$PROD/"
cp -r migrations "$PROD/"
cp -r admin-ui/dist "$PROD/"
# data/ не копируем — используется общая БД из adminka/data

echo "== Создание systemd сервиса =="
cat > "$HOME/.config/systemd/user/ai-1c-admin-v2.service" <<EOF
[Unit]
Description=AI 1C Admin V2 (OpenCode focus, port 9010)
After=network.target

[Service]
Type=simple
WorkingDirectory=$PROD
ExecStart=$PROD/ai-1c-admin-v2 --data-dir $HOME/.config/ai-1c-server/adminka/data --http-port 9010 --admin-dir $PROD/dist
Restart=on-failure
RestartSec=5
Environment=RUST_LOG=info

[Install]
WantedBy=default.target
EOF

systemctl --user daemon-reload
systemctl --user enable ai-1c-admin-v2.service
systemctl --user restart ai-1c-admin-v2.service

echo "== Проверка =="
sleep 2
if curl -s http://localhost:9010/health | grep -q ok; then
    echo "✓ admin-v2 запущен на :9010"
else
    echo "✗ admin-v2 не отвечает, проверьте логи:"
    journalctl --user -u ai-1c-admin-v2.service -n 20
    exit 1
fi