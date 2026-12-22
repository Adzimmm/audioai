#!/bin/zsh
# AudioAI.app's main executable: opens SoundCraft's control channel (localhost only, for Adzim's MCP) and then
# becomes the app (exec, so the Dock, the menu bar and Quit belong to it). The Adzim panel starts the brain itself and
# it inherits this environment. Installed by adzim/make_app.sh as Contents/MacOS/SuaraKraf.
CONTENTS=${0:A:h:h}
DIR="$HOME/Library/Application Support/SuaraKraf/adzim"
PORT=${SUARAKRAF_PORT:-7995}

# Apps opened from Finder or Spotlight get a bare PATH: add the places claude, codex and python3 live
path=($HOME/.local/bin /opt/homebrew/bin /usr/local/bin $HOME/.npm-global/bin $HOME/.bun/bin $path)
export PATH

mkdir -p "$DIR" "$HOME/Adzim/AudioAI"; chmod 700 "$DIR"
if nc -z 127.0.0.1 $PORT 2>/dev/null; then
  exec "$CONTENTS/MacOS/suarakraf-engine" "$@"
fi
# A fresh start begins with an empty chat (the brain clears it when the app quits, too)
print -r -- '{"lines": [], "busy": false, "status": ""}' > "$DIR/state.json"; print -r -- '{}' > "$DIR/sessions.json"
rm -f "$DIR"/inbox/*.json(N) "$DIR"/{clear,stop,login,login_cancel,logout,login.json}
export ADZIM_CTL_PORT=$PORT SOUNDCRAFT_CONTROL_PORT=$PORT
exec "$CONTENTS/MacOS/suarakraf-engine" "$@" 2>> "$DIR/app.log"
