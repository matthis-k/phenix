# Hyprland 0.57 no longer installs its generated Fish file. Read command names
# and descriptions from this installed hyprctl instead of keeping a stale list.
function __phenix_hyprctl_commands
    command hyprctl --help 2>/dev/null | while read -l line
        set -l entry (string match -rg '^\s{4}([a-z][a-z0-9-]*)[^→]*→\s*(.+)$' -- "$line")
        if test (count $entry) -eq 2
            printf '%s\t%s\n' "$entry[1]" "$entry[2]"
        end
    end
end

function __phenix_hyprctl_needs_command
    set -l args (commandline -opc)
    set -e args[1]
    set -l skip 0
    for arg in $args
        if test $skip -eq 1
            set skip 0
            continue
        end
        switch $arg
            case -i --instance
                set skip 1
            case '-*'
                continue
            case '*'
                return 1
        end
    end
    test $skip -eq 0
end

complete -c hyprctl -f -n __phenix_hyprctl_needs_command -a '(__phenix_hyprctl_commands)'
complete -c hyprctl -s i -l instance -r -d 'Select a compositor instance'
complete -c hyprctl -l batch -r -d 'Run semicolon-separated commands'
complete -c hyprctl -s q -l quiet -d 'Disable command output'
complete -c hyprctl -s j -d 'Print JSON'
complete -c hyprctl -s r -d 'Refresh compositor state'
complete -c hyprctl -l help -d 'Show help'
complete -c hyprctl -n '__fish_seen_subcommand_from monitors' -a all -d 'Include inactive outputs'
complete -c hyprctl -n '__fish_seen_subcommand_from reload' -a config-only -d 'Reload without changing monitors'
complete -c hyprctl -n '__fish_seen_subcommand_from rollinglog' -s f -l follow -d 'Follow the compositor log'
