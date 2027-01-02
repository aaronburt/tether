#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

work=$(mktemp -d)
image=ghcr.io/aaronburt/tether-relay:latest
apk=android/app/build/outputs/apk/debug/app-debug.apk
test_apk=android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
screens=android/app/build/outputs/screens
device_screens=/sdcard/Android/media/dev.tether.app/screens
test_client=target/debug/tether-test
pids=()
password=$(openssl rand -hex 16)

finish() {
    status=$?
    if [ "$status" != 0 ]; then
        grep -n '^removed \|^status\|tether-e2e' "$work"/desktop-*.log | head -n 60 || true
        tail -n 60 "$work"/desktop-*.log "$work/direct.log" "$work/recorder.log" || true
        docker logs tether-e2e | tail -n 60 || true
        adb logcat -d -t 300 || true
        cat "$work/instrumentation.log" || true
    fi
    mkdir -p "$screens"
    adb pull "$device_screens/." "$screens" || true
    kill "${pids[@]}" || true
    docker rm -f tether-e2e >/dev/null || true
    exit "$status"
}
trap finish EXIT
trap 'echo "line $LINENO failed: $BASH_COMMAND"' ERR

docker run -d --name tether-e2e -p 127.0.0.1:8081:8080 \
    -e TETHER_PUBLIC_URL=ws://127.0.0.1:8080 -e TETHER_ADMIN_PASSWORD="$password" "$image"
curl --fail --retry 20 --retry-delay 1 --retry-all-errors http://127.0.0.1:8081/health
setup_key() {
    curl --fail --silent --show-error -H 'content-type: application/json' \
        -d "{\"password\":\"$password\",\"label\":\"$1\"}" \
        http://127.0.0.1:8081/admin/api/add | grep -o 'tether-key:1:[A-Za-z0-9_-]*'
}

"$test_client" record 127.0.0.1:8080 ws://127.0.0.1:8081/ "$work/recording" 40 >"$work/recorder.log" &
pids+=($!)
sleep 1

codes=()
for desktop in a b; do
    key=$(setup_key "desktop $desktop")
    codes+=("$("$test_client" pair "$key" "$work/$desktop.json")")
    options=()
    if [ "$desktop" = a ]; then options=(video); fi
    "$test_client" listen "$work/$desktop.json" "$work/files-$desktop" "${options[@]}" >"$work/desktop-$desktop.log" &
    pids+=($!)
done

direct_code=$("$test_client" direct "$work/direct.json" 8090 10.255.255.1 10.0.2.2)
"$test_client" listen "$work/direct.json" "$work/files-direct" >"$work/direct.log" &
pids+=($!)

adb reverse tcp:8080 tcp:8080
adb logcat -G 4M
adb logcat -c

mkdir -p "$screens"
adb logcat -v raw -s TetherE2EHost:I 2>/dev/null | while read -r verb number; do
    case "$verb" in
        call) adb emu gsm call "$number" </dev/null || true ;;
        cancel) adb emu gsm cancel "$number" </dev/null >/dev/null 2>&1 || true ;;
        silenced) adb shell dumpsys audio </dev/null >"$screens/audio-while-silenced.txt" || true ;;
    esac
done &
pids+=($! $(jobs -p %%))

while true; do
    adb emu geo fix -0.1200 51.5000 >/dev/null 2>&1 || true
    sleep 2
done &
pids+=($!)

adb install -r -t "$apk"
adb install -r -t "$test_apk"
timeout 900 adb shell am instrument -w -r \
    -e pairingCodeA "'${codes[0]}'" \
    -e pairingCodeB "'${codes[1]}'" \
    -e pairingCodeDirect "'$direct_code'" \
    -e additionalTestOutputDir "$device_screens" \
    dev.tether.app.test/androidx.test.runner.AndroidJUnitRunner >"$work/instrumentation.log"

for name in rustCoreEncryptsAndDecryptsOnDevice \
    twoDesktopsReceiveWhatThePhoneSendsAndNobodyElseDoes \
    aPcIsReachedWithoutARelay \
    appsScreenIsClearOfTheSystemBarsAndOpens \
    testNotificationsAreMirroredAsTheirSummariesSay \
    unfinishedAndBriefTestNotificationsStayOnThePhone \
    theDebugMenuSendsTheChosenNotification \
    theCreditsMenuShowsWhoseCodeIsUsedAndItsLicence \
    remoteControlCannotTouchTether \
    typingFromThePcFillsInTheFocusedField \
    typingFromThePcCannotReachTetherOrAnUnfocusedScreen \
    theVideoStartsWithAKeyPictureAndShowsWhatWasDrawn \
    nothingPilesUpWhenTheDesktopFallsBehindAndItThenSeesTheCurrentScreen \
    videoUsesLessDataThanPictures \
    tetherIsBlankInCapturesWhileHidden \
    aRingingCallStyleNamesItsCaller \
    onlyTextThatMayLeaveThePhoneIsReadInTheBackground \
    sharingTheClipboardStaysOffAndSaysWhyWithoutShizuku \
    onlyAnAppThatMayMakeItsOwnCallsCounts; do
    grep -q "test=$name" "$work/instrumentation.log"
