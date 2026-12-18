# Compose platform sources without putting plugin classes in the app tree.
function(phenix_stage_android_overlay source destination)
    file(GLOB_RECURSE assets CONFIGURE_DEPENDS RELATIVE "${source}" "${source}/*")
    foreach(asset IN LISTS assets)
        # A source tree read from the Nix store is read-only. Keep staged
        # manifests and Gradle inputs writable for androiddeployqt/packaging.
        configure_file("${source}/${asset}" "${destination}/${asset}" COPYONLY)
        file(CHMOD "${destination}/${asset}"
            PERMISSIONS OWNER_READ OWNER_WRITE GROUP_READ WORLD_READ)
    endforeach()
endfunction()
