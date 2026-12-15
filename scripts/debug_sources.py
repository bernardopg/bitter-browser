"""A snapshot of a trusted web build. Never resolve URLs against the host filesystem."""

import base64
import json
import os
import posixpath
import re
import stat
from pathlib import Path
from urllib.parse import unquote, urlsplit

import sourcemap


class Sources:
    def __init__(self, path, previous=None):
        self.app = path.is_dir()
        self.files = {}
        self.stats = {}
        self.scripts = frozenset()
        if self.app:
            # Reopen relative to directory descriptors on every rebuild.
            # An editor can atomically replace files or directories with links.
            total = 0
            for directory, dirs, files, fd in os.fwalk(path, follow_symlinks=False):
                dirs[:] = [
                    d for d in dirs if not d.startswith(".") and d != "node_modules"
                ]
                for file in files:
                    if file.startswith("."):
                        continue
                    meta = os.stat(file, dir_fd=fd, follow_symlinks=False)
                    if not stat.S_ISREG(meta.st_mode):
                        continue
                    total += meta.st_size
                    if total > 128 << 20 or len(self.files) >= 5000:
                        raise ValueError(
                            "Supply only a web build (128 MiB, 5000 files maximum)"
                        )
                    key = (Path(directory) / file).relative_to(path).as_posix()
                    self.stats[key] = (
                        meta.st_ino,
                        meta.st_mtime_ns,
                        meta.st_ctime_ns,
                        meta.st_size,
                    )
                    if previous and previous.stats.get(key) == self.stats[key]:
                        self.files[key] = previous.files[key]
                    else:
                        with os.fdopen(
                            os.open(
                                file,
                                os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK,
                                dir_fd=fd,
                            ),
                            "rb",
                        ) as stream:
                            data = stream.read(meta.st_size + 1)
                            if len(data) != meta.st_size:
                                raise OSError("Build changed while reading")
                            self.files[key] = data
            if "index.html" not in self.files:
                raise ValueError("Expected index.html in the build directory")
            if previous and previous.stats == self.stats:
                self.__dict__.update(previous.__dict__)
                return
        else:
            if previous:
                raise ValueError("Missing build directory")
            self.files = {
                "input.js": path.read_bytes(),
                "index.html": b"<title>Bitter debugger</title>",
            }
        self.index()

    @classmethod
    def of(cls, files, scripts=()):
        """Index files fetched from a page, keyed by their URL paths.

        `scripts` names files the page ran as JavaScript whatever their
        extension: a dev server such as Vite serves `main.ts` as code."""
        self = cls.__new__(cls)
        self.app = True
        self.files = files
        self.stats = {}
        self.scripts = frozenset(scripts)
        self.index()
        return self

    def index(self):
        self.lines = {}
        self.maps = {}
        self.positions = {}
        self.warnings = []
        for name, data in self.files.items():
            code = name in self.scripts or name.endswith((".js", ".mjs"))
            if code or name.endswith((".ts", ".tsx", ".jsx", ".html")):
                self.lines[name] = data.decode(
                    "utf-8-sig", errors="replace"
                ).splitlines()
            if code:
                refs = re.findall(rb"//[#@]\s*sourceMappingURL=([^\s]+)", data)
                if refs:
                    try:
                        self.load_map(name, refs[-1].decode())
                    except (
                        sourcemap.SourceMapDecodeError,
                        ValueError,
                        KeyError,
                        IndexError,
                        AttributeError,
                        TypeError,
                    ) as error:
                        self.warnings.append(f"{name}: {error}")

    def load_map(self, name, ref):
        base = posixpath.dirname(name)
        if ref.startswith("data:"):
            header, payload = ref.split(",", 1)
            raw = (
                base64.b64decode(payload)
                if header.endswith(";base64")
                else unquote(payload)
            )
        else:
            key = posixpath.normpath(
                posixpath.join(base, unquote(urlsplit(ref).path))
            ).lstrip("/")
            raw = self.files[key]
            base = posixpath.dirname(key)
        doc = json.loads(raw)
        if doc["version"] != 3 or "sections" in doc:
            raise ValueError("Expected a flat v3 source map")
        root = doc.pop("sourceRoot", "") or ""
        originals = {}
        contents = doc.get("sourcesContent") or []
        for i, src in enumerate(doc["sources"]):
            key = posixpath.normpath(posixpath.join(base, root, src)).lstrip("/")
            # Namespace originals by bundle to avoid collisions between chunks.
            original = f"{name}::{key}"
            originals[src] = original
            text = contents[i] if i < len(contents) else None
            if text is None and key in self.files:
                text = self.files[key].decode("utf-8-sig")
            if text is not None:
                self.lines[original] = text.splitlines()
        index = sourcemap.loads(json.dumps(doc))
        self.maps[name] = (index, originals)
        for token in index:
            if token.src in originals:
                self.positions.setdefault(
                    (originals[token.src], token.src_line + 1),
                    (name, token.dst_line, token.dst_col),
                )

    def position(self, source, line):
        if not 1 <= line <= len(self.lines.get(source, [])):
            raise ValueError("Unknown source or line")
        if "::" in source:
            if (source, line) not in self.positions:
                raise ValueError("No generated code for this source line")
            return self.positions[source, line]
        return source, line - 1, 0

    def frame(self, name, line, column):
        generated = {"source": name, "line": line + 1, "column": column + 1}
        if name in self.maps:
            index, originals = self.maps[name]
            try:
                token = index.lookup(line, column)
                if token and token.src in originals:
                    return {
                        "source": originals[token.src],
                        "line": token.src_line + 1,
                        "column": token.src_col + 1,
                        "generated": generated,
                    }
            except (KeyError, IndexError):
                pass
        return generated
