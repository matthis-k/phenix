-- The review shows every change, whatever the explanation or a setting says.
local git = require("phenix.review.git")
local guide = require("phenix.review.guide")
local comment = require("phenix.review.comment")
local page = require("phenix.review.page")
local paint = require("phenix.review.paint")
local record = require("phenix.review.record")
local sides = require("phenix.review.sides")

local project = vim.fn.tempname()
vim.fn.mkdir(project, "p")

local function run(...)
  local output, problem = git.run(project, { "-c", "user.name=test", "-c", "user.email=test@localhost",
    "-c", "commit.gpgsign=false", "-c", "diff.orderFile=/dev/null", ... })
  return vim.trim(assert(output, problem))
end

local function write(path, text)
  local file = assert(io.open(project .. "/" .. path, "wb"))
  file:write(text)
  file:close()
end

local function commit(message)
  run("add", "--all")
  run("commit", "--quiet", "--message", message)
  return run("rev-parse", "HEAD")
end

local function hunks(from, to)
  return assert(git.hunks(project, from, to))
end

local function named(list)
  return vim.tbl_map(function(hunk)
    return ("%s -%d,%d +%d,%d"):format(hunk.path, hunk.old[1], hunk.old[2], hunk.new[1], hunk.new[2])
      .. (hunk.about and " " .. hunk.about or "")
  end, list)
end

local function equal(found, wanted)
  assert(vim.deep_equal(found, wanted), vim.inspect(found))
end

local function numbered(first, last)
  return first .. "\n" .. ("same\n"):rep(20) .. last .. "\n"
end

run("init", "--quiet", "--initial-branch=main")
write("a b", numbered("one", "two"))
write("spaces", "x\n")
write("script", "echo\n")
write("end", "last\n")
write("ünï", "diff --git a/x b/x\n")
local base = commit("base")

-- Settings that would hide or rename something.
run("config", "diff.noprefix", "true")
run("config", "diff.external", "true")
run("config", "diff.context", "0")
run("config", "diff.orderFile", "nowhere")
write(".gitattributes", "spaces -diff\n")
write("a b", numbered("ONE", "TWO"))
write("spaces", "x \n")
write("end", "last")
write("empty", "")
write("binary", "\0\1")
write("ünï", "@@ -1 +1 @@\n")
assert(vim.uv.fs_chmod(project .. "/script", 493))
run("switch", "--quiet", "--create", "work")
local first = commit("first")

local all = hunks(base, first)
equal(named(all), {
  ".gitattributes -0,0 +1,1 new file",
  "a b -1,4 +1,4",
  "a b -19,4 +19,4",
  "binary -0,0 +0,0 new file, binary file",
  "empty -0,0 +0,0 new file",
  "end -1,1 +1,1 no newline at the end",
  "script -0,0 +0,0 mode 100644 to 100755",
  -- Its attribute hides the lines from Git, not from the two sides.
  "spaces -0,0 +0,0 binary file",
  "ünï -1,1 +1,1",
})
assert(all[3].at[1] == 22 and all[3].at[2] == 22, vim.inspect(all[3]))
assert(all[2].added == 1 and all[2].removed == 1)
equal(git.lines(project, first, "spaces"), { "x " })
equal(git.lines(project, base, "spaces"), { "x" })
equal(git.lines(project, base, "empty"), {})
assert(git.lines(project, first, "binary")[1]:find("^Binary file, 2 bytes"))

-- What no segment names, or names wrongly, is in the rest.
local function place(hunk) return { path = hunk.path, old = hunk.old, new = hunk.new } end
local segments = { { title = "Both", text = "", hunks = { place(all[3]), place(all[2]),
  { path = "a b", old = { 1, 4 }, new = { 1, 5 } } } } }
local arranged, rest = guide.arrange(all, segments)
equal(arranged[1].hunks, { 3, 2 })
equal(rest, { 1, 4, 5, 6, 7, 8, 9 })

