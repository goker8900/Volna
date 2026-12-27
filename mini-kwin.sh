#!/bin/bash
set -eu
file="$HOME/.config/kwinrulesrc"
order=$(kreadconfig6 --file kwinrulesrc --group General --key Order)
case ",$order," in *,volna-mini,*) exit 0;; esac
if test -f "$file"; then cp -n "$file" "$file.before-volna-mini"; fi
rule() { kwriteconfig6 --file kwinrulesrc --group volna-mini --key "$1" "$2"; }
rule Description 'Volna Mini'
rule wmclass '(?i)^(local\.volna\.player|volna)$'
rule wmclassmatch 3
rule title 'Volna Mini'
rule titlematch 1
rule types 1
rule above true
rule aboverule 2
kwriteconfig6 --file kwinrulesrc --group General --key Order "${order:+$order,}volna-mini"
qdbus6 org.kde.KWin /KWin reconfigure
