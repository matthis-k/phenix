-- Whether an event came after the one that was last waited for.
local id = ...
local heard = package.loaded["nvim-mcp"]
for index = heard.next, #heard.seen do
  if heard.seen[index] == id then
    heard.next = index + 1
    return "true"
  end
end
return "false"
