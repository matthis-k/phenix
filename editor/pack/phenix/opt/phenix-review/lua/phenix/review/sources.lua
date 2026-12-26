-- Where a diff comes from if no agent told about it: a branch, two commits, the
-- files as they are now, or a patch. Git keeps all but the patch as objects, so
-- the page reads them in one way and never shows something that changes meanwhile.
local git = require("phenix.review.git")
local patch = require("phenix.review.patch")

local M = {}

M.UNCOMMITTED = "--uncommitted"

local function change(fields)
  return vim.tbl_extend("force", { running = false, findings = {}, checks = {} }, fields)
end

local function trimmed(...)
  local output, problem = git.run(...)
  return output and vim.trim(output), problem
end

local function branch(root, name)
  local commit, problem = git.commit(root, name)
  if commit == nil then return nil, problem end
  local base
  base, problem = trimmed(root, { "merge-base", "HEAD", commit })
  if base == nil then return nil, problem end
  return change({ name = name, project = root, branch = name, directory = root, base = base, commit = commit,
    title = "branch " .. name, context = true })
end

-- Like `git diff`: with three dots from where the second one began.
local function range(root, from, dots, to)
  local ends = {}
  for index, name in ipairs({ from, to }) do
    local commit = git.commit(root, name ~= "" and name or "HEAD")
    if commit == nil then return nil, ("There is no commit %s"):format(name) end
    ends[index] = commit
  end
  if dots == "..." then
    local base, problem = trimmed(root, { "merge-base", ends[1], ends[2] })
    if base == nil then return nil, problem end
    ends[1] = base
  end
  local name = from .. dots .. to
  return change({ kind = "range", name = name, project = root, branch = "range:" .. name, directory = root,
    base = ends[1], commit = ends[2], title = name, context = true })
end

-- The files as they are, with new ones, as a tree. An index of its own keeps what
-- the user staged as it is.
---@param continue? fun(environment: table<string, string>) with the index of the tree
local function snapshot(root, continue)
  local index, problem = trimmed(root, { "rev-parse", "--path-format=absolute", "--git-path", "index" })
  if index == nil then return nil, problem end
  local own = vim.fn.tempname()
  if vim.uv.fs_stat(index) ~= nil then
    local copied, failure = vim.uv.fs_copyfile(index, own)
    if not copied then return nil, failure end
  end
  local environment, tree, added = { GIT_INDEX_FILE = own }, nil, nil
  added, problem = git.run(root, { "add", "--all" }, environment)
  if added ~= nil then tree, problem = trimmed(root, { "write-tree" }, environment) end
  if tree ~= nil and continue ~= nil then continue(environment) end
  vim.uv.fs_unlink(own)
  return tree, problem
end

local function uncommitted(root)
  local tree, problem = snapshot(root)
  if tree == nil then return nil, problem end
  local base = git.commit(root, "HEAD")
  if base == nil then
    -- Before the first commit everything is new.
    base, problem = trimmed(root, { "hash-object", "-w", "-t", "tree", "/dev/null" })
    if base == nil then return nil, problem end
  end
  local untracked
  untracked, problem = git.run(root, { "ls-files", "--others", "--exclude-standard", "-z" })
  if untracked == nil then return nil, problem end
  return change({ kind = "uncommitted", untracked = vim.split(untracked, "\0", { plain = true, trimempty = true }), name = "Uncommitted", project = root, branch = "uncommitted:",
    directory = root, base = base, commit = tree, title = "the uncommitted changes", context = true })
end

-- Whether Git shows every file that the patch names. It would not if a later part
-- of the patch takes back an earlier one, or if names were cut wrongly.
local function complete(hunks, others)
  local paths = {}
  for _, hunk in ipairs(others) do paths[hunk.path] = true end
  for _, hunk in ipairs(hunks) do
    if not paths[hunk.path] then return false end
  end
  return true
end

