#!/usr/bin/env python3
"""Validate a character's state machine file against its .glb.

  python3 check_states.py farmer.states.json [--glb farmer.glb]

Checks: every state's clip exists in the .glb; every condition parses and only
uses declared parameters; every after_event exists in the source state's clip;
"end" is only used on non-looping clips; every state is reachable from the
default; every non-looping state has a way out. Prints a JSON report and exits
with code 1 on errors. Format reference: engine/ENGINE_INTEGRATION.md.
"""
import argparse
import json
import os
import re
import sys

from gltf_io import read_glb

COND = re.compile(r"^\s*(!?)([a-z_][a-z0-9_]*)\s*(?:(<=|>=|==|!=|<|>)\s*(-?[0-9.]+))?\s*$")


def parse_condition(expr, params, errors, where):
    """Grammar: term ('&&' term)*. term: end | name | !name | name OP number."""
    for term in expr.split("&&"):
        m = COND.match(term)
        if not m:
            errors.append(f"{where}: cannot parse condition '{term.strip()}'")
            continue
        neg, name, op, _ = m.groups()
        if name == "end":
            if neg or op:
                errors.append(f"{where}: 'end' takes no operator")
            continue
        if name not in params:
            errors.append(f"{where}: unknown parameter '{name}'")
            continue
        kind = params[name]
        if op and kind != "float":
            errors.append(f"{where}: comparison on non-float parameter '{name}'")
        if not op and kind == "float":
            errors.append(f"{where}: float parameter '{name}' needs a comparison")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("states")
    ap.add_argument("--glb")
    a = ap.parse_args()
    sm = json.load(open(a.states))
    glb = a.glb or os.path.join(os.path.dirname(os.path.abspath(a.states)), sm["glb"])
    g, _ = read_glb(glb)
    clips = {an["name"]: an.get("extras", {}) for an in g.get("animations", [])}
    errors, warnings = [], []
    params = sm.get("parameters", {})
    for n, k in params.items():
        if k not in ("float", "bool", "trigger"):
            errors.append(f"parameter {n}: type must be float, bool or trigger")
    states = sm["states"]
    if sm["default"] not in states:
        errors.append(f"default state '{sm['default']}' is not defined")
    for s, d in states.items():
        if d["clip"] not in clips:
            errors.append(f"state {s}: clip '{d['clip']}' not in {glb} (have {sorted(clips)})")
        if "rate_param" in d:
            if params.get(d["rate_param"]) != "float":
                errors.append(f"state {s}: rate_param must be a float parameter")
            if not d.get("reference_speed"):
                errors.append(f"state {s}: rate_param needs reference_speed")
    edges = {}
    for i, t in enumerate(sm["transitions"]):
        where = f"transition {i} ({t.get('from')} -> {t.get('to')})"
        srcs = t["from"] if isinstance(t["from"], list) else [t["from"]]
        if t["to"] not in states:
            errors.append(f"{where}: unknown target state")
        parse_condition(t["when"], params, errors, where)
        for s in srcs:
            if s not in states:
                errors.append(f"{where}: unknown source state '{s}'")
                continue
            edges.setdefault(s, set()).add(t["to"])
            ex = clips.get(states[s]["clip"], {})
            if "end" in t["when"] and ex.get("loop", True):
                errors.append(f"{where}: 'end' used on looping clip '{states[s]['clip']}'")
            ev = t.get("after_event")
            if ev and ev not in {e["name"] for e in ex.get("events", [])}:
                errors.append(f"{where}: clip '{states[s]['clip']}' has no event '{ev}'")
        if not 0 <= t.get("blend", 0) <= 1:
            warnings.append(f"{where}: blend {t.get('blend')} s looks wrong")
    seen, todo = {sm["default"]}, [sm["default"]]
    while todo:
        for n in edges.get(todo.pop(), ()):
            if n not in seen:
                seen.add(n); todo.append(n)
    for s in states:
        if s not in seen:
            warnings.append(f"state {s} is unreachable from '{sm['default']}'")
        if not clips.get(states[s]["clip"], {}).get("loop", True):
            outs = [t for t in sm["transitions"] if s in (t["from"] if isinstance(t["from"], list) else [t["from"]])
                    and "end" in t["when"]]
            if not outs:
                errors.append(f"state {s}: one-shot clip but no transition with 'end' (it would freeze)")
    print(json.dumps({"ok": not errors, "states": len(states), "transitions": len(sm["transitions"]),
                      "errors": errors, "warnings": warnings}, indent=1))
    sys.exit(1 if errors else 0)


if __name__ == "__main__":
    main()
