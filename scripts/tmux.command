#!/bin/bash
# Attaches to the VM's "main" tmux session, creating it in the VM's own home folder.
. "$(dirname "$0")/env.sh"
home=$(container machine inspect "$MACHINE" | plutil -extract 0.userSetup.home raw -o - -) || exit
exec container machine run -n "$MACHINE" -it -e LANG=en_US.UTF-8 -w "$home" -- \
  tmux new-session -A -s main
