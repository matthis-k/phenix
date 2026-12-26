-- What Git says about a change. The review shows this and never relies on what
-- an agent says it changed.
local M = {}

---@class phenix.review.Hunk
---@field path string
---@field from? string its name before, if it was renamed
---@field old integer[] first line and number of lines
---@field new integer[]
---@field text string with the headers of the file if it is its first hunk
---@field at integer[] the first changed line, before and after
---@field added integer
---@field removed integer
---@field lines { old: integer[], new: integer[] } the changed lines
---@field about? string a change that the lines do not show

---@param environment? table<string, string>
---@return string? output, string? problem
function M.run(project, arguments, environment)
  local command = vim.list_extend({ "git", "-C", project }, arguments)
  local result = vim.system(command, { env = vim.tbl_extend("force", { LC_ALL = "C", GIT_TERMINAL_PROMPT = "0" },
    environment or {}) }):wait()
  if result.code ~= 0 then
    local problem = vim.trim(result.stderr ~= "" and result.stderr or result.stdout)
    return nil, problem ~= "" and problem or "git " .. arguments[1] .. " failed"
  end
  return result.stdout
end

local HEADER = "^@@ %-(%d+),?(%d*) %+(%d+),?(%d*) @@"

---@return integer[]? old first line and number of lines
---@return integer[]? new
function M.sides(line)
  local old, old_count, new, new_count = line:match(HEADER)
  if old == nil then return nil end
  return { tonumber(old), tonumber(old_count) or 1 }, { tonumber(new), tonumber(new_count) or 1 }
end

local HEADERS = {
  { "\nnew file mode 100755\n", "new executable file" },
  { "\nnew file mode 120000\n", "new link" },
  { "\nnew file mode 100644\n", "new file" },
  { "\ndeleted file mode ", "deleted file" },
  { "\nBinary files ", "binary file" },
  -- Only patches from elsewhere have binary patches and copies.
  { "\nGIT binary patch\n", "binary file" },
  { "\nrename from ", "renamed" },
  { "\ncopy from ", "copied" },
}

