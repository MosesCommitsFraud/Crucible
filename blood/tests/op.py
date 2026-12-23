"""Stands in the place of the program of 1Password. Which secrets there are is in the file that `STAND_IN_SECRETS` names."""
import json
import os
import re
import sys

args = [it for it in sys.argv[1:] if it != "--cache=false"]
kept = json.load(open(os.environ["STAND_IN_SECRETS"], encoding="utf-8"))
with open(os.environ["STAND_IN_SECRETS"] + ".asked", "a", encoding="utf-8") as file:
    file.write(" ".join(args[:2]) + "\n")
account = next(it.split("=", 1)[1] for it in args if it.startswith("--account="))


def read(path):
    if (found := kept.get(account, {}).get(path)) is None:
        sys.exit("[ERROR] could not read secret")
    return found


if args[0] == "read":
    sys.stdout.write(read(args[-1]))
elif args[0] == "inject":
    text = open(args[args.index("-i") + 1], encoding="utf-8").read()
    sys.stdout.write(re.sub(r"\{\{ (.*?) \}\}", lambda it: read(it.group(1)), text))
    sys.stdout.write("\n")
