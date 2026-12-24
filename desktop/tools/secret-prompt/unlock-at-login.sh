# Ask for the keyring password once after login, if there is anything to unlock.
# While the keyring is locked, oo7 tells applications that nothing is stored
# (https://github.com/linux-credentials/oo7/issues/614), so none of them asks.
property() {
  busctl --user get-property org.freedesktop.secrets \
    /org/freedesktop/secrets/aliases/default org.freedesktop.Secret.Collection "$1"
}

[[ $(property Locked) == "b true" ]] || exit 0
[[ $(property Items) != "ao 0" ]] || exit 0
# Cancelling the dialog is a fine answer.
oo7-cli unlock || true
