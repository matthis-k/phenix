local M = {}

---@type table<integer, true> Buffers with a client that serves folding ranges.
local lsp_buffers = {}

---@type table<integer, table<integer, integer>> Worst severity by 1-based line, per buffer.
local severities = {}

local closing_words = { ["end"] = true, fi = true, done = true, esac = true, endif = true }

--- The line without indentation when it only closes a block (`}`, `end,`, `</div>`).
---@param line string
---@return string?
local function closer(line)
  local text = vim.trim(line)
  -- A closer that opens the next block (`} else {`) does not end this one.
  if text:find("[%[%({]$") then
    return
  end
  local word, after = text:match("^([%w_]+)%s*(.?)")
  if text:find("^[%]%)}]") or text:find("^</") or text:find("^%*/")
    or (closing_words[word] and (after == "" or after:find("[%)%]},;]")))
  then
    return text
  end
end

---@param expr string
---@return string? prefix
---@return integer? level
local function parse(expr)
  local prefix, level = expr:match("^([<>]?)(%d+)$")
  return prefix, tonumber(level)
end

--- Whether the fold that ends on `lnum` leaves its closing line just outside.
--- Language servers told to fold whole lines commonly stop one line short.
---@param lnum integer
---@return boolean
local function closes_below(lnum)
  local base = vim.lsp.foldexpr
  local prefix, level = parse(base(lnum))
  if prefix ~= "<" or not closer(vim.fn.getline(lnum + 1)) or parse(base(lnum + 1)) == ">" then
    return false
  end
  for start = lnum - 1, 1, -1 do
    local start_prefix, start_level = parse(base(start))
    if start_prefix == ">" then
      local _, outer = parse(start > 1 and base(start - 1) or "0")
      if start_level <= level or (outer or 0) < level then
        return vim.fn.indent(start) == vim.fn.indent(lnum + 1)
      end
    end
  end
  return false
end

--- 'foldexpr': LSP ranges when a server offers them, treesitter otherwise.
---@param lnum? integer
---@return string
function M.foldexpr(lnum)
  lnum = lnum or vim.v.lnum
  if not lsp_buffers[vim.api.nvim_get_current_buf()] then
    return vim.treesitter.foldexpr(lnum)
  end

  local expr = vim.lsp.foldexpr(lnum)
  local prefix, level = parse(expr)
  if prefix == ">" then
    return expr
  end
  if lnum > 1 and closes_below(lnum - 1) then
    return (vim.lsp.foldexpr(lnum - 1))
  end
  if prefix == "<" and closes_below(lnum) then
    return tostring(level)
  end
  return expr
end

--- Treesitter captures per byte of one line, lowest priority first.
---@param buf integer
---@param row integer 0-based
---@param length integer
---@return table<integer, string[]>
local function line_highlights(buf, row, length)
  local groups = {}
  local ok, parser = pcall(vim.treesitter.get_parser, buf, nil, { error = false })
  if not ok or not parser then
    return groups
  end
  pcall(parser.parse, parser, { row, row + 1 })
  parser:for_each_tree(function(tree, ltree)
    local query = vim.treesitter.query.get(ltree:lang(), "highlights")
    if not query then
      return
    end
    for id, node, metadata in query:iter_captures(tree:root(), buf, row, row + 1) do
      local name = query.captures[id]
      if name:sub(1, 1) ~= "_" and name ~= "spell" and name ~= "nospell" and name ~= "conceal" then
        local range = vim.treesitter.get_range(node, buf, metadata[id])
        local first = range[1] < row and 0 or range[2]
        local last = range[4] > row and length or range[5]
        if range[1] <= row and range[4] >= row then
          for col = first + 1, math.min(last, length) do
            groups[col] = groups[col] or {}
            table.insert(groups[col], "@" .. name .. "." .. ltree:lang())
          end
        end
      end
    end
  end)
  return groups
end

