#!/usr/bin/env bash
# Starts the dev servers in a tmux session, in split panes:
#
#   ┌──────────────────────┬──────────────────────┐
#   │ dm-server (cargo)    │ vite (npm run dev)   │
#   ├──────────────────────┴──────────────────────┤
#   │ a shell in the repository                   │
#   └─────────────────────────────────────────────┘
#
# Once both servers answer, it opens http://localhost:5173 in Chrome. Vite reloads
# the frontend as you edit and passes /api through to the server on 127.0.0.1:8080.
#
#   ./dev.sh                 start (or attach to) the session
#   ./dev.sh --detach        start it in the background
#   ./dev.sh --no-browser    don't open Chrome (combines with --detach)
#   ./dev.sh stop            end the session and both servers
#
# The server reads DM_ANTHROPIC_API_KEY from your environment; without it, everything
# works except playing rounds. Spend is capped by DM_COST_LIMIT_USD, which is $2 here
# unless you set it. Dev data lives in data/dev.db; delete it for a fresh start.
# Sign-in codes appear in the server's pane, since email is only logged.

set -euo pipefail

SESSION="${DM_DEV_SESSION:-dm-dev}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

for tool in tmux cargo npm; do
  command -v "$tool" >/dev/null || { echo "dev.sh needs $tool, which isn't installed." >&2; exit 1; }
done

URL="http://localhost:5173"
detach=false
browser=true
for arg in "$@"; do
  case "$arg" in
    stop)
      tmux kill-session -t "$SESSION" 2>/dev/null && echo "Stopped $SESSION." || echo "$SESSION isn't running."
      exit 0
      ;;
    --detach) detach=true ;;
    --no-browser) browser=false ;;
    *) echo "Usage: ./dev.sh [--detach] [--no-browser] | ./dev.sh stop" >&2; exit 2 ;;
  esac
done

attach() {
  if $detach; then
    echo "Started $SESSION. Attach with: tmux attach -t $SESSION"
  elif [[ -n "${TMUX:-}" ]]; then
    tmux switch-client -t "$SESSION"
  else
    tmux attach-session -t "$SESSION"
  fi
}

# Opens the app in Chrome once Vite and dm-server both answer, so the page doesn't
# load before the API is up. The first cargo build can take a few minutes, so this
# waits up to ten. Falls back to the default browser where Chrome isn't installed.
open_when_ready() {
  for _ in $(seq 1 600); do
    if curl -fsS -o /dev/null "$URL" && curl -fsS -o /dev/null http://127.0.0.1:8080/health; then
      if [[ "$(uname)" == "Darwin" ]]; then
        open -a "Google Chrome" "$URL" || open "$URL"
      elif command -v google-chrome >/dev/null; then
        google-chrome "$URL" &
      elif command -v xdg-open >/dev/null; then
        xdg-open "$URL"
      fi
      return 0
    fi
    sleep 1
  done
}

if tmux has-session -t "$SESSION" 2>/dev/null; then
  attach
  exit 0
fi

if [[ ! -d "$ROOT/web/node_modules" ]]; then
  echo "Installing the frontend's packages…"
  (cd "$ROOT/web" && npm install --no-fund --no-audit)
fi

# Settings for the panes. A tmux server that's already running doesn't see this
# shell's environment, so they're passed in explicitly. The API key goes in only if
# it's set, and is never typed into a pane.
env_args=(
  -e "DM_PUBLIC_URL=http://localhost:5173"
  -e "DM_LISTEN=127.0.0.1:8080"
  -e "DM_DATABASE=$ROOT/data/dev.db"
  -e "DM_COST_LIMIT_USD=${DM_COST_LIMIT_USD:-2}"
  -e "RUST_LOG=${RUST_LOG:-info,tower_http=warn}"
)
# A push key of its own for development, made once, so notifications work locally.
vapid_key="$ROOT/data/dev-vapid.key"
if [[ ! -s "$vapid_key" ]]; then
  mkdir -p "$ROOT/data"
  (cd "$ROOT" && cargo run -q -p dm-server -- vapid-key) | sed -n 's/^DM_VAPID_PRIVATE_KEY=//p' >"$vapid_key"
fi
env_args+=(-e "DM_VAPID_PRIVATE_KEY=$(cat "$vapid_key")")
for name in DM_ANTHROPIC_API_KEY DM_ANTHROPIC_BASE_URL DM_MODEL DM_EFFORT DM_ROUND_TIMEOUT_SECS DM_GOOGLE_CLIENT_ID DM_GOOGLE_CLIENT_SECRET; do
  if [[ -n "${!name:-}" ]]; then
    env_args+=(-e "$name=${!name}")
  fi
done

# Each pane starts a normal shell and is sent its command, so after Ctrl-C you're
# left at a prompt and can press up and enter to run it again.
tmux new-session -d -s "$SESSION" -n dev -c "$ROOT" "${env_args[@]}"
server=$(tmux display-message -p -t "$SESSION:dev" '#{pane_id}')
shell=$(tmux split-window -v -l 30% -t "$server" -c "$ROOT" -P -F '#{pane_id}' "${env_args[@]}")
web=$(tmux split-window -h -t "$server" -c "$ROOT/web" -P -F '#{pane_id}' "${env_args[@]}")

tmux select-pane -t "$server" -T "dm-server"
tmux select-pane -t "$web" -T "vite"
tmux select-pane -t "$shell" -T "shell"
tmux set-option -t "$SESSION" -w pane-border-status top
tmux set-option -t "$SESSION" -w pane-border-format ' #{pane_title} '

tmux send-keys -t "$server" "cargo run -p dm-server" Enter
tmux send-keys -t "$web" "npm run dev" Enter
if $browser; then
  hint="Chrome opens $URL once both servers are up"
else
  hint="Open $URL"
fi
tmux send-keys -t "$shell" "echo '$hint  ·  ./dev.sh stop to end the session'" Enter

tmux select-pane -t "$shell"
if $browser; then
  open_when_ready >/dev/null 2>&1 &
  disown
fi
attach
