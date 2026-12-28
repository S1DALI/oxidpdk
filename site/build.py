#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
"""Build the website into site/dist, with one page per file in site/locales.

    python3 site/build.py

Needs Python 3.11 or newer, and nothing else. Adding a language means adding a
file to site/locales: this script finds it, and needs no change.
"""

import re
import shutil
import sys
import tomllib
from pathlib import Path

SITE = Path(__file__).resolve().parent
DIST = SITE / "dist"
URL = "https://oxidpdk.dev/"
REFERENCE = "en"  # served at the root, and used for any missing text

TAG = re.compile(r"</?[a-zA-Z][^>]*>")
CODE = re.compile(r"[a-z]{2,3}(-[a-z0-9]+)*")


def load(path):
    """Return a language's own name and its texts, as {"section.key": text}."""
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (tomllib.TOMLDecodeError, UnicodeDecodeError) as error:
        sys.exit(f"{path.name}: {error}")
    name = data.pop("language", None)
    if not isinstance(name, str) or not name.strip():
        sys.exit(f'{path.name}: start the file with language = "..."')
    texts = {}
    for section, entries in data.items():
        if not isinstance(entries, dict):
            sys.exit(f"{path.name}: {section} is outside of a [section]")
        for key, text in entries.items():
            if not isinstance(text, str) or not text.strip():
                sys.exit(f"{path.name}: {section}.{key} must be a non-empty text")
            texts[f"{section}.{key}"] = text
    return name, texts


def well_nested(tags):
    """Tell whether every opening tag is closed, in the right order."""
    still_open = []
    for tag in tags:
        if not tag.startswith("</"):
            still_open.append(re.match(r"<(\w+)", tag)[1])
        elif not still_open or still_open.pop() != tag[2:-1]:
            return False
    return not still_open


def check(code, texts, reference):
    """Return the mistakes in a translation."""
    errors = []
    for key, text in texts.items():
        if key not in reference:
            errors.append(f"{code}.toml: {key} does not exist in {REFERENCE}.toml")
            continue
        # A translation may move the tags of the English text, but not change
        # them: links keep their address, and no other HTML can get in.
        tags = TAG.findall(text)
        if sorted(tags) != sorted(TAG.findall(reference[key])) or not well_nested(tags):
            errors.append(f"{code}.toml: {key} must keep the HTML tags of the English text")
    return errors


def escape(text):
    """Escape everything but tags and entities such as &nbsp;."""

    def plain(part):
        part = re.sub(r"&(?!\w+;|#\d+;)", "&amp;", part)
        return part.replace("<", "&lt;").replace(">", "&gt;").replace('"', "&quot;")

    parts = re.split(f"({TAG.pattern})", text)
    return "".join(part if i % 2 else plain(part) for i, part in enumerate(parts))


def folder(code):
    return "" if code == REFERENCE else f"{code}/"


def language_menu(current, languages, label):
    root = "../" if folder(current) else "./"
    items = ""
    for code, (name, _) in languages.items():
        mark = ' aria-current="page"' if code == current else ""
        href = root + folder(code)
        items += f'<li><a href="{href}" lang="{code}" hreflang="{code}"{mark}>{escape(name)}</a></li>'
    name = escape(languages[current][0])
    return (
        f'<details class="lang"><summary aria-label="{label}: {name}">{name}</summary>'
        f"<ul>{items}</ul></details>"
    )


def main():
    languages = {path.stem: load(path) for path in sorted((SITE / "locales").glob("*.toml"))}
    if REFERENCE not in languages:
        sys.exit(f"site/locales/{REFERENCE}.toml is missing")
    reference = languages[REFERENCE][1]
    template = (SITE / "template.html").read_text(encoding="utf-8")
    placeholder = re.compile(r"\{\{([\w.]+)\}\}")
    used = {key for key in placeholder.findall(template) if not key.startswith("page.")}
    used.add("nav.language")  # used by language_menu

    errors = [f"{REFERENCE}.toml: {key} is missing" for key in sorted(used - reference.keys())]
    errors += [f"{REFERENCE}.toml: {key} is never used" for key in sorted(reference.keys() - used)]
    for code, (_, texts) in languages.items():
        if not CODE.fullmatch(code):
            errors.append(f"{code}.toml: name the file after a language code, such as pt-br.toml")
        errors += check(code, texts, reference)
    if errors:
        sys.exit("\n".join(errors))

    shutil.rmtree(DIST, ignore_errors=True)
    shutil.copytree(SITE / "assets", DIST / "assets")
    shutil.copy(SITE / "style.css", DIST)

    alternates = [(code, URL + folder(code)) for code in languages] + [("x-default", URL)]
    for code, (_, texts) in languages.items():
        values = {key: escape(text) for key, text in (reference | texts).items()}
        values |= {
            "page.lang": code,
            "page.url": URL + folder(code),
            "page.root": "../" if folder(code) else "",
            "page.alternates": "\n".join(
                f'<link rel="alternate" hreflang="{lang}" href="{url}">' for lang, url in alternates
            ),
            "page.languages": language_menu(code, languages, values["nav.language"]),
        }
        page = placeholder.sub(lambda match: values[match[1]], template)
        (DIST / folder(code)).mkdir(exist_ok=True)
        (DIST / folder(code) / "index.html").write_text(page, encoding="utf-8")

        missing = [key for key in reference if key not in texts]
        print(f"{code}: /{folder(code)}", end="")
        print(f" ({len(missing)} texts still in English: {', '.join(missing)})" if missing else "")


if __name__ == "__main__":
    main()
