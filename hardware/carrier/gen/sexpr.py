"""Minimal S-expression reader and writer for KiCad files.

KiCad stores schematics, symbol libraries and footprints as S-expressions. This module keeps
the difference between bare atoms (`Sym`) and quoted strings (`Str`), so a file can be read,
changed and written back without a change of meaning.
"""

from __future__ import annotations

from typing import Iterator, List, Union


class Sym(str):
    """A bare atom, for example `symbol`, `yes` or `1.27`."""


class Str(str):
    """A quoted string, for example `"Device:R"`."""


Node = Union[Sym, Str, "SList"]


class SList(List[Node]):
    """One parenthesised list. The first item is usually the keyword."""

    @property
    def head(self) -> str:
        """Returns the keyword of the list, or an empty string for an empty list."""
        if not self:
            return ""
        first = self[0]
        if isinstance(first, SList):
            return ""
        return str(first)

    def children(self, keyword: str) -> Iterator[SList]:
        """Yields the direct child lists that start with `keyword`."""
        for item in self:
            if isinstance(item, SList) and item.head == keyword:
                yield item

    def child(self, keyword: str) -> SList:
        """Returns the only direct child list with `keyword`. Raises if there is not exactly one."""
        found = list(self.children(keyword))
        if len(found) != 1:
            raise ValueError(f"expected one ({keyword} ...) in ({self.head} ...), found {len(found)}")
        return found[0]


class ParseError(ValueError):
    """The text is not a valid S-expression."""


def _tokens(text: str) -> Iterator[Union[str, Str]]:
    """Splits `text` into "(", ")", bare atoms (str) and quoted strings (Str)."""
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if c in " \t\r\n":
            i += 1
        elif c in "()":
            yield c
            i += 1
        elif c == '"':
            i += 1
            out: List[str] = []
            while True:
                if i >= n:
                    raise ParseError("unterminated string")
                c = text[i]
                if c == "\\":
                    if i + 1 >= n:
                        raise ParseError("backslash at end of input")
                    nxt = text[i + 1]
                    out.append({"n": "\n", "t": "\t", '"': '"', "\\": "\\"}.get(nxt, nxt))
                    i += 2
                elif c == '"':
                    i += 1
                    break
                else:
                    out.append(c)
                    i += 1
            yield Str("".join(out))
        else:
            j = i
            while j < n and text[j] not in ' \t\r\n()"':
                j += 1
            yield text[i:j]
            i = j


def parse(text: str) -> SList:
    """Parses one top-level list from `text`. Raises `ParseError` on bad input."""
    stack: List[SList] = []
    result: Union[SList, None] = None
    for tok in _tokens(text):
        if isinstance(tok, Str):
            if not stack:
                raise ParseError("string outside a list")
            stack[-1].append(tok)
        elif tok == "(":
            stack.append(SList())
        elif tok == ")":
            if not stack:
                raise ParseError("unbalanced ')'")
            done = stack.pop()
            if stack:
                stack[-1].append(done)
            elif result is None:
                result = done
            else:
                raise ParseError("more than one top-level list")
        else:
            if not stack:
                raise ParseError(f"atom {tok!r} outside a list")
            stack[-1].append(Sym(tok))
    if stack:
        raise ParseError("unbalanced '('")
    if result is None:
        raise ParseError("no list in input")
    return result


def _quote(s: str) -> str:
    """Returns `s` as a KiCad quoted string."""
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


def dump(node: Node, indent: int = 0) -> str:
    """Writes `node` as text. Lists that hold other lists go on separate lines."""
    if isinstance(node, Str):
        return _quote(node)
    if isinstance(node, Sym):
        return str(node)
    has_lists = any(isinstance(x, SList) for x in node)
    if not has_lists:
        return "(" + " ".join(dump(x) for x in node) + ")"
    pad = "\t" * (indent + 1)
    parts: List[str] = []
    line: List[str] = []
    for x in node:
        if isinstance(x, SList):
            if line:
                parts.append(" ".join(line))
                line = []
            parts.append("\n" + pad + dump(x, indent + 1))
        else:
            line.append(dump(x))
    if line:
        parts.append(" ".join(line))
    head = parts[0] if parts and not parts[0].startswith("\n") else ""
    rest = parts[1:] if head else parts
    return "(" + head + "".join(rest) + "\n" + "\t" * indent + ")"


def L(*items: Union[Node, str, int, float]) -> SList:
    """Builds a list. A plain `str` becomes a bare atom, numbers are written without trailing zeros."""
    out = SList()
    for it in items:
        if isinstance(it, (Sym, Str, SList)):
            out.append(it)
        elif isinstance(it, bool):
            out.append(Sym("yes" if it else "no"))
        elif isinstance(it, (int, float)):
            out.append(Sym(num(it)))
        else:
            out.append(Sym(it))
    return out


def num(v: Union[int, float]) -> str:
    """Formats a coordinate in mm: at most 4 decimals, no trailing zeros."""
    s = f"{v:.4f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s
