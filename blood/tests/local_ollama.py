"""Behaves like Ollama for local.py."""
import os

os.environ["STAND_IN_IS"] = "ollama"
path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "local_side.py")
exec(compile(open(path, encoding="utf-8").read(), path, "exec"))
