#!/usr/bin/env bash
# Run from the Stagehand root. Pass the Linux pilot test executable.
set -euo pipefail
scratch="$PWD/target/linux"
test -f target/handoff-pe/game/Backline-Example.exe
test -f "$1" && test -x "$1" || { echo "Expected the pilot test executable" >&2; exit 2; }
manager=()
if [[ ${2-} == --manager ]]; then
  manager=(--ro-bind "$PWD/target/debug/stagehand" /stagehand
    --ro-bind "$PWD/examples/stagehand.py" /stagehand.py
    --ro-bind "$PWD/target/copy-review/signed" /signed
    --ro-bind "$PWD/tests/fixtures/proton_manager.py" /check.py)
fi
bwrap --ro-bind /usr /usr --ro-bind /etc /etc \
  "${manager[@]}" \
  --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
  --dev /dev --proc /proc --tmpfs /tmp --tmpfs "$scratch" \
  --ro-bind "$1" /pilot --ro-bind "$PWD/target/umu-proton.tar.gz" /runner.tar.gz \
  --ro-bind "$PWD/target/handoff-pe/game" "$scratch/game" \
  --ro-bind "$PWD/target/handoff-pe/wuwa" "$scratch/wuwa" \
  --ro-bind "$PWD/target/handoff-pe/adapter" "$scratch/adapter" \
  --chdir "$scratch" --unshare-net --unshare-pid --die-with-parent --clearenv \
  --setenv PATH /usr/bin:/bin --setenv LC_ALL C.UTF-8 --setenv HOME "$scratch" \
  /bin/bash -eu <<'EOS'
echo '6c5c2fdcef91c5c2a604625ce75008e5a3bada1a5a3317db6dbff2f33211aa9a  /runner.tar.gz' | sha256sum --check
export STAGEHAND_TEST_ROOT="$HOME" TMPDIR="$HOME" XDG_RUNTIME_DIR="$HOME/run"
export STEAM_COMPAT_DATA_PATH="$HOME/compat" STEAM_COMPAT_CLIENT_INSTALL_PATH="$HOME/steam"
export WINEPREFIX="$HOME/compat/pfx" UMU_ID=umu-0 PROTON_USE_XALIA=0 SteamAppId=0 SteamGameId=0
export PROTON_USE_WINED3D=1 PROTON_NO_ESYNC=1 PROTON_NO_FSYNC=1 PROTON_NO_NTSYNC=1 WINEDEBUG=-all
mkdir -m 700 "$HOME"/{run,compat,steam,runner,library}
tar -xzf /runner.tar.gz --strip-components=1 -C "$HOME/runner"
timeout 240 xvfb-run -a bash -ec '
    "$HOME/runner/proton" run cmd.exe /c echo ready
    if test -f /check.py; then
        XDG_STATE_HOME="$HOME" python3 -B /check.py
    fi
    /pilot --ignored --exact proton::wuwa_handoff proton::cooperating_client --test-threads=1 --nocapture
'
EOS
