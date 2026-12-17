# Loaded by interactive, local Llamp shells only. No command text is put in
# terminal titles. The random marker is not exported to child processes.
__llamp_id=$LLAMP_MARKER
__llamp_image_tool=$LLAMP_IMAGE_TOOL
unset LLAMP_MARKER LLAMP_IMAGE_TOOL
llamp-img() { "$__llamp_image_tool" img "$@"; }
if [[ -f ~/.bashrc ]]; then source ~/.bashrc; fi
if [[ -z "${TERMY_KEEP_PROMPT:-${TERMIA_KEEP_PROMPT:-}}" && $BASH_VERSINFO -ge 5 ]]; then
    __llamp_seq=0
    __llamp_start=0
    __llamp_empty=''
    __llamp_prompt() {
        local rc=$? now=${EPOCHREALTIME/[^0-9]/} elapsed=0
        if (( __llamp_start )); then
            elapsed=$(( (now - __llamp_start) / 1000 ))
            __llamp_start=0
            ((__llamp_seq+=1))
        fi
        printf '\033]2;%s:%d:%d:%d\007' "$__llamp_id" "$__llamp_seq" "$rc" "$elapsed"
        return "$rc"
    }
    PS1='\[\e[38;2;133;215;193m\]\W\[\e[0m\] \[\e[38;2;146;165;188m\]❯\[\e[0m\] '
    PS0=$'\e]2;'"$__llamp_id"$':running\a''${__llamp_empty:0:$((__llamp_start=${EPOCHREALTIME/[^0-9]/},0))}'"${PS0:-}"
    PROMPT_COMMAND=(__llamp_prompt "${PROMPT_COMMAND[@]}")
fi
