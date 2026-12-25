"GMEOW Pydantic v2 models: one model per compiled SHACL shape, with SHACL-derived Field constraints and a class-owned model_json_schema() hook onto the shared compiled $defs."
from __future__ import annotations

import math
from datetime import date, datetime, time
from enum import StrEnum
from fractions import Fraction
from collections.abc import Callable
from typing import Annotated, Any, ClassVar, ForwardRef, Literal, Never, TypeAlias, cast

from pydantic import (
    BaseModel,
    BeforeValidator,
    ConfigDict,
    Field,
    RootModel,
    StrictBool,
    StrictFloat,
    StrictInt,
    StrictStr,
    TypeAdapter,
    ValidationError,
)
from typing_extensions import NotRequired, Required, TypedDict


class PurrdfBaseModel(BaseModel):
    model_config = ConfigDict(
        populate_by_name=False,
    )


def _purrdf_temporal_input(value: Any) -> Any:
    if not isinstance(value, str):
        raise ValueError("temporal values require a JSON string carrier")
    return value


def _purrdf_json_key(value: Any) -> Any:
    if isinstance(value, bool):
        return ("boolean", value)
    if isinstance(value, (int, float)):
        if isinstance(value, float) and not math.isfinite(value):
            return ("number", repr(value))
        return ("number", Fraction(value))
    if isinstance(value, str):
        return ("string", value)
    if value is None:
        return ("null",)
    if isinstance(value, (list, tuple)):
        return ("array", tuple(_purrdf_json_key(item) for item in value))
    if isinstance(value, dict):
        return (
            "object",
            tuple(sorted((str(key), _purrdf_json_key(item)) for key, item in value.items())),
        )
    return ("other", repr(value))


def _purrdf_unique_items(value: Any) -> Any:
    if isinstance(value, list):
        seen: set[Any] = set()
        for item in value:
            key = _purrdf_json_key(item)
            if key in seen:
                raise ValueError("array items must be unique (JSON Schema uniqueItems)")
            seen.add(key)
    return value


_PURRDF_PATTERNS: dict[str, Any] = {}


def _purrdf_pattern_matches(pattern: str, value: str) -> bool:
    adapter = _PURRDF_PATTERNS.get(pattern)
    if adapter is None:
        adapter = TypeAdapter(Annotated[str, Field(pattern=pattern)])
        _PURRDF_PATTERNS[pattern] = adapter
    try:
        adapter.validate_python(value)
    except ValidationError:
        return False
    return True


def _purrdf_is_number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _purrdf_has_type(kind: str, value: Any) -> bool:
    if kind == "null":
        return value is None
    if kind == "boolean":
        return isinstance(value, bool)
    if kind == "number":
        return _purrdf_is_number(value)
    if kind == "integer":
        return _purrdf_is_number(value) and Fraction(value).denominator == 1
    if kind == "string":
        return isinstance(value, str)
    if kind == "array":
        return isinstance(value, list)
    if kind == "object":
        return isinstance(value, dict)
    return False


