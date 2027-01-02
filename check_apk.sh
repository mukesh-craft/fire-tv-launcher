#!/bin/bash
# Check the packaged manifest so permissions added by dependencies count too.
set -euo pipefail
tools="${ANDROID_HOME:?}/build-tools/34.0.0"
apk=${1:?Specify the APK to check}
permissions=$("$tools/aapt" dump permissions "$apk" | sed -n "s/^uses-permission[^:]*: name='\([^']*\)'.*/\1/p" | LC_ALL=C sort -u)
diff -u - <(echo "$permissions") <<'EXPECTED'
android.permission.ACCESS_NOTIFICATION_POLICY
android.permission.MODIFY_AUDIO_SETTINGS
android.permission.READ_EXTERNAL_STORAGE
EXPECTED
if [[ ${2:-} == release ]]; then
    manifest=$("$tools/aapt" dump badging "$apk")
    if grep -q '^application-debuggable' <<< "$manifest"; then
        echo 'Release APK must not be debuggable' >&2
        exit 1
    fi
fi