-- What changed apart from lines. `ends` has which sides lack the last newline;
-- the two sides look alike without a word about it.
local function about(headers, ends)
  local found = {}
  local before, after = headers:match("\nold mode (%d+)\nnew mode (%d+)\n")
  if before ~= nil then found[1] = ("mode %s to %s"):format(before, after) end
  for _, header in ipairs(HEADERS) do
    if headers:find(header[1]) then found[#found + 1] = header[2] end
  end
  if ends["+"] and not ends["-"] then found[#found + 1] = "no newline at the end" end
  if ends["-"] and not ends["+"] then found[#found + 1] = "newline at the end added" end
  return #found > 0 and table.concat(found, ", ") or nil
end

---Add what follows from the text of a hunk.
---@return phenix.review.Hunk
function M.finish(hunk)
  local old, new = hunk.old[1], hunk.new[1]
  hunk.added, hunk.removed, hunk.at, hunk.lines = 0, 0, nil, { old = {}, new = {} }
  local inside, headers, ends, before = false, {}, {}, nil
  for line in hunk.text:gmatch("([^\n]*)\n") do
    local first = line:sub(1, 1)
    if not inside then
      inside = line:match(HEADER) ~= nil
      headers[#headers + 1] = line
    elseif first == "+" or first == "-" then
      hunk.at = hunk.at or { old, new }
      if first == "+" then
        table.insert(hunk.lines.new, new)
        new, hunk.added = new + 1, hunk.added + 1
      else
        table.insert(hunk.lines.old, old)
        old, hunk.removed = old + 1, hunk.removed + 1
      end
    elseif first == " " then
      old, new = old + 1, new + 1
    elseif first == "\\" then
      ends[before] = true
    end
    before = first
  end
  hunk.at = hunk.at or { old, new }
  hunk.about = about(table.concat(headers, "\n") .. "\n", ends)
  return hunk
end

---The code of a hunk, with a line number on each side that has the line.
---@return { text: string, sign: string, old?: integer, new?: integer }[]
function M.code(hunk)
  local lines, old, new, inside = {}, hunk.old[1], hunk.new[1], false
  for line in hunk.text:gmatch("([^\n]*)\n") do
    local sign, text = line:sub(1, 1), line:sub(2)
    if not inside then
      inside = vim.startswith(line, "@@ ")
    elseif sign == "+" then
      lines[#lines + 1], new = { text = text, sign = sign, new = new }, new + 1
    elseif sign == "-" then
      lines[#lines + 1], old = { text = text, sign = sign, old = old }, old + 1
    elseif sign == " " then
      lines[#lines + 1] = { text = text, sign = sign, old = old, new = new }
      old, new = old + 1, new + 1
    end
  end
  return lines
end

---@param names string output of `git diff --name-status -z`
---@param patch string output of `git diff --patch` with the same options
---@return phenix.review.Hunk[]? hunks, string? problem
function M.parse(names, patch)
  local fields = vim.split(names, "\0", { plain = true, trimempty = true })
  local paths, before = {}, {}
  local index = 1
  while index < #fields do
    local status, renamed = fields[index], fields[index]:find("^R")
    paths[#paths + 1] = fields[index + (renamed and 2 or 1)]
    if renamed then before[#paths] = fields[index + 1] end
    -- Git shows a file that became a link as removed and added.
    if status == "T" then paths[#paths + 1] = fields[index + 1] end
    index = index + (renamed and 3 or 2)
  end
  local hunks, texts, file, open = {}, nil, 0, false
  local function start(path, old, new)
    texts = {}
    hunks[#hunks + 1] = { path = path, from = before[file], old = old, new = new, texts = texts }
  end
  for line in patch:gmatch("[^\n]*\n?") do
    if line == "" then break end
    -- Lines of a file begin with a space, `+`, `-` or `\`.
    if vim.startswith(line, "diff --git ") then
      file, open = file + 1, true
      if paths[file] == nil then return nil, "Git lists other files than it shows" end
      start(paths[file], { 0, 0 }, { 0, 0 })
    end
    if texts == nil then return nil, "Git shows a patch that does not begin with a file" end
    local old, new = M.sides(line)
    if old ~= nil and open then
      hunks[#hunks].old, hunks[#hunks].new, open = old, new, false
    elseif old ~= nil then
      start(paths[file], old, new)
    end
    texts[#texts + 1] = line
  end
  if file ~= #paths then return nil, "Git lists other files than it shows" end
  for _, hunk in ipairs(hunks) do
    hunk.text, hunk.texts = table.concat(hunk.texts), nil
    M.finish(hunk)
  end
  return hunks
end

---Every part of a change, in Git's order. The options are those of
---`Worktree::hunks` in phenix-orchestrator, so an explanation finds its hunks.
---They also keep settings of the user or the project from hiding something.
function M.hunks(project, base, commit)
  local function diff(option)
    local arguments = { "-c", "diff.noprefix=false", "-c", "diff.mnemonicPrefix=false", "diff",
      "--no-color", "--no-ext-diff", "--no-textconv", "--find-renames=50%", "-l1000", "--submodule=short",
      "--ignore-submodules=none", "--unified=3", "--inter-hunk-context=0",
      "--diff-algorithm=histogram", "--indent-heuristic", "--no-relative", "-O/dev/null" }
    vim.list_extend(arguments, option)
    return M.run(project, vim.list_extend(arguments, { base, commit }))
  end
  local names, problem = diff({ "--name-status", "-z" })
  if names == nil then return nil, problem end
  local patch
  patch, problem = diff({ "--patch" })
  if patch == nil then return nil, problem end
  return M.parse(names, patch)
end

---The lines of a file in a commit. A file that is not there has none.
---@return string[]
function M.lines(project, commit, path)
  local entry, problem = M.run(project, { "ls-tree", "-z", "--full-tree", commit, "--", path })
  if entry == nil then return { "Not shown: " .. problem:gsub("%c", " ") } end
  local mode, object = entry:match("^(%d+) %a+ (%x+)\t")
  if mode == nil then return {} end
  if mode == "160000" then return { "Subproject commit " .. object } end
  local text
  text, problem = M.run(project, { "cat-file", "blob", object })
  if text == nil then return { "Not shown: " .. problem:gsub("%c", " ") } end
  if text:find("\0", 1, true) then
    return { ("Binary file, %d bytes, %s"):format(#text, object) }
  end
  local lines = vim.split(text, "\n", { plain = true })
  if lines[#lines] == "" then lines[#lines] = nil end
  return lines
end

---Read text files of a commit in one go, because a process for each takes long.
---@param done fun(texts: table<string, string[]>) without files that have no text
function M.texts(project, commit, paths, done)
  paths = vim.tbl_filter(function(path) return not path:find("\n", 1, true) end, paths)
  local names = vim.tbl_map(function(path) return commit .. ":" .. path .. "\n" end, paths)
  vim.system({ "git", "-C", project, "cat-file", "--batch" }, { stdin = table.concat(names) },
    vim.schedule_wrap(function(result)
      local output, position, texts = result.stdout or "", 1, {}
      for _, path in ipairs(paths) do
        local stop = output:find("\n", position, true)
        if stop == nil then break end
        local kind, size = output:sub(position, stop - 1):match("^%x+ (%a+) (%d+)$")
        position = stop + 1
        if size ~= nil then
          local text = output:sub(position, position + size - 1)
          if kind == "blob" and not text:find("\0", 1, true) then
            texts[path] = vim.split(text, "\n", { plain = true })
            if texts[path][#texts[path]] == "" then table.remove(texts[path]) end
          end
          position = position + size + 1
        end
      end
      done(texts)
    end))
end

---@return string? commit, string? problem
function M.commit(project, name)
  local text, problem = M.run(project, { "rev-parse", "--verify", "--quiet", "--end-of-options", name .. "^{commit}" })
  if text == nil then return nil, problem end
  return vim.trim(text)
end

---Take the commit into the user's checkout, or change nothing.
---@return boolean merged, string? problem
function M.merge(project, commit)
  if M.commit(project, "MERGE_HEAD") ~= nil then return false, "Finish the merge in your checkout first" end
  local head, problem = M.commit(project, "HEAD")
  if head == nil then return false, problem end
  local test = vim.system({ "git", "-C", project, "merge-tree", "--write-tree", "--name-only", "--no-messages",
    head, commit }, { env = { LC_ALL = "C" } }):wait()
  if test.code == 1 then
    local files = vim.split(vim.trim(test.stdout), "\n")
    table.remove(files, 1)
    return false, "It conflicts with your checkout in " .. table.concat(files, ", ")
      .. ". Ask the agent to bring your branch in, or merge it yourself"
  elseif test.code ~= 0 then
    return false, vim.trim(test.stderr)
  end
  local done
  done, problem = M.run(project, { "merge", "--no-edit", commit })
  if done == nil then
    -- A hook or a signature may fail after the files changed.
    if M.commit(project, "MERGE_HEAD") ~= nil then M.run(project, { "merge", "--abort" }) end
    return false, problem
  end
  return true
end

---Remove the branch if it is still at this commit.
---@return boolean removed, string? problem
function M.discard(project, branch, commit)
  if M.commit(project, "refs/heads/" .. branch) ~= commit then
    return false, "The branch has other commits by now"
  end
  local done, problem = M.run(project, { "branch", "--quiet", "-D", "--", branch })
  return done ~= nil, problem
end

return M
