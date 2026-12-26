# Says how to sign in to the RDP server that shows the desktop here, if there is one: hypr-rdp, whose settings hold it.
file="${XDG_CONFIG_HOME:-$HOME/.config}/hypr-rdp/config.toml"
[ -r "$file" ] || exit 0
of() { sed -n "s/^$1 *= *\"\(.*\)\" *\$/\1/p" "$file" | head -n 1; }
word=$(of password) from=$(of password_file) port=$(of bind)
[ -n "$word" ] || { [ -n "$from" ] && word=$(head -n 1 "$from"); }
port=${port##*:}
[ -n "$word" ] && ss -Hltn 2>/dev/null | awk '{print $4}' | grep -q ":${port:=3389}\$" || exit 0
printf 'port|%s\nuser|%s\nword|%s\n' "$port" "$(of username)" "$word"