def _purrdf_matches(schema: Any, value: Any, defs: Any) -> bool:
    if schema is True:
        return True
    if schema is False:
        return False
    for keyword, argument in schema.items():
        if keyword == "$ref":
            if not _purrdf_matches(defs[argument.rsplit("/", 1)[1]], value, defs):
                return False
        elif keyword == "type":
            kinds = argument if isinstance(argument, list) else [argument]
            if not any(_purrdf_has_type(kind, value) for kind in kinds):
                return False
        elif keyword == "const":
            if _purrdf_json_key(value) != _purrdf_json_key(argument):
                return False
        elif keyword == "enum":
            if all(_purrdf_json_key(value) != _purrdf_json_key(item) for item in argument):
                return False
        elif keyword == "not":
            if _purrdf_matches(argument, value, defs):
                return False
        elif keyword == "allOf":
            if not all(_purrdf_matches(branch, value, defs) for branch in argument):
                return False
        elif keyword == "anyOf":
            if not any(_purrdf_matches(branch, value, defs) for branch in argument):
                return False
        elif keyword == "oneOf":
            if sum(1 for branch in argument if _purrdf_matches(branch, value, defs)) != 1:
                return False
        elif keyword == "if":
            branch = schema.get("then", True) if _purrdf_matches(argument, value, defs) else schema.get("else", True)
            if not _purrdf_matches(branch, value, defs):
                return False
        elif keyword in ("then", "else"):
            continue
        elif isinstance(value, dict):
            if keyword == "properties":
                for name, child in argument.items():
                    if name in value and not _purrdf_matches(child, value[name], defs):
                        return False
            elif keyword == "required":
                if any(name not in value for name in argument):
                    return False
            elif keyword == "additionalProperties":
                named = schema.get("properties", {})
                for name, child in value.items():
                    if name not in named and not _purrdf_matches(argument, child, defs):
                        return False
            elif keyword == "minProperties":
                if len(value) < argument:
                    return False
            elif keyword == "maxProperties":
                if len(value) > argument:
                    return False
        elif isinstance(value, list):
            if keyword == "items":
                start = len(schema.get("prefixItems", []))
                if not all(_purrdf_matches(argument, item, defs) for item in value[start:]):
                    return False
            elif keyword == "prefixItems":
                if not all(_purrdf_matches(child, item, defs) for child, item in zip(argument, value)):
                    return False
            elif keyword == "minItems":
                if len(value) < argument:
                    return False
            elif keyword == "maxItems":
                if len(value) > argument:
                    return False
            elif keyword == "uniqueItems":
                if argument and len({_purrdf_json_key(item) for item in value}) != len(value):
                    return False
            elif keyword == "contains":
                count = sum(1 for item in value if _purrdf_matches(argument, item, defs))
                if count < schema.get("minContains", 1) or count > schema.get("maxContains", count):
                    return False
        elif isinstance(value, str):
            if keyword == "pattern":
                if not _purrdf_pattern_matches(argument, value):
                    return False
            elif keyword == "minLength":
                if len(value) < argument:
                    return False
            elif keyword == "maxLength":
                if len(value) > argument:
                    return False
        elif _purrdf_is_number(value):
            number = Fraction(value)
            if keyword == "minimum" and number < Fraction(argument):
                return False
            if keyword == "maximum" and number > Fraction(argument):
                return False
            if keyword == "exclusiveMinimum" and number <= Fraction(argument):
                return False
            if keyword == "exclusiveMaximum" and number >= Fraction(argument):
                return False
            if keyword == "multipleOf" and (number / Fraction(argument)).denominator != 1:
                return False
    return True


def _purrdf_rejects(schema: Any, defs: Any) -> Callable[[Any], Any]:
    def reject(value: Any) -> Any:
        if _purrdf_matches(schema, value, defs):
            raise ValueError("the value matches a schema it must not (JSON Schema not)")
        return value

    return reject


def _purrdf_requires(schema: Any, defs: Any) -> Callable[[Any], Any]:
    def require(value: Any) -> Any:
        if not _purrdf_matches(schema, value, defs):
            raise ValueError(
                "the value does not match a schema it must (JSON Schema allOf, oneOf or contains)"
            )
        return value

    return require


_PURRDF_RUNTIME_TYPES: dict[str, Any] = {
    "PurrdfBaseModel": PurrdfBaseModel,
    "Annotated": Annotated,
    "Any": Any,
    "BeforeValidator": BeforeValidator,
    "ClassVar": ClassVar,
    "ConfigDict": ConfigDict,
    "Field": Field,
    "ForwardRef": ForwardRef,
    "Literal": Literal,
    "Never": Never,
    "NotRequired": NotRequired,
    "Required": Required,
    "RootModel": RootModel,
    "StrEnum": StrEnum,
    "StrictBool": StrictBool,
    "StrictFloat": StrictFloat,
    "StrictInt": StrictInt,
    "StrictStr": StrictStr,
    "TypeAlias": TypeAlias,
    "TypedDict": TypedDict,
    "_purrdf_rejects": _purrdf_rejects,
    "_purrdf_requires": _purrdf_requires,
    "_purrdf_temporal_input": _purrdf_temporal_input,
    "_purrdf_unique_items": _purrdf_unique_items,
    "cast": cast,
    "date": date,
    "datetime": datetime,
    "time": time,
}

__all__ = (
    "PurrdfBaseModel",
    "Annotated",
    "Any",
    "BeforeValidator",
    "ClassVar",
    "ConfigDict",
    "Field",
    "ForwardRef",
    "Literal",
    "Never",
    "NotRequired",
    "Required",
    "RootModel",
    "StrEnum",
    "StrictBool",
    "StrictFloat",
    "StrictInt",
    "StrictStr",
    "TypeAlias",
    "TypedDict",
    "_purrdf_rejects",
    "_purrdf_requires",
    "_purrdf_temporal_input",
    "_purrdf_unique_items",
    "cast",
    "date",
    "datetime",
    "time",
    "_PURRDF_RUNTIME_TYPES",
)
