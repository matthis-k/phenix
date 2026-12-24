.pragma library

function command(entryId, actionId) {
    const result = ["phenix-graphical-launch", "phenix-desktop-launch", entryId];
    if (actionId)
        result.push(actionId);
    return result;
}
