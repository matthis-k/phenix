-- A patch from anywhere: of Git, `diff -u`, a mail or a web page. The numbers of
-- lines in each hunk decide what is code. Whatever else is in the patch is text
-- that the page shows, and a patch that does not add up is refused.
local git = require("phenix.review.git")

local M = {}

-- Lines about a file that say no more than its hunk shows, or that `git.finish`
-- puts into words.
local HEADERS = { "^index %x+%.%.%x+", "^old mode ", "^new mode ", "^new file mode ", "^deleted file mode ",
  "^similarity index ", "^dissimilarity index ", "^rename from ", "^rename to ", "^copy from ", "^copy to ",
  "^Binary files .* differ$" }
-- Colors need a table with every line up to the last one of a file.
local LAST_LINE = 200000

local ESCAPES = { a = "\a", b = "\b", t = "\t", n = "\n", v = "\v", f = "\f", r = "\r" }

-- Git quotes names with special characters.
local function unquote(name)
  local inside = name:match('^"(.*)"$')
  if inside == nil then return name end
  return (inside:gsub("\\(.)(%d?%d?)", function(char, digits)
    local octal = char:find("[0-3]") and #digits == 2 and tonumber(char .. digits, 8)
    return octal and string.char(octal) or (ESCAPES[char] or char) .. digits
  end))
end

-- `a/` and `b/`, or what a setting made of them. Without them names stay whole.
local function strip(old, new)
  local first, second = old and old:match("^(%w)/"), new and new:match("^(%w)/")
  if old ~= nil and new ~= nil and (first == nil or second == nil or first == second) then return old, new end
  return first and old:sub(3) or old, second and new:sub(3) or new
end

-- The name in `--- a/name<Tab>date`.
local function name_of(line)
  local name = unquote((line:sub(5):gsub("\t.*$", "")))
  return name ~= "/dev/null" and name or nil
end

