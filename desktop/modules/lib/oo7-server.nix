# Without this fix, cancelling one password dialog blocks every later one until
# the service restarts. Drop it with the first release after 0.7.3:
# https://github.com/linux-credentials/oo7/commit/0a15171f36a8ee72c5366a84127ccc9f188ef2b9
oo7-server:
oo7-server.overrideAttrs (previous: {
  patches = (previous.patches or [ ]) ++ [ ../patches/oo7-forget-dismissed-prompt.patch ];
  # The package builds inside the server folder.
  patchFlags = [ "-p2" ];
})
