#!/bin/sh
# Deterministic steps of feature.json: the pipeline, not an agent, decides which
# part comes next, when a part is done and whether the translations are complete.
set -u

first_line() {
    printf '%s\n' "$1" | head -n 1 | sed 's/[[:space:]]*$//'
}

# The last plan path the manager's reply mentions.
plan_file() {
    path=$(printf '%s\n' "$1" | grep -o '\.claude/plans/[^[:space:]`*"]*\.md' | tail -n 1)
    if [ -z "$path" ] || [ ! -s "$path" ]; then
        echo "The manager's reply names no existing plan file (expected a line like Plan: .claude/plans/name.md)."
        return 1
    fi
    printf '%s' "$path"
}

check_plan() {
    plan=$1
    if [ ! -s "$plan" ]; then
        echo "The plan file $plan is missing or empty."
        return 1
    fi
    awk '
        /^## / { section = $0; next }
        section == "## Acceptance criteria" && /^- / { criteria++ }
        section == "## Parts" && /^- / {
            if ($0 !~ /^- \[[ x]\] \[[0-9]+\] [^ ]/) {
                printf "Not a part header `- [ ] [N] title`: %s\n", $0
                errors++
                next
            }
            parts++
            number = $0
            sub(/^- \[[ x]\] \[/, "", number)
            sub(/\].*/, "", number)
            if (number + 0 != parts) {
                printf "Part [%s] should be [%d]: parts are numbered 1, 2, 3 in order.\n", number, parts
                errors++
            }
        }
        END {
            if (!criteria) { print "Missing a `## Acceptance criteria` section with at least one `- ` line."; errors++ }
            if (!parts) { print "Missing a `## Parts` section with at least one `- [ ] [N] title` line."; errors++ }
            if (errors) exit 1
            printf "The plan has %d acceptance criteria and %d parts.\n", criteria, parts
        }' "$plan"
}

next_part() {
    awk '
        /^## / { if (found) exit; in_parts = ($0 == "## Parts"); next }
        !in_parts { next }
        found && /^- / { exit }
        found { print; next }
        /^- \[ \] \[[0-9]+\] / { found = 1; print }
        END { exit found ? 0 : 1 }' "$1" || {
        echo "All parts are done."
        return 1
    }
}

mark_done() {
    plan=$1
    number=$(first_line "$2" | sed -n 's/^- \[[ x]\] \[\([0-9][0-9]*\)\] .*/\1/p')
    if [ -z "$number" ]; then
        echo "Cannot read the part number from: $(first_line "$2")"
        return 1
    fi
    sed -i "s/^- \[ \] \[$number\] /- [x] [$number] /" "$plan"
    if ! grep -q "^- \[x\] \[$number\] " "$plan"; then
        echo "Part [$number] is not in $plan."
        return 1
    fi
    echo "Part [$number] is done."
}

# Prints the untranslated and fuzzy entries of a .po file, one per line.
po_gaps() {
    awk '
        function unquote(text) { sub(/^[^"]*"/, "", text); sub(/"[[:space:]]*$/, "", text); return text }
        function close_form() { if (field == "str" && form == "") empty = 1 }
        function flush() {
            close_form()
            if (msgid != "" && !obsolete && (fuzzy || empty)) print (fuzzy ? "fuzzy" : "untranslated") ": " msgid
            msgid = ""; form = ""; field = ""; empty = 0; fuzzy = 0; obsolete = 0
        }
        /^[[:space:]]*$/ { flush(); next }
        /^#~/ { obsolete = 1; next }
        /^#,.*fuzzy/ { fuzzy = 1; next }
        /^#/ { next }
        /^msgctxt / { close_form(); field = "ctxt"; next }
        /^msgid_plural / { close_form(); field = "plural"; next }
        /^msgid / { close_form(); field = "id"; msgid = unquote($0); next }
        /^msgstr/ { close_form(); field = "str"; form = unquote($0); next }
        /^"/ {
            if (field == "id") msgid = msgid unquote($0)
            else if (field == "str") form = form unquote($0)
            next
        }
        END { flush() }' "$1"
}

translations() {
    if ! output=$({ make pot && make po; } 2>&1); then
        printf '%s\n' "$output" | tail -n 40
        echo "make pot / make po failed."
        return 1
    fi
    temporary=$(mktemp -d)
    { git diff --name-only HEAD -- src; git ls-files --others --exclude-standard -- src; } | sort -u |
        while read -r file; do
            if [ -f "$file" ] && grep -q 'gettext(' "$file" && ! grep -qxF "$file" po/POTFILES; then
                echo "$file calls gettext but is missing from po/POTFILES."
            fi
        done > "$temporary/problems"
    po_gaps po/uk.po | sort > "$temporary/now"
    git show HEAD:po/uk.po 2>/dev/null | po_gaps - | sort > "$temporary/before"
    comm -23 "$temporary/now" "$temporary/before" | sed 's|^|po/uk.po: |' >> "$temporary/problems"
    problems=$(cat "$temporary/problems")
    rm -r "$temporary"
    if [ -n "$problems" ]; then
        printf '%s\n' "$problems"
        echo "Add the files to po/POTFILES, translate the entries in po/uk.po (three plural forms for ngettext, no fuzzy marks), then run make pot and make po."
        return 1
    fi
    echo "Translations are complete."
}

command=${1:-}
[ $# -gt 0 ] && shift
case $command in
    plan-file) plan_file "$1" ;;
    check-plan) check_plan "$(first_line "$1")" ;;
    next-part) next_part "$(first_line "$1")" ;;
    mark-done) mark_done "$(first_line "$1")" "$2" ;;
    translations) translations ;;
    *)
        echo "usage: $0 plan-file TEXT | check-plan PLAN | next-part PLAN | mark-done PLAN PART | translations" >&2
        exit 2
        ;;
esac