-- After another commit only equal hunks stay explained, wherever they are now.
write("a b", "new\n" .. numbered("ONE", "Two"))
local second = commit("second")
local later = hunks(base, second)
local again
again, rest = guide.arrange(later, { { title = "", text = "", hunks = { place(all[3]), place(all[7]) } } }, all)
equal(vim.tbl_map(function(index) return later[index].path end, again[1].hunks), { "script" })
assert(#rest == #later - 1)

-- A merge conflict changes nothing in the checkout.
run("switch", "--quiet", "main")
write("a b", numbered("mine", "two"))
local mine = commit("mine")
local merged, problem = git.merge(project, second)
assert(not merged and problem:find("conflicts with your checkout in a b", 1, true), problem)
assert(run("rev-parse", "HEAD") == mine and run("status", "--porcelain") == "")
assert(not git.discard(project, "work", first), "the branch has a later commit")
assert(git.discard(project, "work", second))
assert(git.commit(project, "refs/heads/work") == nil)

local change = { project = project, branch = "work" }
local ref = { path = "a b", side = "new", first = 1, last = 2, commit = first, code = { "```", "x" } }
local note = { id = "1", text = "a b:1-2 Why?", about = "Both", refs = { ref } }
record.write(change, { notes = { note }, viewed = {}, sent = first })
equal(record.read(change), { notes = { note }, viewed = {}, sent = first })
record.forget(change)
equal(record.read(change), { notes = {}, viewed = {} })
equal(vim.split(comment.message("Please:", { note, { text = "Split it", about = comment.WHOLE, refs = {} } }), "\n"), {
  "Please:", "", "1. On \"Both\": a b:1-2 Why?", "a b:1-2, commit " .. first:sub(1, 12) .. ":", "````", "```", "x", "````",
  "", "2. On \"The whole change\": Split it",
})

-- The page has every line of every hunk once, whatever the explanation names.
local lines = {}
for _, row in ipairs(page.compose({
  change = { commit = first, findings = {}, checks = {} }, hunks = all, order = {}, rest = { 1, 4, 5, 6, 7, 8, 9 },
  keys = vim.tbl_map(tostring, vim.fn.range(1, #all)), record = { notes = {}, viewed = {} },
  guide = { commit = first, overview = "" },
  segments = { { title = "Both", text = "", hunks = { 3, 2 } }, { title = "Again", text = "", hunks = { 2 } } },
}, 80)) do
  if row.sign ~= nil then lines[#lines + 1] = row.sign .. row.text end
end
local wanted = {}
for _, index in ipairs({ 3, 2, 1, 4, 5, 6, 7, 8, 9 }) do
  local body = all[index].text:match("\n@@ [^\n]*\n(.*)") or all[index].text:match("^@@ [^\n]*\n(.*)") or ""
  for line in body:gmatch("([^\n]*)\n") do
    if line:sub(1, 1) ~= "\\" then wanted[#wanted + 1] = line end
  end
end
equal(lines, wanted)

-- Side by side, too, whatever is long, wide or invisible in a line.
run("switch", "--quiet", "--create", "sides")
write("code", table.concat({ "a = 1", "call(old)", ("long "):rep(40), "\ttab\tand  ", "same", "gone", "", "end" }, "\n") .. "\n")
local before = commit("before")
write("code", table.concat({ "first", "a = 2", "call(new)", ("lang "):rep(40) .. "  ", "\t\ttäb→\r", ("宽"):rep(90), "same",
  " ", "x", "end" }, "\n") .. "\n")
local both = hunks(before, commit("after"))
local function composed(width, stacked)
  return page.compose({ stacked = stacked, change = { commit = first, findings = {}, checks = {} }, hunks = both, order = {},
    rest = { 1 }, keys = { "1" }, record = { notes = {}, viewed = {} }, segments = {} }, width)
end
local wide, fits = composed(150)
assert(fits and not select(2, composed(100)))
local shown = { old = {}, new = {} }
for _, row in ipairs(wide) do
  if row.cells ~= nil then
    assert(vim.fn.strdisplaywidth(row.text) <= 150 - 8 - 2, "a line does not fit")
    for side, cell in pairs(row.cells) do
      assert(cell.from == #(shown[side][cell.number] or ""), "a part is missing")
      shown[side][cell.number] = (shown[side][cell.number] or "") .. cell.source:sub(cell.from + 1, cell.to)
      -- What the page shows of the part is in its place, without spaces at the end.
      if cell.to > cell.from then
        local from, to = sides.place(cell, cell.from, cell.to)
        assert(vim.trim(row.text:sub(from + 1, to)) == vim.trim(cell.text), row.text)
      end
    end
  end
end
equal(shown.old, git.lines(project, before, "code"))
equal(shown.new, git.lines(project, "sides", "code"))
local pairs_of = {}
for _, row in ipairs(wide) do
  if row.cells and row.cells.old and row.cells.new and row.cells.old.from == 0 then
    pairs_of[row.cells.old.source] = row.cells.new.source
  end
end
assert(pairs_of["a = 1"] == "a = 2" and pairs_of["call(old)"] == "call(new)", vim.inspect(pairs_of))
for _, row in ipairs((composed(150, true))) do assert(row.cells == nil) end

-- Difftastic says nothing about layout, and too much about text.
local found = paint.parse(vim.json.encode({ language = "Text", chunks = { { {
  lhs = { line_number = 0, changes = { { start = 0, ["end"] = 3, content = "one" }, { start = 4, ["end"] = 7, content = "two" } } },
  rhs = { line_number = 1, changes = { { start = 0, ["end"] = 3, content = "one" }, { start = 4, ["end"] = 5, content = "2" } } },
} } } }), { old = { "one two" }, new = { "", "one 2" } })
equal(found, { old = { { { 4, 7 } } }, new = { [2] = { { 4, 5 } } }, structural = false })

vim.fn.delete(project, "rf")
print("phenix-review checks passed")
