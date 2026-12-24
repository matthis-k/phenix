local folds = require("phenix.folds")
local win = vim.api.nvim_get_current_win()
local original = vim.api.nvim_get_current_buf()

local function open(filetype, lines)
  local buf = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_set_current_buf(buf)
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  vim.bo[buf].filetype = filetype
  vim.wo[win][0].foldmethod = "expr"
  vim.wo[win][0].foldexpr = "v:lua.require'phenix.folds'.foldexpr()"
  vim.wo[win][0].foldtext = "v:lua.require'phenix.folds'.foldtext()"
  vim.wo[win][0].foldlevel = 99
  return buf
end

local function range(lnum)
  return { vim.fn.foldclosed(lnum), vim.fn.foldclosedend(lnum) }
end

local function expect(actual, wanted, message)
  assert(vim.deep_equal(actual, wanted), message .. ": " .. vim.inspect(actual))
end

local function await_fold(lnum)
  assert(vim.wait(3000, function()
    return vim.fn.foldlevel(lnum) > 0
  end, 10), "no fold appeared at line " .. lnum)
end

-- The real Lua server would replace the treesitter folds under test as soon as
-- it attaches, and it needs seconds to answer with its own.
vim.lsp.enable("lua_ls", false)

-- Treesitter: the first and the closing line, coloured as code.
local lua_buf = open("lua", { "local function f(x)", "  if x then", "    return 1", "  end", "end" })
await_fold(1)
vim.cmd("1foldclose")
expect(range(1), { 1, 5 }, "treesitter fold")
assert(vim.fn.foldtextresult(1) == "local function f(x) ··· end", vim.fn.foldtextresult(1))
vim.cmd.redraw({ bang = true })
local position = vim.fn.screenpos(win, 1, 1)
local row = vim.api.nvim_win_get_position(win)[1] + 1
local text = ""
for col = 1, vim.o.columns do
  text = text .. vim.fn.screenstring(position.row > 0 and position.row or row, col)
end
assert(text:find("local function f(x) ··· end", 1, true), "fold line must be drawn: " .. text)

local chunk_groups = {}
vim.api.nvim_win_call(win, function()
  -- v:foldstart is read-only, so observe the chunks through the real option.
  _G.phenix_fold_probe = function()
    local chunks = folds.foldtext()
    for _, chunk in ipairs(chunks) do
      chunk_groups[vim.trim(chunk[1])] = chunk[2]
    end
    return chunks
  end
  vim.wo[win][0].foldtext = "v:lua.phenix_fold_probe()"
  vim.fn.foldtextresult(1)
end)
_G.phenix_fold_probe = nil
assert(vim.tbl_contains(chunk_groups["end"] or {}, "@keyword.function.lua"), vim.inspect(chunk_groups))
assert(chunk_groups["···"] == "PhenixFoldDots", "dots need their own highlight")

-- A language server whose ranges stop above the closing line.
local function serve(ranges)
  return function()
    local stopped = false
    return {
      request = function(method, _, callback)
        if method == "initialize" then
          callback(nil, { capabilities = { foldingRangeProvider = true } })
        elseif method == "textDocument/foldingRange" then
          callback(nil, ranges)
        else
          callback(nil, nil)
        end
        return true, 1
      end,
      notify = function()
        return true
      end,
      is_closing = function()
        return stopped
      end,
      terminate = function()
        stopped = true
      end,
    }
  end
end

local function attach(buf, ranges)
  -- Clients of the same name would be shared, along with their ranges.
  local id = assert(vim.lsp.start({
    name = "phenix-folds-test",
    cmd = serve(ranges),
  }, {
    bufnr = buf,
    reuse_client = function()
      return false
    end,
  }))
  assert(vim.wait(3000, function()
    return vim.lsp.buf_is_attached(buf, id)
  end, 10), "test server did not attach")
  return id
end

local code = {
  "func f() {", -- 1
  "\tif a {", -- 2
  "\t\tb()", -- 3
  "\t} else {", -- 4
  "\t\tc()", -- 5
  "\t}", -- 6
  "}", -- 7
  "", -- 8
  "func g() {", -- 9
  "\td()", -- 10
  "}", -- 11
}

