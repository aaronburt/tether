#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

work=$(mktemp -d)
export TETHER_DATA_DIR="$work/relay"
export TETHER_PUBLIC_URL=ws://127.0.0.1:8080
results=android/app/build/outputs/androidTest-results/connected

target/debug/tether-relay &
relay=$!
listener=
finish() {
    status=$?
    if [ "$status" != 0 ]; then
        cat "$work/desktop.log" || true
        adb logcat -d -t 300 || true
    fi
    kill "$relay" $listener || true
    exit "$status"
}
trap finish EXIT
sleep 1

setup=$(target/debug/tether-relay setup)
code=$(target/debug/tether-test pair "$setup" "$work/pairing.json")
target/debug/tether-test listen "$work/pairing.json" >"$work/desktop.log" &
listener=$!
adb reverse tcp:8080 tcp:8080

(cd android && ./gradlew --console=plain -Ptether.abis=x86_64 \
    "-Pandroid.testInstrumentationRunnerArguments.pairingCode=$code" \
    connectedDebugAndroidTest)

grep -r 'testcase name="rustCoreEncryptsAndDecryptsOnDevice"' "$results"
grep -r 'testcase name="onlyChosenNotificationsReachTheDesktop"' "$results"
if grep -r '<skipped' "$results"; then exit 1; fi

cat "$work/desktop.log"
grep -q 'tether-e2e-chosen' "$work/desktop.log"
grep -q 'tether-e2e-all' "$work/desktop.log"
if grep -q 'tether-e2e-unchosen' "$work/desktop.log"; then exit 1; fi
