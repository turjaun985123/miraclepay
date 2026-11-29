#!/bin/sh
# MiraclePay installer (Challenge Wave 8).
#
# Downloads the latest GitHub release tarball for this machine's
# architecture, installs the server binaries to /opt/miraclepay,
# writes a systemd unit, and prints the next steps.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/turjaun985123/miraclepay/main/scripts/install.sh | sh
#   sh install.sh                      # same, from a checkout
#   MIRACLEPAY_VERSION=v0.0.4 sh install.sh   # pin a version
#
# POSIX sh. Requires: curl or wget, tar, and (for the systemd
# unit) a systemd host. PostgreSQL is NOT installed by this
# script — see the next-steps output.
set -eu

REPO="turjaun985123/miraclepay"
INSTALL_DIR="/opt/miraclepay"
SERVICE_USER="miraclepay"

# --- architecture -------------------------------------------------
# Release assets are named per target architecture:
#   miraclepay-<version>-linux-x86_64.tar.gz
#   miraclepay-<version>-linux-arm64.tar.gz   (aarch64)
case "$(uname -m)" in
  x86_64 | amd64) ARCH="x86_64" ;;
  aarch64 | arm64) ARCH="arm64" ;;
  *)
    echo "install.sh: unsupported architecture '$(uname -m)'" >&2
    echo "Prebuilt binaries exist for x86_64 and aarch64/arm64;" >&2
    echo "on other architectures build from source (docs/deployment/bare-metal.md)." >&2
    exit 1
    ;;
esac

# --- download helper ----------------------------------------------
download() {
  # download <url> <dest>
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then
    wget -q "$1" -O "$2"
  else
    echo "install.sh: need curl or wget to download the release" >&2
    exit 1
  fi
}

# --- resolve the version ------------------------------------------
VERSION="${MIRACLEPAY_VERSION:-}"
if [ -z "$VERSION" ]; then
  # Ask the GitHub API for the latest release tag.
  API_JSON="$(mktemp)"
  download "https://api.github.com/repos/$REPO/releases/latest" "$API_JSON"
  VERSION="$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$API_JSON" | head -n 1)"
  rm -f "$API_JSON"
  if [ -z "$VERSION" ]; then
    echo "install.sh: could not determine the latest release version" >&2
    echo "Pin one explicitly: MIRACLEPAY_VERSION=v0.0.4 sh install.sh" >&2
    exit 1
  fi
fi

ASSET="miraclepay-$VERSION-linux-$ARCH.tar.gz"
URL="https://github.com/$REPO/releases/download/$VERSION/$ASSET"

# --- privileges -----------------------------------------------------
# Installing to /opt and writing a systemd unit needs root; use
# sudo when we are not already root.
SUDO=""
if [ "$(id -u)" -ne 0 ]; then
  if command -v sudo >/dev/null 2>&1; then
    SUDO="sudo"
  else
    echo "install.sh: run as root or install sudo (needs to write $INSTALL_DIR)" >&2
    exit 1
  fi
fi

# --- download + unpack ----------------------------------------------
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT INT TERM
echo "Downloading $ASSET ($VERSION, $ARCH)..."
download "$URL" "$TMP_DIR/$ASSET"
tar -xzf "$TMP_DIR/$ASSET" -C "$TMP_DIR"

# The tarball carries the two server binaries at its root.
for BIN in miraclepay-api miraclepay-worker; do
  if [ ! -f "$TMP_DIR/$BIN" ]; then
    echo "install.sh: release tarball did not contain $BIN" >&2
    exit 1
  fi
done

# --- install ----------------------------------------------------------
$SUDO mkdir -p "$INSTALL_DIR"
$SUDO install -m 0755 "$TMP_DIR/miraclepay-api" "$INSTALL_DIR/miraclepay-api"
$SUDO install -m 0755 "$TMP_DIR/miraclepay-worker" "$INSTALL_DIR/miraclepay-worker"
echo "Installed binaries to $INSTALL_DIR"

# A dedicated unprivileged user for the service, if it is missing.
if ! id "$SERVICE_USER" >/dev/null 2>&1; then
  $SUDO useradd --system --home-dir "$INSTALL_DIR" --shell /usr/sbin/nologin "$SERVICE_USER" \
    || $SUDO useradd --system --home-dir "$INSTALL_DIR" --shell /bin/false "$SERVICE_USER"
fi
$SUDO chown -R "$SERVICE_USER" "$INSTALL_DIR" 2>/dev/null || true
# Binaries stay root-owned + world-executable after chown of the dir
# contents; re-assert ownership of just the binaries to root.
$SUDO chown root:root "$INSTALL_DIR/miraclepay-api" "$INSTALL_DIR/miraclepay-worker" || true

# Environment file the unit reads; never overwrite an existing one.
ENV_FILE="$INSTALL_DIR/miraclepay.env"
if [ ! -f "$ENV_FILE" ]; then
  $SUDO sh -c "cat > '$ENV_FILE'" <<'EOF'
# MiraclePay environment — edit before first start.
# Generate a real secret: openssl rand -hex 32
JWT_SECRET=<redacted>
# Postgres connection (the API runs migrations on boot):
DATABASE_URL=postgres://miraclepay:CHANGE_ME@localhost:5432/miraclepay
# First-boot admin seed (only used against an empty store):
ADMIN_EMAIL=admin@example.com
ADMIN_PASSWORD=<redacted>
PORT=8080
EOF
  $SUDO chmod 0600 "$ENV_FILE"
  echo "Wrote $ENV_FILE — EDIT IT before starting (secrets are placeholders)."
fi

# --- systemd unit -----------------------------------------------------
if command -v systemctl >/dev/null 2>&1; then
  UNIT=/etc/systemd/system/miraclepay.service
  $SUDO sh -c "cat > '$UNIT'" <<'EOF'
[Unit]
Description=MiraclePay API server
After=network.target postgresql.service
Wants=postgresql.service

[Service]
Type=simple
User=miraclepay
WorkingDirectory=/opt/miraclepay
EnvironmentFile=/opt/miraclepay/miraclepay.env
ExecStart=/opt/miraclepay/miraclepay-api
Restart=on-failure
RestartSec=3

[Install]
WantedBy=multi-user.target
EOF
  $SUDO systemctl daemon-reload || true
  echo "Wrote systemd unit $UNIT (worker: run miraclepay-worker the same way if you need webhook delivery/settlements — see docs/deployment/bare-metal.md)."
else
  echo "systemctl not found — skipping the systemd unit; run $INSTALL_DIR/miraclepay-api directly."
fi

# --- next steps ---------------------------------------------------------
cat <<EOF

MiraclePay $VERSION installed.

Next steps:
  1. Install PostgreSQL 16 and create the database/user named in
     $ENV_FILE (docs/deployment/bare-metal.md has the SQL).
  2. Edit $ENV_FILE: set a real JWT_SECRET, DATABASE_URL password,
     and the first admin's email/password.
  3. Start the API:    sudo systemctl enable --now miraclepay
     Check it:         curl http://localhost:8080/health
  4. Start the worker alongside it for webhook delivery and
     scheduled jobs (same env file, binary: $INSTALL_DIR/miraclepay-worker).
  5. Open the server in a browser, register, and follow
     docs/getting-started.md (gateway, Android pairing, first payment).
EOF
