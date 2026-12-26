"""Writes the Reference section of every plugin README from its manifest.

`plugin.json` is the truth about what a plugin takes and gives. This program turns it into tables, so the README
cannot disagree with it. Run it after a change to a manifest:

    python tools/plugin-docs/plugin_docs.py           # rewrites the READMEs
    python tools/plugin-docs/plugin_docs.py --check   # fails when a README is out of date

`option_lists.json` sorts the long lists of choices (the COCO classes, the AudioSet sounds, the languages) into
groups. The program fails when a group list and the manifest do not hold exactly the same names.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
START = "<!-- reference:start (written by tools/plugin-docs/plugin_docs.py from plugin.json; do not edit) -->"
END = "<!-- reference:end -->"
EXAMPLE_START = "<!-- example:start -->"
EXAMPLE_END = "<!-- example:end -->"
STORED_FILE = {"blob", "mime", "path", "bytes"}
DEVICE = {"device", "name", "fallback"}
LONG_LIST = 12


def text(value: str) -> str:
    """Makes `value` safe inside a cell of a Markdown table."""
    return value.replace("|", "\\|").replace("\n", " ").strip()


def code(value: object) -> str:
    """Shows a JSON value as code, a text without its quotes."""
    return f"`{value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)}`"


def type_of(schema: dict) -> str:
    """Says in words which kind of value a schema takes, with its limits."""
    properties = set(schema.get("properties", {}))
    if properties == STORED_FILE:
        return "stored file"
    kinds = schema.get("type", "any value")
    kinds = [kinds] if isinstance(kinds, str) else [kind for kind in kinds if kind != "null"]
    names = {"array": "list", "boolean": "true or false", "string": "text", "integer": "whole number"}
    if set(kinds) == {"object", "string"}:
        words = "file or path"
    else:
        words = " or ".join(names.get(kind, kind) for kind in kinds)
    choices = [choice for choice in schema.get("enum", []) if choice is not None]
    if len(choices) > LONG_LIST:
        words = f"one of {len(choices)} names"
    elif choices:
        words = ", ".join(code(choice) for choice in choices)
    low, high = schema.get("minimum"), schema.get("maximum")
    if low is not None and high is not None:
        words += f", {low} to {high}"
    elif low is not None and low != 0:
        words += f", {low} or more"
    items = schema.get("items")
    if isinstance(items, dict) and kinds == ["array"]:
        inner = [choice for choice in items.get("enum", []) if choice is not None]
        if len(inner) > LONG_LIST:
            words = f"list of names, from {len(inner)}"
        elif inner:
            words = "list of " + ", ".join(code(choice) for choice in inner)
        elif items.get("type") == "object":
            words = "list of objects"
        elif items.get("type") == "string":
            words = "list of texts"
        if "maxItems" in schema:
            words += f", at most {schema['maxItems']}"
    if "null" in (schema.get("type") if isinstance(schema.get("type"), list) else []):
        words += ", or null"
    return words


def description_of(schema: dict) -> str:
    """The description of a field without the default, which has a column of its own."""
    words = schema.get("description") or schema.get("title") or ""
    return text(re.sub(r" \(default [^()]*\)", "", words))


def input_rows(schema: dict) -> list[str]:
    """One table row for each input, and for each field of the objects an input list holds."""
    rows = []
    for name, field in schema.get("properties", {}).items():
        needed = "**required**" if name in schema.get("required", []) else ""
        default = code(field["default"]) if field.get("default") not in (None, []) else needed
        rows.append(f"| `{name}` | {type_of(field)} | {default} | {description_of(field)} |")
        items = field.get("items")
        if isinstance(items, dict):
            for part, inner in items.get("properties", {}).items():
                need = "**required**" if part in items.get("required", []) else ""
                rows.append(f"| `{name}[].{part}` | {type_of(inner)} | {need} | {description_of(inner)} |")
    return rows


def output_rows(schema: dict, prefix: str = "") -> list[str]:
    """One table row for each field of a result, the fields inside it under its own name."""
    rows = []
    for name, field in schema.get("properties", {}).items():
        path = f"{prefix}{name}"
        rows.append(f"| `{path}` | {type_of(field)} | {description_of(field)} |")
        inside = set(field.get("properties", {}))
        if inside and inside not in (STORED_FILE, DEVICE):
            rows += output_rows(field, f"{path}.")
        if isinstance(field.get("items"), dict):
            rows += output_rows(field["items"], f"{path}[].")
    return rows


def choices_of(manifest: dict) -> dict[str, list[str]]:
    """Every long list of choices of a plugin's inputs, by the name of the input."""
    found: dict[str, list[str]] = {}
    for action in manifest["actions"].values():
        for name, field in action.get("inputs", {}).get("properties", {}).items():
            items = field.get("items") if isinstance(field.get("items"), dict) else {}
            choices = field.get("enum") or items.get("enum") or []
            if len(choices) > LONG_LIST:
                found[name] = choices
    return found


