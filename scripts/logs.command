#!/bin/bash
. "$(dirname "$0")/env.sh"
container machine logs --boot "$MACHINE" | less +G
