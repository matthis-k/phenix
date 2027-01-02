-- Colors for the code on the page: syntax from treesitter, and from difftastic
-- which parts of a changed line are different. Both only add color. Difftastic
-- leaves out what is layout to it, so it never decides what is shown.
local git = require("phenix.review.git")
local sides = require("phenix.review.sides")

local M = {}

-- Larger files stay plain, so that the editor does not wait.
local LIMIT = 512 * 1024

---@alias phenix.review.Spans table<integer, table[]> by line: first byte, last byte, highlight

---@param ranges integer[][] first line and number of lines that the page shows
---@return phenix.review.Spans
local function syntax(path, lines, ranges)
  local text = table.concat(lines, "\n")
  local filetype = #text < LIMIT and vim.filetype.match({ filename = path, contents = lines })
  local language = filetype and vim.treesitter.language.get_lang(filetype)
  if not language or not pcall(vim.treesitter.language.add, language) then return {} end
  local found, parser = pcall(vim.treesitter.get_string_parser, text, language)
  if not found then return {} end
  local spans = {}
  for _, range in ipairs(ranges) do
    local top, bottom = math.max(0, range[1] - 1), math.min(#lines, range[1] - 1 + range[2])
    if bottom > top then
      parser:parse({ top, bottom })
      parser:for_each_tree(function(tree, part)
        local query = vim.treesitter.query.get(part:lang(), "highlights")
        if query == nil then return end
        for id, node in query:iter_captures(tree:root(), text, top, bottom) do
          local name = query.captures[id]
          if name:sub(1, 1) ~= "_" and name ~= "spell" and name ~= "nospell" and name ~= "conceal" then
            local first, from, last, to = node:range()
            for row = math.max(first, top), math.min(last, bottom - 1) do
              local start, stop = row == first and from or 0, row == last and to or #lines[row + 1]
              if stop > start then
                spans[row + 1] = spans[row + 1] or {}
                table.insert(spans[row + 1], { start, stop, "@" .. name .. "." .. part:lang() })
              end
            end
          end
        end
      end)
    end
  end
  return spans
end

-- For text difftastic names all words of a line that has another one.
local function trim(old, new)
  while #old > 0 and #new > 0 and old[1].content == new[1].content do
    table.remove(old, 1)
    table.remove(new, 1)
  end
  while #old > 0 and #new > 0 and old[#old].content == new[#new].content do
    old[#old], new[#new] = nil, nil
  end
end

---@param output string JSON of difftastic
---@param texts { old: string[], new: string[] }
---@return { old: phenix.review.Spans, new: phenix.review.Spans, structural: boolean }?
function M.parse(output, texts)
  local found, value = pcall(vim.json.decode, output, { luanil = { object = true, array = true } })
  if not found or type(value) ~= "table" or type(value.language) ~= "string" then return nil end
  local result = { old = {}, new = {}, structural = not vim.startswith(value.language, "Text") }
  for _, chunk in ipairs(value.chunks or {}) do
    for _, entry in ipairs(chunk) do
      if entry.lhs and entry.rhs and not result.structural then trim(entry.lhs.changes, entry.rhs.changes) end
      for side, part in pairs({ old = entry.lhs, new = entry.rhs }) do
        local line, spans = part.line_number + 1, {}
        local text = texts[side][line] or ""
        for _, change in ipairs(part.changes) do
          local last = spans[#spans]
          -- One mark for words with only spaces between.
          if last ~= nil and not text:sub(last[2] + 1, change.start):find("%S") then
            last[2] = change["end"]
          elseif change["end"] > change.start then
            spans[#spans + 1] = { change.start, change["end"] }
          end
        end
        result[side][line] = spans
      end
    end
  end
  return result
end

---What to mark inside of changed lines. A line without a counterpart is new or gone
---as a whole, and one that is all different says no more than its color. Marks there
---would only look like another kind of change.
---@param hunks phenix.review.Hunk[] of one file
---@param difference { old: phenix.review.Spans, new: phenix.review.Spans }
---@return { old: phenix.review.Spans, new: phenix.review.Spans }
function M.words(hunks, difference)
  local words = { old = {}, new = {} }
  for _, hunk in ipairs(hunks) do
    local pairs_of = hunk.added > 0 and hunk.removed > 0 and sides.align(git.code(hunk)) or {}
    for _, pair in ipairs(pairs_of) do
      if pair.old and pair.new and pair.old.sign == "-" then
        for side, line in pairs(pair) do
          local spans = difference[side][line[side]] or {}
          local whole = #spans == 1 and not line.text:sub(1, spans[1][1]):find("%S")
            and not line.text:sub(spans[1][2] + 1):find("%S")
          if not whole then words[side][line[side]] = spans end
        end
      end
    end
  end
  return words
end

---@param done fun(result?: table)
local function compare(path, texts, done)
  local directory = vim.fn.tempname()
  local files = {}
  for _, side in ipairs({ "old", "new" }) do
    vim.fn.mkdir(vim.fs.joinpath(directory, side), "p")
    files[side] = vim.fs.joinpath(directory, side, vim.fs.basename(path))
    vim.fn.writefile(texts[side], files[side])
  end
  -- Without the user's DFT_ options, some of which hide more.
  local started = pcall(vim.system, { "difft", "--display", "json", files.old, files.new },
    { clear_env = true, env = { PATH = vim.env.PATH, DFT_UNSTABLE = "yes" }, timeout = 10000 },
    vim.schedule_wrap(function(result)
      vim.fn.delete(directory, "rf")
      done(result.code == 0 and M.parse(result.stdout, texts) or nil)
    end))
  if not started then
    vim.fn.delete(directory, "rf")
    done(nil)
  end
end

---Color the files one after the other, while the user can read already.
---@param review phenix.review.Review
---@param painted fun() after each file
function M.start(review, painted)
  local change, colors = review.change, {}
  review.colors = colors
  local paths, files = {}, {}
  for _, index in ipairs(review.order) do
    local hunk = review.hunks[index]
    local file = files[hunk.path]
    if file == nil then
      file = { from = hunk.from or hunk.path, removed = 0, added = 0, old = {}, new = {}, hunks = {} }
      paths[#paths + 1], files[hunk.path] = hunk.path, file
    end
    file.removed, file.added = file.removed + hunk.removed, file.added + hunk.added
    table.insert(file.hunks, hunk)
    table.insert(file.old, hunk.old)
    table.insert(file.new, hunk.new)
  end
  -- Another commit or a closed page ends it.
  local function current() return review.colors == colors and vim.api.nvim_buf_is_valid(review.buffer) end
  local before, after
  local compared, waiting = {}, nil
  local function next_comparison()
    waiting = table.remove(compared, 1)
    if waiting == nil then return end
    local path, hunks = waiting.path, waiting.hunks
    compare(path, waiting.texts, function(result)
      if not current() then return end
      colors[path].difference = result
      colors[path].words = result and M.words(hunks, result)
      painted()
      next_comparison()
    end)
  end
  local function next_file(position)
    local path = paths[position]
    if path == nil or not current() then return end
    local file = files[path]
    local texts = { old = before[file.from] or {}, new = after[path] or {} }
    colors[path] = { old = syntax(path, texts.old, file.old), new = syntax(path, texts.new, file.new) }
    painted()
    -- Everything is different in a new file.
    if file.removed > 0 and file.added > 0 then
      compared[#compared + 1] = { path = path, texts = texts, hunks = file.hunks }
      -- One at a time, because each may take much memory.
      if waiting == nil then next_comparison() end
    end
    -- Keys come first.
    vim.defer_fn(function() next_file(position + 1) end, 5)
  end
  if change.texts ~= nil then
    before, after = change.texts.old, change.texts.new
    return next_file(1)
  end
  local earlier = vim.tbl_map(function(path) return files[path].from end, paths)
  git.texts(change.project, change.base, earlier, function(old)
    git.texts(change.project, change.commit, paths, function(new)
      before, after = old, new
      next_file(1)
    end)
  end)
end

return M
