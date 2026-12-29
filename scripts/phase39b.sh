#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
for stage in probe suite; do
    for task in prepare boot; do
        python3 -B scripts/task_log.py "phase39b-$task-$stage" python3 -Bu scripts/phase39b.py "$task" "$stage"
    done
done
