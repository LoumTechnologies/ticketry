#!/usr/bin/env bash
# Wrapper for VHS tapes: creates the demo repo at a fixed path.
# VHS can't handle $() in Type strings, so we pin the location here.
DEMO=~/ticketry-vhs-demo bash "$(dirname "$0")/_setup.sh"
