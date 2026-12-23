"""Stands in the place of `gh` for guides.py: gh.py, which keeps its notes in a file and not in the folder of the others."""
import os

os.environ["STAND_IN_ASKED"] += "-gh"
path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "gh.py")
exec(compile(open(path, encoding="utf-8").read(), "gh.py", "exec"))
