#!/usr/bin/env bash
# Start a private AVD. Refuse to target any already running device.
set -euo pipefail
cd "$(dirname "$0")/.."
export ANDROID_HOME="${EMULATOR_SDK:?Use the emulator development shell}"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH"
work=$(mktemp -d "${TMPDIR:?}/pocket-avd.XXXXXX")
export HOME="$work" ANDROID_AVD_HOME="$work/avd" ANDROID_USER_HOME="$work/.android" XDG_RUNTIME_DIR="$work/runtime"
export ANDROID_ADB_SERVER_PORT=5097
port=5584
serial=emulator-$port
mkdir -p "$ANDROID_AVD_HOME/pocket.avd" "$ANDROID_USER_HOME" "$XDG_RUNTIME_DIR"
printf 'path=%s/pocket.avd\n' "$ANDROID_AVD_HOME" > "$ANDROID_AVD_HOME/pocket.ini"
cat > "$ANDROID_AVD_HOME/pocket.avd/config.ini" <<'AVD'
AvdId=pocket
image.sysdir.1=system-images/android-30/default/x86_64/
abi.type=x86_64
hw.cpu.arch=x86_64
hw.ramSize=2048
hw.lcd.width=480
hw.lcd.height=900
hw.lcd.density=180
disk.dataPartition.size=2048M
hw.keyboard=yes
AVD
python3 - "$port" "$ANDROID_ADB_SERVER_PORT" <<'PY'
import socket, sys
for port in (int(sys.argv[1]), int(sys.argv[1])+1, int(sys.argv[2])):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",port))
PY
adb start-server
cleanup() {
    if [[ -n ${pid:-} ]]; then kill "$pid" 2>/dev/null || true; wait "$pid" || true; fi
    adb kill-server || true
    rm -rf -- "$work"
}
trap cleanup EXIT
accel=auto
if [[ ! -w /dev/kvm ]]; then
    export ANDROID_I_WANT_MY_TCG=yes
    accel=off
fi
emulator -avd pocket -port "$port" -accel "$accel" -no-window -gpu swiftshader_indirect \
    -no-audio -no-boot-anim -no-snapshot -no-metrics -cores 4 &
pid=$!
device() {
    kill -0 "$pid"
    adb -s "$serial" "$@"
}
until timeout 15 adb -s "$serial" shell getprop sys.boot_completed 2>/dev/null | grep -q 1; do
    kill -0 "$pid"
    (( SECONDS < 1200 )) || exit 1
    sleep 5
done
[[ $(device shell getprop ro.kernel.qemu | tr -d '\r') == 1 ]]
device shell input keyevent 82
device install -t android/app/build/emulator/outputs/apk/debug/app-debug.apk
device install -t android/app/build/emulator/outputs/apk/androidTest/debug/app-debug-androidTest.apk
device shell am instrument -w dev.ldkpocket.test/androidx.test.runner.AndroidJUnitRunner | tee "$work/result"
grep -Eq '^OK \([1-9][0-9]* tests?\)' "$work/result"
mkdir -p "$work/visual" target/visual
device exec-out run-as dev.ldkpocket tar -C cache/visual -cf - . | tar xf - -C "$work/visual"
for theme in light dark; do
    for scene in home masked send amount review pending failed sent receive code received history settings connection welcome manual pair locked error; do
        file="$theme-$scene.png"
        test -s "$work/visual/$file"
        install -m644 "$work/visual/$file" "target/visual/$file"
    done
done
echo "Inspect the fictional gallery in target/visual"
