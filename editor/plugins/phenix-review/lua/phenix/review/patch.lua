-- A patch from anywhere: of Git, `diff -u`, a mail or a web page. `git apply` says
-- whether it is whole, which files it has and how many lines change in each. Here
-- it is only cut into hunks, and what does not match Git's numbers is refused.
-- Whatever else is in the patch is text that the page shows.
local git = require("phenix.review.git")

local M = {}

-- Lines about a file that say no more than its hunk shows, or that `git.finish`
-- puts into words.
local HEADERS = { "^index %x+%.%.%x+", "^old mode ", "^new mode ", "^new file mode ", "^deleted file mode ",
  "^similarity index ", "^dissimilarity index ", "^rename from ", "^rename to ", "^copy from ", "^copy to ",
  "^Binary files .* differ$" }
-- Colors need a table with every line up to the last one of a file.
local LAST_LINE = 200000

---@return { added: integer?, removed: integer?, path: string }[]? files, string? problem
local function listed(text, level, reverse)
  -- Without a repository, so that names are not relative to one.
  local arguments = { "apply", "--numstat", "-z", "--allow-empty", "--whitespace=nowarn", level }
  if reverse then arguments[#arguments + 1] = "--reverse" end
  local output, problem = git.run("/", arguments, { GIT_DIR = "/dev/null" }, text)
  if output == nil then return nil, "Git cannot read this patch: " .. problem:gsub("^error: ", "") end
  local files = {}
  for _, entry in ipairs(vim.split(output, "\0", { plain = true, trimempty = true })) do
    local added, removed, path = entry:match("^(%S+)\t(%S+)\t(.*)$")
    if path == nil then return nil, "Git lists the files of this patch in an unknown way" end
    files[#files + 1] = { added = tonumber(added), removed = tonumber(removed), path = path }
  end
  return files
end

-- Whether names begin with `a/` and `b/`, or with what a setting made of them.
local function has_prefixes(text)
  local old, new = text:match('^diff %-%-git "?(%w)/[^\n]* "?(%w)/')
  if old == nil then old, new = text:match('\ndiff %-%-git "?(%w)/[^\n]* "?(%w)/') end
  if old == nil then
    local before, after = ("\n" .. text):match("\n%-%-%- ([^\n]*)\n%+%+%+ ([^\n]*)\n@@ ")
    if before == nil then return true end
    old, new = before:match('^"?(%w)/'), after:match('^"?(%w)/')
    if vim.startswith(before, "/dev/null") or vim.startswith(after, "/dev/null") then return old or new end
  end
  return old ~= nil and new ~= nil and old ~= new
end

-- What Git finds in the patch, with the names before and after.
local function files_of(text)
  local levels, problem = has_prefixes(text) and { "-p1", "-p0" } or { "-p0", "-p1" }, nil
  for _, level in ipairs(levels) do
    local files, failure = listed(text, level)
    local earlier = files and listed(text, level, true)
    if earlier ~= nil and #earlier == #files then
      -- Git takes a patch back from its end.
      for index, file in ipairs(files) do file.from = earlier[#files + 1 - index].path end
      return files
    end
    problem = problem or failure
  end
  return nil, problem or "Git reads this patch differently backwards"
end

local function is_header(line)
  for _, pattern in ipairs(HEADERS) do
    if line:find(pattern) then return true end
  end
  return false
end

-- Cut a patch that Git can read into the hunks of each file.
---@return phenix.review.Hunk[][] files, string prose what is no diff
local function cut(text)
  local lines = vim.split(text, "\n", { plain = true })
  if lines[#lines] == "" then lines[#lines] = nil end
  local files, prose = {}, {}
  -- The hunks of this file, and lines about it that no hunk has yet.
  local hunks, headers, literal = nil, {}, false
  local function add(old, new, body)
    local before = #headers > 0 and table.concat(headers, "\n") .. "\n" or ""
    headers = {}
    hunks[#hunks + 1] = { old = old, new = new, text = before .. table.concat(body) }
  end
  local function start(first)
    -- A file without lines, such as a new mode, is a change too.
    if #headers > 0 then add({ 0, 0 }, { 0, 0 }, {}) end
    hunks, headers, literal = first and {}, first or {}, false
    if first ~= nil then files[#files + 1] = hunks end
  end
  local index = 1
  while index <= #lines do
    local line, following = lines[index], lines[index + 1] or ""
    local old, new = git.sides(line)
    if old ~= nil and hunks ~= nil then
      local body, left, right = { line .. "\n" }, old[2], new[2]
      while (left > 0 or right > 0) and index < #lines do
        index = index + 1
        line = lines[index]
        -- Mail programs and editors remove the space of an empty line.
        if line == "" then line = " " end
        local sign = line:sub(1, 1)
        if sign == " " or sign == "-" then left = left - 1 end
        if sign == " " or sign == "+" then right = right - 1 end
        body[#body + 1] = line .. "\n"
      end
      if (lines[index + 1] or ""):sub(1, 1) == "\\" then
        index = index + 1
        body[#body + 1] = lines[index] .. "\n"
      end
      add(old, new, body)
    elseif vim.startswith(line, "diff --git ") then
      start({ line })
    elseif vim.startswith(line, "--- ") and vim.startswith(following, "+++ ") and git.sides(lines[index + 2] or "") then
      -- Without `diff --git` this is where a file begins.
      if #headers == 0 then start({ ("diff %s %s"):format(line:sub(5), following:sub(5)) }) end
      local known = table.concat(headers, "\n")
      if vim.startswith(line, "--- /dev/null") and not known:find("\nnew file mode ") then
        table.insert(headers, 2, "new file mode 100644")
      elseif vim.startswith(following, "+++ /dev/null") and not known:find("\ndeleted file mode ") then
        table.insert(headers, 2, "deleted file mode 100644")
      end
      vim.list_extend(headers, { line, following })
      index = index + 1
    elseif #headers > 0 and (literal and line ~= "" or line == "GIT binary patch") then
      headers[#headers + 1], literal = line, true
    elseif #headers > 0 and is_header(line) then
      headers[#headers + 1] = line
    elseif not (literal and line == "") then
      prose[#prose + 1] = line
    end
    index = index + 1
  end
  start()
  return files, vim.trim(table.concat(prose, "\n"))
end

---Windows programs change the ends of all lines, also of those that are not code.
function M.clean(text)
  if not vim.endswith(text, "\n") then text = text .. "\n" end
  local _, all = text:gsub("\n", "")
  local _, windows = text:gsub("\r\n", "")
  return all == windows and text:gsub("\r\n", "\n") or text
end

---@param text string
---@return phenix.review.Hunk[]? hunks, string problem_or_prose what is no diff
function M.parse(text)
  text = M.clean(text)
  if ("\n" .. text):find("\n@@@+ %-") then
    return nil, "This is the diff of a merge with several parents, which has no two sides"
  end
  local files, problem = files_of(text)
  if files == nil then return nil, problem end
  local found, prose = cut(text)
  local hunks = {}
  for index, file in ipairs(files) do
    local added, removed = 0, 0
    -- `diff -u` may compare any two names, such as `x.orig` and `x`.
    local first = found[index] and found[index][1].text or ""
    local renamed = first:find("\nrename from ") or first:find("\ncopy from ")
    for _, hunk in ipairs(found[index] or {}) do
      hunk.path, hunk.from = file.path, renamed and file.from or nil
      hunks[#hunks + 1] = git.finish(hunk)
      added, removed = added + hunk.added, removed + hunk.removed
    end
    if (file.added or added) ~= added or (file.removed or removed) ~= removed then found = {} end
  end
  if #files ~= #found then return nil, "Git finds other changes in this patch than this page would show" end
  return hunks, prose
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
