__evidence_complete() {
    local current="${COMP_WORDS[COMP_CWORD]}" cmd="" sub="" word i
    local directory=. end_options=false
    for ((i = 1; i < COMP_CWORD; i++)); do
        word=${COMP_WORDS[i]}
        if [[ $word == -- ]]; then end_options=true; continue; fi
        if $end_options; then continue; fi
        case $word in
            -C|--directory) ((i++)); directory=${COMP_WORDS[i]}; continue ;;
            --directory=*) directory=${word#*=}; continue ;;
            --color) ((i++)); continue ;;
            -*) continue ;;
        esac
        if [[ -z $cmd ]]; then
            cmd=$word
        elif [[ $cmd == config && -z $sub ]]; then
            sub=$word
        fi
    done
    if [[ -n $cmd ]] && ! command evidence --list-cmds=builtins | grep -Fxq -- "$cmd"; then
        if declare -F -- "_evidence_$cmd" >/dev/null; then
            "_evidence_$cmd"
        fi
        return
    fi

    local -a command_path=()
    [[ -z $cmd ]] || command_path+=("$cmd")
    [[ -z $sub ]] || command_path+=("$sub")
    if $end_options; then
        __evidence_complete_paths -f
        return
    fi
    case ${COMP_WORDS[COMP_CWORD-1]} in
        -C|--directory) __evidence_complete_paths -d; return ;;
        --color) __evidence_complete_lines printf '%s\n' auto always never; return ;;
    esac
    if [[ $current == -* ]]; then
        __evidence_complete_lines command evidence "${command_path[@]}" --completion-helper
    elif [[ -z $cmd || ( $cmd == config && -z $sub ) ]]; then
        __evidence_complete_lines command evidence "${command_path[@]}" --list-cmds
    elif [[ $cmd == init || $cmd == update ]]; then
        __evidence_complete_paths -f
    fi
}

__evidence_complete_lines() {
    local candidate current="${COMP_WORDS[COMP_CWORD]}"
    while IFS= read -r candidate; do
        if [[ $candidate == "$current"* ]]; then
            COMPREPLY+=("$candidate")
        fi
    done < <("$@")
}

__evidence_complete_paths() {
    compopt -o filenames 2>/dev/null || :
    local candidate
    while IFS= read -r candidate; do
        COMPREPLY+=("$candidate")
    done < <(cd -- "$directory" && compgen "$1" -- "${COMP_WORDS[COMP_CWORD]}")
}

complete -F __evidence_complete evidence