done
grep -q '^OK (' "$work/instrumentation.log"
if grep -qE 'INSTRUMENTATION_STATUS_CODE: -[234]' "$work/instrumentation.log"; then exit 1; fi

adb logcat -d -s TetherE2E:I | grep -o 'hash [0-9a-f]\{64\}' | sort >"$work/sent"
test "$(wc -l <"$work/sent")" -eq 306
adb logcat -d -s TetherE2ECall:I | grep -o 'call_hash [0-9a-f]\{64\}' | sort >"$work/calls-sent"
test "$(wc -l <"$work/calls-sent")" -eq 1

adb logcat -d -s TetherE2EPhoto:I | grep -o 'photo_hash [0-9]* [0-9a-f]\{64\}' >"$work/photo-sent"
test "$(wc -l <"$work/photo-sent")" -eq 1

adb logcat -d -s TetherE2EFile:I | grep -o 'file_hash [a-z]* [0-9]* [0-9a-f]\{64\}' >"$work/files"
test "$(grep -c '^file_hash sent ' "$work/files")" -eq 1
test "$(grep -c '^file_hash received ' "$work/files")" -eq 2

for desktop in a b; do
    log="$work/desktop-$desktop.log"
    grep -q '^files allowed=false$' "$log"
    grep -q '^files allowed=true$' "$log"
    grep -q '^file sent Saved$' "$log"
    grep -qxF "$(sed -n 's/^file_hash sent /file_hash received /p' "$work/files")" "$log"
    from_desktop=$(sed -n 's/^file_hash sent /file_hash received /p' "$log")
    test "$(grep -cxF "$from_desktop" "$work/files")" -eq 2
    grep -qxF "$(cat "$work/photo-sent")" "$log"
    grep -q '^active .*tether-e2e-before-link' "$log"
    grep -q '^[^:]*: .*tether-e2e-chosen' "$log"
    grep -q '^[^:]*: .*tether-e2e-all' "$log"
    grep -q '^[^:]*: .*tether-e2e-lasting' "$log"
    if grep 'tether-e2e-brief\|tether-e2e-work' "$log"; then exit 1; fi
    grep -q '^[^:]*: .*Are you free later' "$log"
    if grep 'This should stay on the phone' "$log"; then exit 1; fi
    grep -qF 'removed 0|dev.tether.app.test|2|' "$log"
    grep -q '^icon Tether test ' "$log"
    if grep -q 'tether-e2e-unchosen' "$log"; then exit 1; fi
    grep '^hash ' "$log" | sort >"$work/received-$desktop"
    for hash in $(sort -u "$work/sent" | cut -d' ' -f2); do
        expected=$(grep -c "$hash" "$work/sent")
        actual=$(grep -c "$hash" "$work/received-$desktop" || true)
        test "$expected" = "$actual"
    done
    grep -q '^call missed [0-9][0-9]* 0  | 555-0199$' "$log"
    grep -Eq '^colors( #[0-9a-f]{6}){1,3}$' "$log"
    grep -q '^media playing=true$' "$log"
    grep -q '^phone status battery_known=true ' "$log"
    grep '^call_hash ' "$log" | sort >"$work/calls-received-$desktop"
    diff -u "$work/calls-sent" "$work/calls-received-$desktop"
    grep -q '^find ring=true ringing=true location=true$' "$log"
    grep -q '^location 51\.[0-9]* -0\.1[0-9]*$' "$log"
    grep -q '^dnd available=true on=true can_turn_off=true$' "$log"
    grep -q '^dnd available=true on=false can_turn_off=false$' "$log"
    grep -q '^dnd available=true on=true can_turn_off=false$' "$log"
    grep -q '^ringing number=5550101 can_decline=true can_silence=true silenced=false name=$' "$log"
    grep -q '^ringing number=5550101 can_decline=true can_silence=true silenced=true name=$' "$log"
    grep -q '^ringing number=5550102 can_decline=true can_silence=true silenced=false name=$' "$log"
    grep -q '^ringing number= can_decline=false can_silence=true silenced=false name=tether-e2e-caller$' "$log"
    grep -q '^screen allowed=true status=Idle can_control=false size=0x0$' "$log"
    grep -q '^screen allowed=false status=Idle can_control=false size=0x0$' "$log"
    grep -q '^text receive=true$' "$log"
    grep -q '^text result true$' "$log"
    grep -q '^text shared tether-secret-phrase from the phone$' "$log"
    grep -q '^clipboard send=false receive=false$' "$log"
    grep -q '^clipboard send=false receive=true$' "$log"
    grep -q '^clipboard send=true receive=true$' "$log"
    test "$(grep '^clipboard copied ' "$log")" = 'clipboard copied tether-secret-phrase copied on the phone'
    echo "desktop $desktop received all $(wc -l <"$work/sent") payloads and $(wc -l <"$work/calls-sent") call entry, each once"