-- What the files are with the patch, or were without it. Neither the files nor
-- the user's index change.
---@return { base: string, commit: string, applied: boolean }?
local function apply(root, text, hunks)
  local file, result = vim.fn.tempname(), nil
  local handle = assert(io.open(file, "wb"))
  handle:write(text)
  handle:close()
  local tree
  tree = snapshot(root, function(environment)
    local now = trimmed(root, { "write-tree" }, environment)
    for _, options in ipairs({ { "-p1" }, { "-p1", "--reverse" }, { "-p0" }, { "-p0", "--reverse" } }) do
      local arguments = { "-c", "apply.ignoreWhitespace=no", "apply", "--cached", "--whitespace=nowarn" }
      vim.list_extend(arguments, options)
      if git.run(root, vim.list_extend(arguments, { "--", file }), environment) ~= nil then
        local other = trimmed(root, { "write-tree" }, environment)
        local applied = options[2] ~= nil
        local found = { base = applied and other or now, commit = applied and now or other, applied = applied }
        local shown = other and git.hunks(root, found.base, found.commit)
        if shown ~= nil and complete(hunks, shown) then
          result = found
          return
        end
        git.run(root, { "read-tree", now }, environment)
      end
    end
  end)
  vim.uv.fs_unlink(file)
  return tree and result
end

---@param text string
---@param name? string of its file
---@return phenix.review.Change? change, string? problem
function M.patch(text, name)
  local hunks, prose = patch.parse(text)
  if hunks == nil then return nil, prose end
  if #hunks == 0 then return nil, (name or "This") .. " has no diff" end
  local hash = vim.fn.sha256(text)
  local result = change({ kind = "patch", name = name or "Patch", branch = "patch:" .. (name or hash), text = prose,
    title = name and "the patch " .. name or "a patch" })
  local root = trimmed(vim.fn.getcwd(), { "rev-parse", "--show-toplevel" })
  local place = root and apply(root, text, hunks)
  if place then
    -- A patch with only new files fits anywhere, so that proves nothing.
    result.context = "ask"
    for _, hunk in ipairs(hunks) do
      if hunk.old[2] > 0 then result.context = true end
    end
    result.project, result.directory, result.base, result.commit = root, root, place.base, place.commit
    if not place.applied then result.title = result.title .. ", which is not applied" end
    result.state = place.applied and "already in your files" or "applies to your files"
  else
    result.project, result.base, result.commit = vim.fn.getcwd(), "", hash
    result.context = false
    result.hunks, result.texts = hunks, patch.texts(hunks)
    result.state = "does not apply here, so there is only what the patch says"
  end
  return result
end

local function contents(path)
  local handle, problem = io.open(path, "rb")
  if handle == nil then return nil, problem end
  local text = handle:read("*a")
  handle:close()
  if text == nil then return nil, path .. " is not readable" end
  return text
end

local function find(directory, name)
  local root, problem = trimmed(directory, { "rev-parse", "--show-toplevel" })
  if root ~= nil then
    if name == M.UNCOMMITTED then return uncommitted(root) end
    local from, dots, to = name:match("^(.-)(%.%.%.?)(.*)$")
    if from ~= nil and not name:find("/", 1, true) or from ~= nil and git.commit(root, from ~= "" and from or "HEAD") then
      return range(root, from, dots, to)
    end
    if git.commit(root, name) ~= nil then return branch(root, name) end
  end
  if vim.fn.filereadable(name) == 1 then 
    local text, failure = contents(name)
    if text == nil then return nil, failure end
    return M.patch(text, name)
  end
  return nil, root and ("There is no branch, commit or patch file %s"):format(name) or problem
end

---@param name string what the user typed
---@return phenix.review.Change? change, string? problem
function M.find(name)
  local directory = vim.fn.getcwd()
  local found, problem = find(directory, name)
  if found ~= nil then found.again = function() return find(directory, name) end end
  return found, problem
end

---@param diffs string[] each a name, or a text if it has several lines
---@return phenix.review.Change? change, string? problem
function M.any(diffs)
  if #diffs == 1 and not diffs[1]:find("\n", 1, true) then return M.find(diffs[1]) end
  local texts = {}
  for index, diff in ipairs(diffs) do
    local text, problem = diff, nil
    if not diff:find("\n", 1, true) then text, problem = contents(diff) end
    if text == nil then return nil, "Only patches can be reviewed together. " .. problem end
    texts[index] = vim.endswith(text, "\n") and text or text .. "\n"
  end
  return M.patch(table.concat(texts))
end

---@param first integer
---@param last integer
---@return phenix.review.Change? change, string? problem
function M.buffer(first, last)
  local ending = vim.bo.fileformat == "dos" and "\r\n" or "\n"
  local lines = vim.tbl_map(function(line)
    -- This is how buffers keep the byte 0.
    return (line:gsub("\n", "\0"))
  end, vim.api.nvim_buf_get_lines(0, first - 1, last, false))
  local name = vim.fs.basename(vim.api.nvim_buf_get_name(0))
  return M.patch(table.concat(lines, ending) .. ending, name ~= "" and name or nil)
end

return M
