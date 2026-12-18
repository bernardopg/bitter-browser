# bash completion for bitter-cli. Written by `bitter-cli agent completions bash`.
_bitter_cli() {
    local cur=${COMP_WORDS[COMP_CWORD]} command= options= words= i
    COMPREPLY=()
    if [[ ${COMP_WORDS[1]} != agent ]]; then
        if [[ $COMP_CWORD -eq 1 ]]; then
            COMPREPLY=($(compgen -W "agent --help --version" -- "$cur"))
        fi
        return
    fi
    for ((i = 2; i < COMP_CWORD; i++)); do
        case ${COMP_WORDS[i]} in
            --session) ((i++)) ;;
            -*) ;;
            *) command=${COMP_WORDS[i]}; break ;;
        esac
    done
    if [[ -z $command ]]; then
        COMPREPLY=($(compgen -W "start stop status sessions attach sign-ins state fetch mcp har completions man reference help tabs open select close goto back forward reload stop-loading workspace downloads wait snapshot extract read eval click fill select-option press screenshot type drag fill-form upload hover scroll pdf console network body block offline mock redirect rewrite headers throttle cookies set-cookie delete-cookie clear-cookies permissions perf memory audit video trace dialogs emulate --json --session --attached" -- "$cur"))
        return
    fi
    case $command in
        start) options="--headless --hosts --block-hosts --uploads --allow --yolo --profile --temporary --owner --timezone --scale"; words="" ;;
        stop) options=""; words="" ;;
        status) options=""; words="" ;;
        sessions) options=""; words="" ;;
        attach) options=""; words="" ;;
        sign-ins) options=""; words="" ;;
        state) options=""; words="save load" ;;
        fetch) options="--dump --max-chars --timeout-ms"; words="" ;;
        mcp) options="--read-only --caps --no-start --own --keep --exclusive --shared --prewarm --http --headless --hosts --block-hosts --uploads --allow --yolo --profile --temporary --owner --timezone --scale"; words="" ;;
        har) options="--output --tab"; words="" ;;
        completions) options=""; words="bash zsh fish" ;;
        man) options=""; words="" ;;
        reference) options=""; words="" ;;
        help) options=""; words="" ;;
        tabs) options=""; words="" ;;
        open) options="--background --workspace --timeout-ms"; words="" ;;
        select) options=""; words="" ;;
        close) options=""; words="" ;;
        goto) options="--tab --timeout-ms"; words="" ;;
        back) options="--tab --timeout-ms"; words="" ;;
        forward) options="--tab --timeout-ms"; words="" ;;
        reload) options="--tab --timeout-ms"; words="" ;;
        stop-loading) options="--tab"; words="" ;;
        workspace) options=""; words="main second third fourth fifth" ;;
        downloads) options="--cancel --to"; words="" ;;
        wait) options="--selector --text --script --network-idle --tab --timeout-ms"; words="" ;;
        snapshot) options="--tab --max-chars --offset"; words="" ;;
        extract) options="--tab"; words="" ;;
        read) options="--format --main --tab --max-chars --offset"; words="" ;;
        eval) options="--isolated --tab --timeout-ms"; words="" ;;
        click) options="--double --tab"; words="" ;;
        fill) options="--tab"; words="" ;;
        select-option) options="--tab"; words="" ;;
        press) options="--target --tab"; words="" ;;
        screenshot) options="--full-page --target --format --quality --tab --output"; words="" ;;
        type) options="--target --tab"; words="" ;;
        drag) options="--tab"; words="" ;;
        fill-form) options="--tab"; words="" ;;
        upload) options="--tab"; words="" ;;
        hover) options="--tab"; words="" ;;
        scroll) options="--target --dx --dy --tab"; words="" ;;
        pdf) options="--tab --output"; words="" ;;
        console) options="--clear --tab"; words="" ;;
        network) options="--headers --values --bodies --timing --clear --tab"; words="" ;;
        body) options="--tab --output"; words="" ;;
        block) options=""; words="" ;;
        offline) options=""; words="on off" ;;
        mock) options="--status --content-type --body --clear"; words="" ;;
        redirect) options="--clear"; words="" ;;
        rewrite) options="--method --body --clear"; words="" ;;
        headers) options="--clear"; words="" ;;
        throttle) options="--latency-ms --kbps"; words="" ;;
        cookies) options="--url --values"; words="" ;;
        set-cookie) options="--path --secure --http-only --max-age"; words="" ;;
        delete-cookie) options="--url"; words="" ;;
        clear-cookies) options=""; words="" ;;
        permissions) options="--allow --deny --hold --answer --clear"; words="" ;;
        perf) options="--reload --record --tab --timeout-ms"; words="" ;;
        memory) options=""; words="" ;;
        audit) options="--tab"; words="" ;;
        video) options="--fps --tab --output"; words="start stop" ;;
        trace) options="--output"; words="start stop" ;;
        dialogs) options="--accept --hold --answer --dismiss --text --clear"; words="" ;;
        emulate) options="--width --height --user-agent --color-scheme --scale --touch --reduced-motion --geolocation --languages"; words="" ;;
    esac
    if [[ $cur == -* ]]; then
        COMPREPLY=($(compgen -W "$options --json --session --attached" -- "$cur"))
    elif [[ -n $words ]]; then
        COMPREPLY=($(compgen -W "$words" -- "$cur"))
    else
        COMPREPLY=($(compgen -f -- "$cur"))
    fi
}
complete -F _bitter_cli bitter-cli