-- `diff --git` separates two names with a space, and names can have spaces.
local function names_of(line)
  local rest = line:sub(#"diff --git " + 1)
  local old, new = rest:match('^(".-[^\\]") (.+)$')
  if old == nil then old, new = rest:match('^(.+) (".+")$') end
  if old == nil then
    local half = (#rest - 1) / 2
    old, new = rest:sub(1, half), rest:sub(half + 2)
    if half % 1 ~= 0 or old:gsub("^%w/", "") ~= new:gsub("^%w/", "") then return nil, rest end
  end
  return strip(unquote(old), unquote(new))
end

local function is_header(line)
  for _, pattern in ipairs(HEADERS) do
    if line:find(pattern) then return true end
  end
  return false
end

---@param text string
---@return phenix.review.Hunk[]? hunks, string problem_or_prose what is no diff
function M.parse(text)
  local lines = vim.split(text, "\n", { plain = true })
  if lines[#lines] == "" then lines[#lines] = nil end
  local hunks, prose = {}, {}
  -- The file whose headers are read, and the lines of them that no hunk has yet.
  local path, from, headers, wanted, literal = nil, nil, {}, false, false
  local function add(old, new, body)
    local hunk = { path = path or "unknown file", from = from, old = old, new = new,
      text = table.concat(headers, "\n") .. (#headers > 0 and "\n" or "") .. table.concat(body) }
    headers, wanted = {}, false
    hunks[#hunks + 1] = git.finish(hunk)
  end
  -- A file without lines, such as a new mode, is a change too.
  local function finish_file()
    if wanted then add({ 0, 0 }, { 0, 0 }, {}) end
    path, from, headers, wanted, literal = nil, nil, {}, false, false
  end
  local index = 1
  while index <= #lines do
    local line = lines[index]
    local bare = line:gsub("\r$", "")
    local old, new = git.sides(line)
    if bare:find("^@@@+ %-") then
      return nil, ("Line %d: this is the diff of a merge with several parents, which has no two sides"):format(index)
    elseif old ~= nil then
      if path == nil then return nil, ("Line %d: this hunk has no file"):format(index) end
      local body, left, right, start = { line .. "\n" }, old[2], new[2], index
      while left > 0 or right > 0 do
        index = index + 1
        line = lines[index]
        -- Mail programs and editors remove the space of an empty line.
        if line == "" or line == "\r" then line = " " .. line end
        local sign = line and line:sub(1, 1)
        if sign == " " then
          left, right = left - 1, right - 1
        elseif sign == "-" then
          left = left - 1
        elseif sign == "+" then
          right = right - 1
        elseif sign ~= "\\" then
          left = -1
        end
        if left < 0 or right < 0 then
          return nil, ("Line %d: this hunk has other lines than it says, so the patch is damaged or cut off"):format(start)
        end
        body[#body + 1] = line .. "\n"
      end
      if (lines[index + 1] or ""):sub(1, 1) == "\\" then
        index = index + 1
        body[#body + 1] = lines[index] .. "\n"
      end
      add(old, new, body)
    elseif vim.startswith(bare, "diff --git ") then
      finish_file()
      local before, after = names_of(bare)
      path, headers, wanted = after or before, { bare }, true
    elseif vim.startswith(bare, "--- ") and vim.startswith(lines[index + 1] or "", "+++ ")
      and git.sides(lines[index + 2] or "") then
      -- Without `diff --git` this is where a file begins.
      if not wanted then finish_file() end
      local following = lines[index + 1]:gsub("\r$", "")
      local before, after = strip(name_of(bare), name_of(following))
      path, wanted = after or before, true
      vim.list_extend(headers, { bare, following })
      if before == nil and not table.concat(headers, "\n"):find("\nnew file mode ") then
        table.insert(headers, 2, "new file mode 100644")
      elseif after == nil and not table.concat(headers, "\n"):find("\ndeleted file mode ") then
        table.insert(headers, 2, "deleted file mode 100644")
      end
      index = index + 1
    elseif wanted and (literal and bare ~= "" or bare == "GIT binary patch") then
      headers[#headers + 1], literal = bare, true
    elseif wanted and is_header(bare) then
      headers[#headers + 1] = bare
      local renamed = bare:match("^rename to (.*)$") or bare:match("^copy to (.*)$")
      if renamed ~= nil then path = unquote(renamed) end
      local earlier = bare:match("^rename from (.*)$") or bare:match("^copy from (.*)$")
      if earlier ~= nil then from = unquote(earlier) end
    elseif not (literal and bare == "") then
      prose[#prose + 1] = bare
    end
    index = index + 1
  end
  finish_file()
  return hunks, vim.trim(table.concat(prose, "\n"))
end

---What the patch tells about its files, with empty lines where it tells nothing.
---This is only for colors.
---@param hunks phenix.review.Hunk[]
---@return { old: table<string, string[]>, new: table<string, string[]> }
function M.texts(hunks)
  local texts, ends, twice = { old = {}, new = {} }, {}, {}
  for _, hunk in ipairs(hunks) do
    local last = ends[hunk.path] or { old = 0, new = 0 }
    ends[hunk.path] = last
    for side in pairs(texts) do
      local first, count = hunk[side][1], hunk[side][2]
      -- With several commits in a patch a line can have several texts.
      if count > 0 and first <= last[side] or first + count > LAST_LINE then twice[hunk.path] = true end
      last[side] = math.max(last[side], first + count - 1)
    end
  end
  for _, hunk in ipairs(hunks) do
    if not twice[hunk.path] then
      for side, files in pairs(texts) do
        local name = side == "old" and hunk.from or hunk.path
        local file = files[name] or {}
        files[name] = file
        for line = #file + 1, hunk[side][1] - 1 do file[line] = "" end
        for _, line in ipairs(git.code(hunk)) do
          if line[side] ~= nil then file[line[side]] = line.text end
        end
      end
    end
  end
  return texts
end

return M
