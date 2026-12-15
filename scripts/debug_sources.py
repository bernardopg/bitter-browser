"""A snapshot of a trusted web build. Never resolve URLs against the host filesystem."""

import base64
import json
import posixpath
import re
from urllib.parse import unquote, urlsplit

import sourcemap


class Sources:
    def __init__(self, path):
        self.app = path.is_dir()
        self.files = {}
        if self.app:
            total = 0
            for file in path.rglob("*"):
                name = file.relative_to(path)
                if any(p.startswith(".") or p == "node_modules" for p in name.parts):
                    continue
                if file.is_symlink() or not file.is_file():
                    continue
                total += file.stat().st_size
                if total > 128 << 20 or len(self.files) >= 5000:
                    raise ValueError(
                        "Supply only a web build (128 MiB, 5000 files maximum)"
                    )
                self.files[name.as_posix()] = file.read_bytes()
            if "index.html" not in self.files:
                raise ValueError("Expected index.html in the build directory")
        else:
            self.files = {
                "input.js": path.read_bytes(),
                "index.html": b"<title>Bitter debugger</title>",
            }
        self.lines = {}
        self.maps = {}
        self.positions = {}
        self.warnings = []
        for name, data in self.files.items():
            if name.endswith((".js", ".mjs", ".ts", ".tsx", ".jsx", ".html")):
                self.lines[name] = data.decode(
                    "utf-8-sig", errors="replace"
                ).splitlines()
            if name.endswith((".js", ".mjs")):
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
