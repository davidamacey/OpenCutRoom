#!/bin/sh
set -e
# Load the bundled browser's AppArmor profile now, so captions render without a restart.
profile=/etc/apparmor.d/opencutroom-chrome-headless-shell
if [ "$1" = configure ] && [ -d /sys/kernel/security/apparmor ] && command -v apparmor_parser > /dev/null 2>&1; then
    apparmor_parser --replace --write-cache --skip-read-cache "$profile" \
        || echo "OpenCutRoom could not load $profile. Restart the computer before rendering captions." >&2
fi
exit 0
