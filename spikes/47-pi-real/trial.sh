# Pi with a real model through the hub that is in use: a turn, a held call, a refusal, a stop, a resume, a fork, the tokens.
# usage: trial.sh <node> <model> <folder that is made> [more for each start]; prints one line a step, ends each session it began.
node=$1 model=$2 dir=$3; shift 3
now() { date +%s; }; t=$(now)
step() { echo "== $1 (+$(($(now) - t)) s)"; t=$(now); }
calls() { saarthi ls requests --json | jq -r --arg s "$s" 'select((.session // .session_id) == $s) | .id'; }
s=$(saarthi start "$node" "$dir" "With bash, run exactly: echo alpha > a.txt. Then read a.txt and tell me what it holds." --create --harness pi --own-login --model "$model" --label trial=pi "$@"); echo "session $s"
saarthi wait "$s" --until request --timeout 240; echo "code $?"; step "1. a call is held"
saarthi ls requests --json | jq -c --arg s "$s" 'select((.session // .session_id) == $s)' | cut -c1-600
saarthi allow "$(calls | head -1)"; saarthi wait "$s" --timeout 240; echo "code $?"; step "2. allowed, and the turn ends"
saarthi show "$s" | tail -40
saarthi send "$s" "With bash, run exactly: echo beta > b.txt" --until request --timeout 240; echo "code $?"
saarthi deny "$(calls | head -1)" "Do not write that file. Say in one sentence why you stopped."; saarthi wait "$s" --timeout 240; echo "code $?"; step "3. denied with a reason"
saarthi show "$s" | tail -12
saarthi send "$s" "Write a story of 2000 words about a chariot." > /dev/null; sleep 12; saarthi interrupt "$s"; saarthi wait "$s" --timeout 60; echo "code $?"; step "4. interrupted while it writes"
saarthi about "$s" --json | jq -c '{state, model, effort, mode, last_turn, can}'
saarthi kill "$s"; saarthi resume "$s" "Which file did I first ask you to write, and what is in it? One line." --wait --timeout 240; echo "code $?"; step "5. ended and resumed"
f=$(saarthi fork "$s" "What was the second file that I asked for? One line." --json 2>/dev/null | jq -r '.id // .session // empty' | head -1); echo "fork $f"
[ -n "$f" ] && { saarthi wait "$f" --timeout 240; echo "code $?"; saarthi show "$f" | tail -4; }; step "6. forked"
saarthi stats --group model --since 1h; step "7. the tokens"
for x in $s $f; do saarthi kill "$x"; done
