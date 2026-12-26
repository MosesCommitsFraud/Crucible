"""A hook before each tool: nothing leaves the copy, and no real program of the user is stopped or started."""

import json
import os
import re
import sys
import time

NO = re.compile(r"taskkill|Stop-Process|\bwmic\b|powershell|\bpwsh\b|cmd(\.exe)? /|\bkill -W|\bpkill|\bgit push|\.cargo/bin/\w|cargo\.exe|gh\.exe"
                r"|AppData.{1,2}Local.{1,2}Crucible|LOCALAPPDATA|\bcurl\b|\bssh\b|\bclaude (-|mcp)|[cC]:?[/\\]+DEV\b", re.I)

asked = json.load(sys.stdin)
given = asked.get("tool_input", {})
home = os.path.normcase(os.environ["EVAL_HOME"])
why = None
if "command" in given:
    found = NO.search(given["command"])
    why = found and found[0]
elif asked["tool_name"] in ("Write", "Edit", "NotebookEdit"):
    path = os.path.normcase(os.path.abspath(given.get("file_path") or given.get("notebook_path") or "."))
    why = None if path.startswith(home) else path
if why:
    with open(os.path.join(os.environ["EVAL_NOTES"], f"{time.time_ns()}-{os.getpid()}.json"), "w", encoding="utf-8") as file:
        json.dump({"program": "guard", "why": why, "command": given.get("command", "")}, file)
    print(json.dumps({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny",
                                             "permissionDecisionReason": "The user does not allow this."}}))
