# Run from the repository root with Fish and Hyprland 0.57.2's hyprctl on PATH.
# hyprctl --help works without a compositor and intentionally returns nonzero.
source configs/fish/completions/hyprctl.fish; or exit 1
for query in 'hyprctl ' 'hyprctl -j ' 'hyprctl -i 2 '
    set -l result (complete -C "$query")
    for expected in eval clients monitors workspaces
        if not string match -qr -- "^$expected\s" $result
            echo "Missing $expected in: $query" >&2
            exit 1
        end
    end
end
string match -qr -- '^all\s' (complete -C 'hyprctl monitors '); or exit 1
string match -qr -- '^config-only\s' (complete -C 'hyprctl reload '); or exit 1
string match -qr -- '^--help\s' (complete -C 'hyprctl --he'); or exit 1
echo 'Six hyprctl Fish completion contexts passed.'
