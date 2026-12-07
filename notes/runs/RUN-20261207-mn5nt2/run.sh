#!/usr/bin/env bash
# RUN-20261207-mn5nt2: the admin page on the owner's hub under its tailnet name, as the
# owner ran it. The browser steps are a person's (Touch ID, Face ID or a fingerprint); this
# script does the machine's part and prints what to do in each browser.
#
# On the hub machine, with the host's tailscaled on the tailnet and HTTPS on for it:
#   NAME=<machine>.<tailnet>.ts.net DATA=<hub data directory> ./run.sh
set -euo pipefail
: "${NAME:?the hub machine's tailnet name}" "${DATA:?the hub's data directory}"
PORT=${PORT:-7701}

# 1. A certificate for the name (Let's Encrypt, through the tailnet; the name goes into the
#    public Certificate Transparency logs). The owner's config refreshes it daily.
sudo tailscale cert --cert-file "$DATA/admin.crt" --key-file "$DATA/admin.key" "$NAME"
sudo chown saarthi-hub:saarthi-hub "$DATA/admin.crt" "$DATA/admin.key"
sudo chmod 600 "$DATA/admin.key"

# 2. The hub runs with (through the NixOS module's extraArgs), the port open on tailscale0 only:
echo "--admin-listen 0.0.0.0:$PORT --admin-origin https://$NAME:$PORT --admin-cert $DATA/admin.crt --admin-key $DATA/admin.key"

# 3. The page answers with a certificate the system trusts (a GET: before the hub let HEAD
#    through its origin check, curl -I got 403).
curl -s -o /dev/null -w 'GET / -> %{http_code}, verify %{ssl_verify_result}\n' "https://$NAME:$PORT/"

# 4. One enrolment link per device, from a client of the owner's.
for device in mac phone; do
  echo "== $device: open this link, Register a passkey, Sign out, Sign in with a passkey"
  saarthi ctl admin enrol owner
done
echo "== then on the Mac: Sign in with a passkey, 'use a phone', scan the QR code with the phone"
