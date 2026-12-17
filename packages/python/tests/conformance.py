# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
# SPDX-License-Identifier: AGPL-3.0-only

"""Off-gate conformance of the produced ``gmeow_models`` wheel.

Rust structural checks establish that the emitter's output parses; they do not
establish that the package imports or that a model agrees with the packed JSON
Schema. This check does, against the package the pipeline produced:

* ``--preflight`` (standard library only) refuses, with an actionable message, when
  the produced package or packed schema is absent or stale. It never produces anything.
* the default run imports the installed ``gmeow_models`` wheel and checks that
  ``__version__`` equals the ontology's version annotation, that every exported
  model's ``model_json_schema()`` agrees with the packed schema ``$defs``, and that
  every ontology model carries its ``iri``, ``curie`` and ``definitionDigest``.

Run it through ``make maint-pydantic-conformance``.
"""

from __future__ import annotations

import argparse
import ast
import importlib
import json
import re
import sys
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parents[3]
PACKAGE = REPO / "packages" / "python" / "gmeow_models"
SCHEMA = REPO / "generated" / "schemas" / "gmeow.schema.json"
ONTOLOGY = REPO / "ontology" / "gmeow.ttl"
VERSION_ANNOTATION = re.compile(r'(?:owl|logic):versionInfo\s+"([^"]+)"')
SHARED_MODULE = "gmeow_models.schema_helpers"
REGENERATE = "run `make check` once to regenerate it, then retry"


def ontology_version() -> str:
    """The ontology's version annotation, the single source of the wheel version."""
    found = VERSION_ANNOTATION.findall(ONTOLOGY.read_text(encoding="utf-8"))
    if len(found) != 1:
        raise SystemExit(
            f"{ONTOLOGY} must carry exactly one version annotation; found {found!r}"
        )
    return found[0]


def stamped_version() -> str:
    """The ``__version__`` literal of the produced ``__about__.py``, read without importing."""
    tree = ast.parse((PACKAGE / "__about__.py").read_text(encoding="utf-8"))
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(
            isinstance(target, ast.Name) and target.id == "__version__"
            for target in node.targets
        ):
            return ast.literal_eval(node.value)
    raise SystemExit(f"{PACKAGE / '__about__.py'} binds no __version__; {REGENERATE}")


def preflight() -> None:
    """Refuse when the produced package or packed schema is absent or stale."""
    for required in (PACKAGE / "__init__.py", PACKAGE / "__about__.py", SCHEMA):
        if not required.is_file():
            raise SystemExit(f"missing produced file {required}; {REGENERATE}")
    if (PACKAGE / "models.py").exists():
        raise SystemExit(
            f"{PACKAGE / 'models.py'} is the retired flat layout, so the package is stale; {REGENERATE}"
        )
    expected, stamped = ontology_version(), stamped_version()
    if stamped != expected:
        raise SystemExit(
            f"stale package: __about__.py stamps {stamped!r}, the ontology says {expected!r}; {REGENERATE}"
        )


def identifier(key: str) -> str:
    """A schema ``$defs`` key as it appears in a generated Python identifier."""
    return re.sub(r"\W", "_", key)


def normalize(value: Any) -> Any:
    """Rewrite every ``$defs`` reference to its identifier form, so the packed schema and
    the live models are compared on structure rather than on identifier spelling."""
    if isinstance(value, dict):
        out = {key: normalize(child) for key, child in value.items()}
        reference = out.get("$ref")
        if isinstance(reference, str) and reference.startswith("#/$defs/"):
            out["$ref"] = "#/$defs/" + identifier(reference.removeprefix("#/$defs/"))
        if "$defs" in out:
            out["$defs"] = {
                identifier(key): child for key, child in out["$defs"].items()
            }
        return out
    if isinstance(value, list):
        return [normalize(child) for child in value]
    return value


def conform() -> int:
    """Import the installed package and compare it with the produced artifacts."""
    gmeow_models = importlib.import_module("gmeow_models")

    failures: list[str] = []
    expected = ontology_version()
    if gmeow_models.__version__ != expected:
        failures.append(
            f"__version__ {gmeow_models.__version__!r} != ontology version {expected!r}"
        )

    packed = normalize(json.loads(SCHEMA.read_text(encoding="utf-8")))["$defs"]
    models = [
        getattr(gmeow_models, name)
        for name in gmeow_models.__all__
        if hasattr(getattr(gmeow_models, name), "model_json_schema")
    ]
    if not models:
        failures.append("gmeow_models exports no model classes")

    for model in models:
        name = model.__name__
        live = normalize(model.model_json_schema())
        if name not in packed:
            failures.append(f"{name}: no packed $defs entry")
            continue
        body = {key: child for key, child in live.items() if key != "$defs"}
        if body != packed[name]:
            failures.append(
                f"{name}: model_json_schema() differs from the packed $defs entry"
            )
        if live.get("$defs") != packed:
            failures.append(
                f"{name}: model_json_schema() $defs differ from the packed schema"
            )

        extra = getattr(model, "model_config", {}).get("json_schema_extra") or {}
        if model.__module__ == SHARED_MODULE:
            if "sourceClass" in extra and "sourceArtifact" not in extra:
                failures.append(f"{name}: imported class lacks sourceArtifact")
            continue
        if not hasattr(model, "model_fields"):
            continue
        missing = [
            key for key in ("iri", "curie", "definitionDigest") if not extra.get(key)
        ]
        if missing:
            failures.append(f"{name}: json_schema_extra lacks {', '.join(missing)}")

    for failure in failures[:50]:
        print(f"FAIL {failure}", file=sys.stderr)
    if len(failures) > 50:
        print(f"... and {len(failures) - 50} more", file=sys.stderr)
    print(f"checked {len(models)} models: {len(failures)} failure(s)")
    return 1 if failures else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--preflight",
        action="store_true",
        help="refuse when the produced package is absent or stale",
    )
    args = parser.parse_args()
    if args.preflight:
        preflight()
        return 0
    return conform()


if __name__ == "__main__":
    raise SystemExit(main())
