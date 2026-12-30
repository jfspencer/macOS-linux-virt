#!/bin/bash
. "$(dirname "$0")/env.sh"
cd ~ && exec container machine run -n "$MACHINE"