local function check_code(message)
  await_fold(1)
  vim.cmd("normal! zR")
  vim.cmd("2foldclose")
  expect(range(2), { 2, 3 }, message .. ": else must stay outside")
  vim.cmd("4foldclose")
  expect(range(4), { 4, 6 }, message .. ": else branch")
  local indent = (" "):rep(vim.fn.indent(4))
  assert(vim.fn.foldtextresult(4) == indent .. "} else { ··· }", vim.fn.foldtextresult(4))
  vim.cmd("normal! zR")
  vim.cmd("1foldclose")
  expect(range(1), { 1, 7 }, message .. ": outer function")
  vim.cmd("9foldclose")
  expect(range(9), { 9, 11 }, message .. ": following function")
  assert(vim.fn.foldtextresult(9) == "func g() { ··· }", vim.fn.foldtextresult(9))
end

local short = open("phenixfoldtest", code)
attach(short, {
  { startLine = 0, endLine = 5 },
  { startLine = 1, endLine = 2 },
  { startLine = 3, endLine = 4 },
  { startLine = 8, endLine = 9 },
})
check_code("ranges without closing lines")

local full = open("phenixfoldtest", code)
local full_client = attach(full, {
  { startLine = 0, endLine = 6 },
  { startLine = 1, endLine = 2 },
  { startLine = 3, endLine = 5 },
  { startLine = 8, endLine = 10 },
})
check_code("ranges with closing lines")

-- Losing the server returns the buffer to treesitter, here without any folds.
vim.lsp.buf_detach_client(full, full_client)
assert(vim.wait(3000, function()
  return vim.fn.foldlevel(1) == 0
end, 10), "folds must leave with their server")

-- Import blocks close when their server attaches, unless the file was opened
-- at another line.
local imports = { "import a", "import b", "import c", "", "func f() {", "\tg()", "}" }
local import_ranges = {
  { startLine = 0, endLine = 2, kind = "imports" },
  { startLine = 4, endLine = 6 },
}
local top = open("phenixfoldtest", imports)
attach(top, import_ranges)
assert(vim.wait(3000, function()
  return vim.fn.foldclosed(1) == 1
end, 10), "imports must close")
expect(range(1), { 1, 3 }, "imports fold")
assert(vim.fn.foldclosed(5) == -1, "only imports may close")

local jumped = open("phenixfoldtest", imports)
vim.api.nvim_win_set_cursor(win, { 2, 0 })
attach(jumped, import_ranges)
await_fold(1)
vim.wait(200)
assert(vim.fn.foldclosed(2) == -1, "imports must stay open under a jump target")

-- The dots show the worst error or warning inside the fold, and follow changes.
local function dots()
  local found
  _G.phenix_fold_probe = function()
    local chunks = folds.foldtext()
    for _, chunk in ipairs(chunks) do
      found = vim.trim(chunk[1]) == "···" and chunk[2] or found
    end
    return chunks
  end
  vim.wo[win][0].foldtext = "v:lua.phenix_fold_probe()"
  vim.fn.foldtextresult(5)
  _G.phenix_fold_probe = nil
  return found
end
vim.cmd("5foldclose")
local namespace = vim.api.nvim_create_namespace("phenix-folds-test")
local function diagnose(...)
  local items = {}
  for _, item in ipairs({ ... }) do
    items[#items + 1] = { lnum = item[1], col = 0, message = "test", severity = item[2] }
  end
  vim.diagnostic.set(namespace, jumped, items)
end
local severity = vim.diagnostic.severity
assert(dots() == "PhenixFoldDots", "clean fold")
diagnose({ 5, severity.WARN }, { 5, severity.ERROR })
assert(dots() == "PhenixFoldError", "the worst severity must win")
diagnose({ 5, severity.WARN }, { 0, severity.ERROR })
assert(dots() == "PhenixFoldWarn", "problems outside the fold must not count")
diagnose({ 5, severity.HINT })
assert(dots() == "PhenixFoldDots", "hints must not colour the dots")
vim.diagnostic.reset(namespace, jumped)

-- A server in one buffer must not take treesitter folds from another.
vim.api.nvim_set_current_buf(lua_buf)
await_fold(1)

vim.api.nvim_set_current_buf(original)
for _, client in ipairs(vim.lsp.get_clients({ name = "phenix-folds-test" })) do
  client:stop(true)
end
for _, buf in ipairs({ lua_buf, short, full, top, jumped }) do
  vim.api.nvim_buf_delete(buf, { force = true })
end
vim.lsp.enable("lua_ls", true)
print("phenix-folds regressions passed")
