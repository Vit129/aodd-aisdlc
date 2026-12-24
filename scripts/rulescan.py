"""Shared file set for the rule guard tests: markdown rule text plus str constants of hooks."""
import ast, pathlib, re

root = pathlib.Path(__file__).resolve().parent.parent
EXCLUDE = ("CHANGELOG.md", "code-index-out/", ".tmp/", ".kouen-worktrees/")
# Skills written by their own upstream installer (overwritten on update): not held to this repo's rule guards.
VENDORED = ("optional/rea/skills/reverse-engineer-anything/",)


def _ok(p):
    r = p.relative_to(root).as_posix()
    return p.is_file() and not any(e in r or r == e for e in EXCLUDE + VENDORED)


def markdown_files():
    pats = ["rules/**/*.md", "skills/**/*.md", "agents/*.md", "docs/*.md"]
    fs = [f for pat in pats for f in root.glob(pat)]
    fs += [root / n for n in ("README.md", "PRODUCT.md", "PROJECT_STRUCTURE.md", "ARCHITECTURE.md", "AGENTS.md")]
    return sorted({f for f in fs if _ok(f)})


def hook_files():
    # The hooks moved to Rust (hooks-rs/src); without it this set was empty and the guards checked nothing.
    pats = ("hooks/*.py", "optional/*/hooks/*.py", "hooks-rs/src/**/*.rs")
    return sorted(f for pat in pats for f in root.glob(pat)
                  if _ok(f) and not f.name.startswith("test_") and f.name != "tests.rs")


# Rust string literals: r#"..."#, r"...", "..." (escapes kept as written; a trailing \ joins lines).
# Char literals ('"', '\'') come first so a quote inside one does not open a string.
_RS_STR = re.compile(r"'(?:\\.|[^\\'\n])'|" r'r(#+)"(.*?)"\1|r"(.*?)"|"((?:[^"\\]|\\.)*)"', re.S)


def _rust_strings(text):
    # Unit tests inside a source file are not hook output; the convention keeps them in a trailing module.
    cut = re.search(r"^#\[cfg\(test\)\]", text, re.M)
    if cut:
        text = text[:cut.start()]
    out = []
    for m in _RS_STR.finditer(text):
        if m.group(0).startswith("'"):
            continue
        if m.group(4) is not None:  # only ordinary strings have escapes; raw strings are taken as written
            body = re.sub(r"\\\n\s*", "", m.group(4)).replace("\\n", "\n").replace('\\"', '"')
        else:
            body = m.group(2) if m.group(1) else m.group(3)
        if body is None:
            continue
        out.append((text.count("\n", 0, m.start()) + 1, body))
    return out


def hook_strings(path, docstrings=True):
    """(lineno, text) for each str constant in a hook; docstrings=False drops them (never sent to a model)."""
    if path.suffix == ".rs":
        return _rust_strings(path.read_text(encoding="utf-8"))
    try:
        tree = ast.parse(path.read_text(encoding="utf-8"))
    except SyntaxError:
        return []
    skip = set()
    if not docstrings:
        for n in ast.walk(tree):
            if isinstance(n, (ast.Module, ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)) and ast.get_docstring(n, clean=False) is not None:
                skip.add(id(n.body[0].value))
    return [(n.lineno, n.value) for n in ast.walk(tree)
            if isinstance(n, ast.Constant) and isinstance(n.value, str) and id(n) not in skip]


def text_units():
    """(relpath, lineno, text) for every line of markdown and every hook string constant (per line)."""
    out = []
    for f in markdown_files():
        rel = f.relative_to(root).as_posix()
        for i, line in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            out.append((rel, i, line))
    for f in hook_files():
        rel = f.relative_to(root).as_posix()
        for ln, s in hook_strings(f):
            for j, line in enumerate(s.splitlines()):
                out.append((rel, ln + j, line))
    return out


def norm_words(s):
    return re.sub(r"[^a-z0-9]+", " ", s.lower()).split()
