#!/usr/bin/env python3
"""Checks that guessing ahead never changes a reply, only how long it takes.

    tools/guess-check.py <binary> [--quick]

Runs every request in train/ twice with the real model, as Makase does it and
with `MAKASE_GUESS=off`, which writes one token at a time. Then it does the
same for requests as they look while somebody types them, because a session
keeps what it has read of the one before. It fails on the first reply that
differs, and when guessing does not save runs of the model. `--quick` takes
the first hand-written set and fewer of the half-typed requests.
"""
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("model_check", root / "tools/model-check.py")
model_check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(model_check)


def rows(name):
    return [json.loads(line) for line in (root / "train" / name).read_text().splitlines() if line.strip()]


def typed(cases, every):
    """Each request as it grows, three letters at a time, on one machine."""
    out = []
    for case in cases[::every]:
        text = case["request"]
        out += [dict(cases[0], request=text[:end]) for end in [*range(4, len(text), 3), len(text)]]
    return out


def run(binary, path, env):
    done = subprocess.run([binary, "eval", path], capture_output=True, text=True, env=env)
    if done.returncode != 0:
        sys.exit(f"makase eval failed: {done.stderr}")
    return [json.loads(line) for line in done.stdout.splitlines()]


def main():
    binary = Path(sys.argv[1]).resolve()
    quick = "--quick" in sys.argv[2:]
    env = dict(os.environ, MAKASE_MODEL=str(model_check.model(root / "dist/model")))
    env.pop("MAKASE_GUESS", None)
    groups = model_check.QUICK if quick else model_check.LIMITS
    sets = {group: [row for name in files for row in rows(name)] for group, (files, _) in groups.items()}
    sets["half typed"] = typed(rows("testset2.jsonl"), 12 if quick else 3)
    failed = False
    for group, cases in sets.items():
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl") as file:
            file.write("".join(json.dumps({key: case[key] for key in ("request", "themes", "fonts")}) + "\n" for case in cases))
            file.flush()
            plain = run(binary, file.name, dict(env, MAKASE_GUESS="off"))
            ahead = run(binary, file.name, env)
        if not len(plain) == len(ahead) == len(cases):
            sys.exit(f"{group}: {len(cases)} requests and {len(plain)} and {len(ahead)} replies")
        differ = [(case["request"], a["reply"], b["reply"]) for case, a, b in zip(cases, plain, ahead) if a["reply"] != b["reply"]]
        for request, a, b in differ:
            print(f"  DIFFERS {request!r}: {a} became {b}")
        asked = [(a, b) for a, b in zip(plain, ahead) if a["output_tokens"]]
        mean = lambda which, *keys: sum(pair[which][key] for pair in asked for key in keys) / len(asked)
        runs = mean(0, "steps"), mean(1, "steps")
        bad = bool(differ) or runs[1] >= runs[0]
        failed |= bad
        times = mean(0, "prompt_ms", "decode_ms"), mean(1, "prompt_ms", "decode_ms")
        print(
            f"{group}: {len(differ)} of {len(cases)} replies differ, {runs[0]:.1f} runs of the model became {runs[1]:.1f}, "
            f"{times[0]:.1f} ms became {times[1]:.1f}. {'FAIL' if bad else 'ok'}",
            flush=True,
        )
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