done

grep -q '^paired$' "$work/direct.log"
test "$(grep -c '^status: Secured$' "$work/direct.log")" -ge 2
for text in 'tether-e2e-direct first' 'tether-e2e-direct again'; do
    test "$(grep -c "| $text\$" "$work/direct.log")" -eq 1
done

adb logcat -d -v raw -s TetherScreenData:I | grep '^video '
shapes() {
    grep "^$1 " "$2" | awk '{ split($3, size, "x"); print (size[1] + 0 < size[2] + 0) ? "tall" : "wide" }' |
        uniq -c | tr -s ' \n' ' '
}
turned_twice() {
    seen=$(shapes "$1" "$2")
    echo "$1 in $(basename "$2"):$seen"
    grep -q 'tall [0-9]* wide [0-9]* tall' <<<"$seen"
}
turned_twice screen_video "$work/desktop-a.log"
turned_twice screen_frame "$work/desktop-b.log"
if grep -q '^screen_frame ' "$work/desktop-a.log"; then exit 1; fi
if grep -q '^screen_video ' "$work/desktop-b.log"; then exit 1; fi
if grep -q '^sound [0-9]' "$work/desktop-b.log"; then exit 1; fi
if grep -q '^sound allowed' "$work/desktop-b.log"; then exit 1; fi
grep -q '^sound allowed=true$' "$work/desktop-a.log"
adb logcat -d -v raw -s TetherSoundData:I | grep '^sound played aloud'
adb logcat -d -v raw -s TetherSoundData:I | grep '^sound at volume 0'
adb logcat -d -v raw -s TetherSoundData:I | grep '^sound on a quiet phone'
if grep -q '^sound playing' "$work/desktop-b.log"; then exit 1; fi
alone=$(sed -n '/^sound playing=true$/,/^sound playing=false$/p' "$work/desktop-a.log")
grep -q '^sound playing=false$' <<<"$alone"
if grep -q '^screen_video ' <<<"$alone"; then exit 1; fi
heard=$(grep -c '^sound 2 packets$' <<<"$alone")
echo "desktop a received $heard sound messages without the screen"
test "$heard" -ge 100
messages=$(grep -c '^sound 2 packets$' "$work/desktop-a.log")
echo "desktop a received $messages sound messages"
test "$messages" -ge 100
echo "desktop a saw $(grep -c '^screen_video ' "$work/desktop-a.log") video frames, desktop b $(grep -c '^screen_frame ' "$work/desktop-b.log") pictures"

grep -q 'altered one frame' "$work/recorder.log"
cat "$work"/desktop-*.log | grep -q 'could not be decrypted'

hex() { printf '%s' "$1" | od -An -v -tx1 | tr -d ' \n'; }
grep -q "$(hex '"type":"join"')" "$work/recording"
for phrase in tether-secret-phrase tether-e2e 'Are you free later' 'Tether test' notification.posted notifications.pull notifications.item notifications.complete app.icon call.logged phone.colors media.state media.control tether-e2e-track phone.status phone-status phone.find phone.ring phone.locate phone.location dnd.set dnd.state can_turn_off screen.start screen.stop screen.state screen.frame screen.video screen.seen screen.refresh screen-video screen-sound phone-sound sound.state sound.playing sound.packets screen.control screen-typing can_control call.state call.control can_silence 5550101 5550102 photos.state photos.pull photos.item photos.complete photos.get photos.chunk tether-e2e-photo text.send text.shared text.received text.state share-text clipboard.state clipboard.text file.state file.offer file.get file.chunk file.digest file.end tether-e2e-from-phone tether-e2e-from-desktop 555-0199; do
    if grep -q "$(hex "$phrase")" "$work/recording"; then
        echo "found '$phrase' in the clear"
        exit 1
    fi
done
repeated=$(grep ' binary ' "$work/recording" | grep '^up ' | sort | uniq -d | wc -l)
test "$repeated" -eq 0
echo "$(wc -l <"$work/recording") messages recorded, none readable"