--- Split a line into highlighted chunks, with tabs expanded to their width.
---@param buf integer
---@param lnum integer
---@param from integer first byte to show, 1-based
---@param chunks table[]
---@param width integer screen column the text starts at
local function append_line(buf, lnum, from, chunks, width)
  local line = vim.fn.getline(lnum)
  local groups = line_highlights(buf, lnum - 1, #line)
  local text, current, key = "", {}, nil
  local function flush()
    if text ~= "" then
      chunks[#chunks + 1] = #current > 0 and { text, current } or { text }
      text = ""
    end
  end
  local col = from
  while col <= #line do
    local size = vim.str_utf_end(line, col) + 1
    local char = line:sub(col, col + size - 1)
    local cells = vim.fn.strdisplaywidth(char, width)
    local group = groups[col] or {}
    -- Uncaptured text keeps the Folded highlight.
    local group_key = table.concat(group, "\0")
    if group_key ~= key then
      flush()
      current, key = group, group_key
    end
    text = text .. (char == "\t" and (" "):rep(cells) or char)
    width = width + cells
    col = col + size
  end
  flush()
end

--- Highlight for the dots: the worst error or warning that the fold hides.
---@param buf integer
---@param first integer
---@param last integer
---@return string
local function dots_highlight(buf, first, last)
  local lines = severities[buf]
  if not lines then
    lines = {}
    for _, item in ipairs(vim.diagnostic.get(buf, { severity = { min = vim.diagnostic.severity.WARN } })) do
      local lnum = item.lnum + 1
      lines[lnum] = math.min(lines[lnum] or item.severity, item.severity)
    end
    severities[buf] = lines
  end
  local worst
  for lnum, severity in pairs(lines) do
    if lnum >= first and lnum <= last then
      worst = math.min(worst or severity, severity)
    end
  end
  if worst == vim.diagnostic.severity.ERROR then
    return "PhenixFoldError"
  end
  return worst and "PhenixFoldWarn" or "PhenixFoldDots"
end

--- 'foldtext': `func main() { ··· }` in the colours of the code itself.
---@return table[]
function M.foldtext()
  local buf = vim.api.nvim_get_current_buf()
  local first, last = vim.v.foldstart, vim.v.foldend
  local chunks = {}
  append_line(buf, first, 1, chunks, 0)
  chunks[#chunks + 1] = { " ··· ", dots_highlight(buf, first, last) }

  local line = vim.fn.getline(last)
  if closer(line) then
    append_line(buf, last, #line:match("^%s*") + 1, chunks, 0)
  end
  return chunks
end

---@param buf integer
function M.diagnostics_changed(buf)
  severities[buf] = nil
end

--- Close import blocks in a window that shows the top of a newly opened file.
--- A file opened at a location keeps its imports open: they may be the target.
---@param win integer
local function close_imports(win)
  if vim.api.nvim_win_get_cursor(win)[1] ~= 1 then
    return
  end
  -- Evaluating a level makes vim.lsp.foldexpr() schedule its own activation,
  -- which vim.lsp.foldclose() needs.
  vim.api.nvim_win_call(win, function()
    vim.fn.foldlevel(1)
  end)
  local buf = vim.api.nvim_win_get_buf(win)
  vim.schedule(function()
    if vim.api.nvim_win_is_valid(win) and vim.api.nvim_win_get_buf(win) == buf then
      vim.lsp.foldclose("imports", win)
    end
  end)
end

--- Record whether `buf` has LSP folds and recompute them where it is shown.
---@param buf integer
---@param ignore? integer client that is detaching
function M.refresh(buf, ignore)
  local clients = vim.lsp.get_clients({ bufnr = buf, method = "textDocument/foldingRange" })
  local active = vim.iter(clients):any(function(client)
    return client.id ~= ignore
  end) or nil
  if lsp_buffers[buf] == active then
    return
  end
  lsp_buffers[buf] = active
  if not vim.api.nvim_buf_is_loaded(buf) then
    return
  end
  for _, win in ipairs(vim.fn.win_findbuf(buf)) do
    if vim.wo[win].foldmethod == "expr" then
      -- Setting the method again recomputes levels and keeps closed folds closed.
      vim.wo[win][0].foldmethod = "expr"
      if active then
        close_imports(win)
      end
    end
  end
end

---@param buf integer
function M.forget(buf)
  lsp_buffers[buf] = nil
  severities[buf] = nil
end

return M
