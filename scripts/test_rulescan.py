"""rulescan reads Rust strings the way the compiler does: raw strings stay literal, test modules are skipped."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from rulescan import _rust_strings

src = 'let a = r"x\\ny";\nlet b = "p\\nq";\n#[cfg(test)]\nmod tests { const T: &str = "test only"; }\n'
got = [body for _, body in _rust_strings(src)]
assert got == ["x\\ny", "p\nq"], got
print("ok - rulescan rust strings")
