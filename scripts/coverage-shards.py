#!/usr/bin/env python3
"""The test shards of the Coverage workflow.

The coverage run is split into shards that run in parallel jobs, because one job over the whole
workspace no longer fits in its time limit. The shards are listed in `coverage-shards.txt`.

    python3 scripts/coverage-shards.py matrix        the job matrix, as JSON: the shard names, and
                                                     the build cache each one shares
    python3 scripts/coverage-shards.py check         fail unless every test of the workspace is in
                                                     exactly one shard
    python3 scripts/coverage-shards.py args <name>   the cargo arguments of one shard
    python3 scripts/coverage-shards.py --self-test   test the parsing and the partition rule

An entry of a shard is one of:

    <package>            every test of the package that no other shard takes
    <package>#<program>  one integration test program (`tests/<program>.rs`)
    <package>/<text>     the tests whose name contains the text (an earlier shard goes first)
    *                    every package that no other shard names

Whatever a part does not take stays with the shard that lists the whole package, so a new test, a
renamed module and a new crate are all measured without an edit here. The remainder is computed
(`--test` for the other programs, `--skip` for the other names), never written by hand.
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CATCH_ALL = "*"

# The test targets of a package: the cargo option of its library and binaries (`--lib`, `--bins`)
# and the names of its integration test programs.
Targets = tuple[list[str], list[str]]


def split_entry(entry: str) -> tuple[str, str, str]:
    """Package, kind of the part (``""``, ``"#"`` or ``"/"``) and the part."""
    for kind in "#/":
        package, found, part = entry.partition(kind)
        if found:
            return package, kind, part
    return entry, "", ""


def parse(text: str) -> dict[str, list[str]]:
    """Shard name to its entries, in file order. A bad line is an error, never skipped."""
    shards: dict[str, list[str]] = {}
    for number, raw in enumerate(text.splitlines(), 1):
        # A comment is a whole line: `#` inside an entry names a test program.
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        name, colon, rest = line.partition(":")
        name = name.strip()
        if not colon or not name or " " in name:
            raise ValueError(f"line {number}: expected `<shard>: <entry> ...`")
        if name in shards:
            raise ValueError(f"line {number}: shard {name} is listed twice")
        entries = rest.split()
        if not entries:
            raise ValueError(f"line {number}: shard {name} has no package")
        if CATCH_ALL in entries and entries != [CATCH_ALL]:
            raise ValueError(f"line {number}: `*` must be the only entry of its shard")
        parts = [split_entry(e) for e in entries]
        if any(not package or (kind and not part) for package, kind, part in parts):
            raise ValueError(f"line {number}: an entry of shard {name} is incomplete")
        if any(kind for _, kind, _ in parts) and len({(p, k) for p, k, _ in parts}) != 1:
            raise ValueError(f"line {number}: shard {name} mixes parts with something else")
        shards[name] = entries
    if len([n for n, e in shards.items() if e == [CATCH_ALL]]) != 1:
        raise ValueError("exactly one shard must list `*` (the one for every other package)")
    return shards


def partition(shards: dict[str, list[str]], workspace: dict[str, Targets]) -> dict[str, list[str]]:
    """The packages each shard takes whole or takes the remainder of. Raises unless every test of
    the workspace is in exactly one shard."""
    owner: dict[str, str] = {}
    parts: dict[str, list[tuple[str, str]]] = {}
    for name, entries in shards.items():
        for entry in entries:
            if entry == CATCH_ALL:
                continue
            package, kind, part = split_entry(entry)
            if package not in workspace:
                raise ValueError(f"shard {name} lists {package}, which is not a workspace package")
            if not kind:
                if package in owner:
                    raise ValueError(f"{package} is in two shards: {owner[package]} and {name}")
                owner[package] = name
                continue
            if kind == "#" and part not in workspace[package][1]:
                raise ValueError(f"shard {name} lists {part}, which is no test program of {package}")
            if (kind, part) in parts.setdefault(package, []):
                raise ValueError(f"{entry} is in two shards")
            parts[package].append((kind, part))
    for package, taken in parts.items():
        if len({kind for kind, _ in taken}) != 1:
            raise ValueError(f"{package} is split both by program and by name")
        # The remainder is made of arguments that hold for every package of the command.
        if package not in owner or shards[owner[package]] != [package]:
            raise ValueError(f"{package} is split, so a shard must list it, alone, for the rest")
    result: dict[str, list[str]] = {}
    for name, entries in shards.items():
        if entries == [CATCH_ALL]:
            result[name] = sorted(set(workspace) - set(owner))
        else:
            result[name] = sorted({split_entry(e)[0] for e in entries if not split_entry(e)[1]})
    return result


def cargo_args(
    shards: dict[str, list[str]], name: str, workspace: dict[str, Targets]
) -> list[str]:
    if name not in shards:
        raise ValueError(f"no shard named {name}")
    whole = partition(shards, workspace)
    entries = shards[name]
    if entries == [CATCH_ALL]:
        listed = sorted(set(workspace) - set(whole[name]))
        return ["--workspace"] + [x for p in listed for x in ("--exclude", p)]
    package, kind, _ = split_entry(entries[0])
    if kind == "#":
        return ["-p", package] + [x for e in entries for x in ("--test", split_entry(e)[2])]

    def names(shard: str) -> list[str]:
        found = [split_entry(e) for e in shards[shard]]
        return [part for p, k, part in found if p == package and k == "/"]

    if kind == "/":
        # A test that an earlier shard takes as well stays there.
        order = list(shards)
        earlier = [t for s in order[: order.index(name)] for t in names(s)]
        return ["-p", package, "--", *names(name)] + [x for t in earlier for x in ("--skip", t)]
    args = [x for p in whole[name] for x in ("-p", p)]
    if len(entries) == 1:
        taken = [split_entry(e) for es in shards.values() for e in es]
        programs = {part for p, k, part in taken if p == package and k == "#"}
        if programs:
            units, tests = workspace[package]
            args += units + [x for t in tests if t not in programs for x in ("--test", t)]
        texts = [t for s in shards for t in names(s)]
        if texts:
            args += ["--"] + [x for t in texts for x in ("--skip", t)]
    return args


def matrix(shards: dict[str, list[str]]) -> list[dict[str, str]]:
    """The shards of one package build the same dependencies, so they share one build cache."""
    first: dict[str, str] = {}
    return [
        {"shard": name, "cache": first.setdefault(split_entry(entries[0])[0], name)}
        for name, entries in shards.items()
    ]


def workspace_targets() -> dict[str, Targets]:
    out = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        check=True,
        capture_output=True,
        encoding="utf-8",
    ).stdout
    meta = json.loads(out)
    ids = set(meta["workspace_members"])
    result: dict[str, Targets] = {}
    for package in meta["packages"]:
        if package["id"] not in ids:
            continue
        tested = [t for t in package["targets"] if t.get("test", True)]
        kinds = {k for t in tested for k in t["kind"]}
        libraries = {"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"}
        units = ["--lib"] if kinds & libraries else []
        units += ["--bins"] if "bin" in kinds else []
        programs = sorted(t["name"] for t in tested if t["kind"] == ["test"])
        result[package["name"]] = (units, programs)
    return dict(sorted(result.items()))


def self_test() -> None:
    plain: Targets = (["--lib"], [])
    ws: dict[str, Targets] = {
        "a": plain,
        "b": plain,
        "c": (["--lib", "--bins"], ["long", "other", "short"]),
        "d": plain,
    }
    shards = parse("# c\nx: a b\n\n  # all else\nrest: *\n")
    assert partition(shards, ws) == {"x": ["a", "b"], "rest": ["c", "d"]}
    assert cargo_args(shards, "x", ws) == ["-p", "a", "-p", "b"]
    assert cargo_args(shards, "rest", ws) == ["--workspace", "--exclude", "a", "--exclude", "b"]
    # A package that a later edit adds to the workspace falls into the catch-all shard.
    assert partition(shards, ws | {"e": plain})["rest"] == ["c", "d", "e"]

    # A package split by test program: the shard of the package runs all the others.
    shards = parse("c-long: c#long\nc: c\nrest: *\n")
    assert cargo_args(shards, "c-long", ws) == ["-p", "c", "--test", "long"]
    assert cargo_args(shards, "c", ws) == "-p c --lib --bins --test other --test short".split()
    more = ws | {"c": (["--lib"], ["long", "new", "other", "short"])}
    assert "new" in cargo_args(shards, "c", more)
    assert matrix(shards) == [
        {"shard": "c-long", "cache": "c-long"},
        {"shard": "c", "cache": "c-long"},
        {"shard": "rest", "cache": "rest"},
    ]

    # A package split by test name. Every name must run in exactly one shard, by libtest's rule:
    # it contains one of the texts (or there is none) and none of the skipped ones.
    shards = parse("a1: a/m::x a/q\na2: a/m::\na: a\nrest: *\n")
    assert cargo_args(shards, "a1", ws) == ["-p", "a", "--", "m::x", "q"]
    assert cargo_args(shards, "a2", ws) == ["-p", "a", "--", "m::", "--skip", "m::x", "--skip", "q"]

    def runs(args: list[str], test: str) -> bool:
        rest = args[args.index("--") + 1 :]
        skips = [b for a, b in zip(rest, rest[1:]) if a == "--skip"]
        texts = rest[: rest.index("--skip")] if skips else rest
        return (not texts or any(t in test for t in texts)) and not any(t in test for t in skips)

    for test in ["m::x::t", "m::y", "m::q", "q", "z::t", "k::m::x"]:
        assert sum(runs(cargo_args(shards, s, ws), test) for s in ["a1", "a2", "a"]) == 1, test

    for bad, why in [
        ("x: a\ny: a\nrest: *\n", "in two shards"),
        ("x: zz\nrest: *\n", "not a workspace package"),
        ("x: a\n", "exactly one shard"),
        ("x: a *\nrest: *\n", "only entry"),
        ("x: a\nx: b\nrest: *\n", "twice"),
        ("x a\nrest: *\n", "expected"),
        ("x:\nrest: *\n", "no package"),
        ("x: c#\nc: c\nrest: *\n", "incomplete"),
        ("x: c#gone\nc: c\nrest: *\n", "no test program"),
        ("x: c#long a\nc: c\nrest: *\n", "mixes"),
        ("x: c#long c/m\nc: c\nrest: *\n", "mixes"),
        ("x: c#long\ny: c/m\nc: c\nrest: *\n", "both"),
        ("x: c#long\ny: c#long\nc: c\nrest: *\n", "in two shards"),
        ("x: c#long\nrest: *\n", "alone"),
        ("x: c#long\nc: c a\nrest: *\n", "alone"),
    ]:
        try:
            partition(parse(bad), ws)
        except ValueError as error:
            assert why in str(error), (bad, error)
        else:
            raise AssertionError(f"accepted: {bad!r}")
    print("coverage-shards self-test: ok")


def main(argv: list[str]) -> int:
    if argv[1:] == ["--self-test"]:
        self_test()
        return 0
    try:
        shards = parse((HERE / "coverage-shards.txt").read_text(encoding="utf-8"))
        command = argv[1] if len(argv) > 1 else ""
        if command == "matrix" and len(argv) == 2:
            print(json.dumps({"include": matrix(shards)}))
        elif command == "check" and len(argv) == 2:
            workspace = workspace_targets()
            partition(shards, workspace)
            for name in shards:
                print(f"{name}: {' '.join(cargo_args(shards, name, workspace))}")
        elif command == "args" and len(argv) == 3:
            print(" ".join(cargo_args(shards, argv[2], workspace_targets())))
        else:
            print(__doc__, file=sys.stderr)
            return 2
    except (ValueError, subprocess.CalledProcessError) as error:
        print(f"coverage-shards: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