def option_lists(name: str, manifest: dict, lists: dict) -> list[str]:
    """The sections that list every choice of the long lists, in groups.

    Raises:
        ValueError: when a long list has no groups, or its groups do not hold exactly the names of the manifest.
    """
    lines = []
    plugin = lists["plugins"].get(name, {})
    for field, choices in choices_of(manifest).items():
        entry = lists["shared"][plugin[field]] if field in plugin else None
        if entry is None:
            raise ValueError(f"{name}: option_lists.json has no groups for {field}")
        grouped = [choice for group in entry["groups"].values() for choice in group]
        if sorted(grouped) != sorted(choices):
            missing = sorted(set(choices) ^ set(grouped))
            raise ValueError(f"{name}: the groups of {field} and the manifest differ: {missing[:10]}")
        lines += ["", f"### {entry['title']}", "", entry["lead"], "", "| Group | Names |", "|---|---|"]
        names = entry.get("names", {})
        for group, members in entry["groups"].items():
            shown = ", ".join(f"`{member}`" + (f" {names[member]}" if member in names else "") for member in members)
            lines.append(f"| {group} | {shown} |")
    for extra in lists["extra"].get(name, []):
        lines += ["", f"### {extra['title']}", "", *extra["lines"]]
    return lines


def wants_of(action: dict) -> str:
    """Says what loomgic decodes for an action, from its `wants`."""
    said = []
    for name, want in action.get("wants", {}).items():
        if want.get("media") == "audio":
            rate = want.get("sampleRate")
            channels = {1: "one channel", 2: "two channels"}.get(want.get("channels"), "")
            parts = [part for part in (f"sound at {rate} Hz" if rate else "sound", channels) if part]
        else:
            colour = "grey pictures" if want.get("format") == "gray8" else "colour pictures"
            every = want.get("everyMs")
            parts = [colour]
            if want.get("width"):
                parts.append(f"{want['width']} pixels wide")
            parts.append(f"one every {every} ms" if every else f"up to {want['maxFps']} a second" if want.get("maxFps") else "every picture")
        said.append(f"`{name}`: {', '.join(parts)}")
    return "; ".join(said)


def reference(name: str, manifest: dict, lists: dict) -> str:
    """The whole Reference section of a plugin, in Markdown."""
    lines = [START, "", "## Reference", ""]
    needs = manifest.get("requirements", {})
    facts = [("Version", manifest["version"])]
    if manifest.get("platforms"):
        facts.append(("Runs on", ", ".join(manifest["platforms"])))
    if needs.get("memoryMb"):
        facts.append(("Memory", f"about {needs['memoryMb']} MB"))
    if manifest.get("requires"):
        facts.append(("Needs the plugins", ", ".join(f"[{other}](../{other}) {version}" for other, version in manifest["requires"].items())))
    hosts = manifest.get("permissions", {}).get("network")
    facts.append(("Network", f"only to download its models, from {', '.join(hosts)}" if hosts else "none of its own"))
    if manifest.get("timeoutSeconds"):
        facts.append(("Longest call", f"{manifest['timeoutSeconds'] // 60} minutes"))
    lines += ["| | |", "|---|---|", *(f"| {key} | {value} |" for key, value in facts)]
    for action_name, action in manifest["actions"].items():
        lines += ["", f"### `{name}.{action_name}`", "", action.get("description", action.get("title", ""))]
        if action.get("wants"):
            lines += ["", f"loomgic decodes for it: {wants_of(action)}."]
        rows = input_rows(action.get("inputs", {}))
        if rows:
            lines += ["", "**Input**", "", "| Name | Takes | Default | What it is |", "|---|---|---|---|", *rows]
        rows = output_rows(action.get("outputs", {}))
        if rows:
            lines += ["", "**Output**", "", "| Name | Gives | What it is |", "|---|---|---|", *rows]
        if action.get("failures"):
            lines += ["", "**Failures**", "", "| Code | When |", "|---|---|"]
            lines += [f"| `{failure['code']}` | {text(failure['description'])} |" for failure in action["failures"]]
    lines += option_lists(name, manifest, lists)
    return "\n".join([*lines, "", END])


def with_block(page: str, start: str, end: str, block: str) -> str:
    """Puts `block` in the place of the one between `start` and `end`, or at the end of the page."""
    if start in page:
        head, rest = page.split(start, 1)
        return head + block + (rest.split(end, 1)[1] if end in rest else rest)
    return page.rstrip() + "\n\n" + block + "\n"


def example(folder: Path) -> str:
    """The example flow of a plugin as a code block, or nothing when it has none."""
    flows = sorted((folder / "examples").glob("*.loom"))
    if not flows:
        return ""
    return f"{EXAMPLE_START}\n\n```json\n{flows[0].read_text(encoding='utf-8').strip()}\n```\n\n{EXAMPLE_END}"


def main() -> int:
    """Writes or checks every README. Returns the exit code."""
    check = "--check" in sys.argv[1:]
    lists = json.loads(Path(__file__).with_name("option_lists.json").read_text(encoding="utf-8"))
    stale = []
    for path in sorted((ROOT / "apps").glob("*/plugin.json")):
        manifest = json.loads(path.read_text(encoding="utf-8"))
        readme = path.with_name("README.md")
        page = readme.read_text(encoding="utf-8")
        new = with_block(page, START, END, reference(manifest["name"], manifest, lists))
        if EXAMPLE_START in new:
            new = with_block(new, EXAMPLE_START, EXAMPLE_END, example(path.parent))
        if new != page:
            stale.append(readme.relative_to(ROOT).as_posix())
            if not check:
                readme.write_text(new, encoding="utf-8", newline="\n")
    if stale and check:
        print("Out of date, run python tools/plugin-docs/plugin_docs.py:", *stale, sep="\n  ")
        return 1
    print(f"{len(stale)} README files written" if stale else "Every README agrees with its manifest")
    return 0


if __name__ == "__main__":
    sys.exit(main())
