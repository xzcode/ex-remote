#!/usr/bin/env bash
# Actual offline install/launch, not an iPhone or WKWebView remote session test.
set -euo pipefail
test "$RUNNER_ENVIRONMENT" = github-hosted
test "$(uname -s)" = Darwin
app="build/ios-derived/Build/Products/Debug-iphonesimulator/RemoteEX.app"
test -f "$app/RemoteEX"
bundle=com.remoteex.mobile
phase=list-devices
mark() { phase="$1"; printf 'REMOTE EX IOS PHASE: %s\n' "$phase"; }
# macOS does not ship GNU timeout. Python bounds each simctl child and
# reaps it on timeout. No boot/cleanup operation may hang indefinitely.
simctl() {
    local seconds="$1"; shift
    python3 - "$seconds" "$@" <<'PY'
import subprocess,sys
try:
    r=subprocess.run(["xcrun","simctl",*sys.argv[2:]],timeout=int(sys.argv[1]))
    sys.exit(r.returncode)
except subprocess.TimeoutExpired:
    print("simctl phase deadline exceeded",file=sys.stderr)
    sys.exit(124)
PY
}
mark list-devices
# Cold simulator runtime mounts can delay the first simctl call.
device="$(simctl 180 list devices available -j | python3 scripts/ci/select-ios-device.py)"
test -n "$device"
cleanup() {
    local rc=$?
    trap - EXIT INT TERM
    set +e
    if [[ "$rc" != 0 ]]; then
        printf 'FAIL REMOTE EX IOS PHASE: %s (exit %s)\n' "$phase" "$rc"
        simctl 15 list devices available | grep -F "$device" || true
        simctl 15 spawn "$device" launchctl list 2>/dev/null | grep -Ei 'springboard|installd|launchservices' | head -n 15 || true
    fi
    simctl 15 terminate "$device" "$bundle" >/dev/null 2>&1 || true
    simctl 20 uninstall "$device" "$bundle" >/dev/null 2>&1 || true
    simctl 45 shutdown "$device" >/dev/null 2>&1 || true
    exit "$rc"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
mark boot
simctl 90 boot "$device"
mark bootstatus
simctl 600 bootstatus "$device" -b
mark framework-ready
# Booted alone is not proof that LaunchServices and install services respond.
# Require three consecutive successful real service queries before installing.
stable=0
for _ in $(seq 1 9); do
    if simctl 15 spawn "$device" launchctl list >/dev/null 2>&1 &&
        apps="$(simctl 20 listapps "$device" 2>/dev/null)" &&
        grep -Fq 'com.apple.Preferences' <<<"$apps"; then
        stable=$((stable+1))
        printf 'REMOTE EX IOS FRAMEWORK: stable=%s/3\n' "$stable"
        if ((stable>=3)); then break; fi
    else
        stable=0
        printf '%s\n' 'REMOTE EX IOS FRAMEWORK: waiting for app services'
    fi
    sleep 4
done
if ((stable<3)); then echo "iOS application services not ready"; exit 1; fi
mark install
simctl 120 install "$device" "$app"
mark verify-install
container="$(simctl 30 get_app_container "$device" "$bundle" app)"
test -n "$container"
test -f "$container/RemoteEX"
launch_check() {
    local result pid
    # First launch can stall in CoreSimulator's application launch service
    # even after a successful install and bootstatus. Keep an explicit
    # bounded deadline, then require the real app PID to stay alive.
    result="$(simctl 150 launch "$device" "$bundle")"
    pid="$(printf '%s\n' "$result" | awk -v app="$bundle:" '$1 == app && $2 ~ /^[0-9]+$/ {print $2}')"
    test -n "$pid"
    for _ in 1 2 3; do
        sleep 1
        kill -0 "$pid"
        ps -p "$pid" -o comm= | grep -Fq 'RemoteEX'
    done
}
mark first-launch
launch_check
mark terminate
simctl 30 terminate "$device" "$bundle"
mark relaunch
launch_check
mark verified
printf '%s\n' 'PASS REMOTE EX IOS OFFLINE RUNTIME: installed simulator app, process alive, terminated and relaunched (launch smoke only)'
