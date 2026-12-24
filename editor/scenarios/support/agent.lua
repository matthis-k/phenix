-- An agent with managed sessions that answers from a script. The scenarios of
-- the chat run it with `nvim -l`, because a scenario has no sign-in.
local META = "io.github.matthis-k.phenix-ai/"
local ANSWER = table.concat({
  "There are three ways:", "",
  "1. One process per session.",
  "2. One service for all of them. They share",
  "   the connections.",
  "3. Load on demand.", "",
  "I would take the second one.", "",
}, "\n")
local sessions, order = {}, {}

local function send(message)
  message.jsonrpc = "2.0"
  io.stdout:write(vim.json.encode(message), "\n")
  io.stdout:flush()
end

local function describe(session)
  return { parent = session.parent or vim.NIL, name = session.name or vim.NIL,
    state = session.state, model = "scripted", queued = 0 }
end

local function changed(session, state)
  session.state = state
  send({ method = "_phenix/session/changed",
    params = vim.tbl_extend("force", describe(session), { sessionId = session.id }) })
end

local function create(cwd, parent, name)
  local session = { id = "s-" .. (#order + 1), cwd = cwd, parent = parent, name = name,
    state = "idle", log = {} }
  sessions[session.id], order[#order + 1] = session, session
  return session
end

local function update(session, kind, content, origin)
  local value = { sessionUpdate = kind, content = content,
    _meta = origin and { [META .. "origin"] = origin } or nil }
  table.insert(session.log, value)
  if session.open then
    send({ method = "session/update", params = { sessionId = session.id, update = value } })
  end
end

local function turn(session, prompt, answer, origin)
  changed(session, "running")
  local words = ""
  for _, block in ipairs(prompt) do
    update(session, "user_message_chunk", block, origin)
    words = words .. (block.text or "")
  end
  if answer == nil then
    answer = ANSWER
    if #prompt > 1 then answer = "I see " .. (#prompt - 1) .. " picture." end
    if words:find("split", 1, true) then answer = "I started two sessions." end
  end
  for word in answer:gmatch("%S*%s*") do
    if word ~= "" then
      vim.uv.sleep(5)
      update(session, "agent_message_chunk", { type = "text", text = word })
    end
  end
  changed(session, "idle")
  if session.parent == nil and words:find("split", 1, true) then
    for _, name in ipairs({ "review the parser", "write the tests" }) do
      local worker = create(session.cwd, session.id, name)
      turn(worker, { { type = "text", text = "Please " .. name .. "." } }, "Done: " .. name .. ".",
        { kind = "agent", session = session.id, name = "orchestrator" })
    end
  end
end

local methods = {
  initialize = function()
    return { protocolVersion = 1, agentCapabilities = { loadSession = true,
      sessionCapabilities = { list = vim.empty_dict() }, promptCapabilities = { image = true },
      _meta = { [META .. "managedSessions"] = true } } }
  end,
  ["session/new"] = function(params)
    local session = create(params.cwd)
    session.open = true
    return { sessionId = session.id }
  end,
  ["session/list"] = function()
    return { sessions = vim.tbl_map(function(session)
      return { sessionId = session.id, cwd = session.cwd, title = session.id,
        _meta = { [META .. "agent"] = describe(session) } }
    end, order) }
  end,
  ["session/load"] = function(params)
    local session = sessions[params.sessionId]
    for _, value in ipairs(session.log) do
      send({ method = "session/update", params = { sessionId = session.id, update = value,
        _meta = { [META .. "replay"] = true } } })
    end
    session.open = true
    return vim.empty_dict()
  end,
  ["session/prompt"] = function(params)
    turn(sessions[params.sessionId], params.prompt)
    return { stopReason = "end_turn" }
  end,
}

for line in io.lines() do
  local message = vim.json.decode(line)
  local method = methods[message.method]
  if message.id ~= nil and method ~= nil then
    send({ id = message.id, result = method(message.params) })
  elseif message.id ~= nil and message.method ~= nil then
    send({ id = message.id, error = { code = -32601, message = "Not in the script" } })
  end
end
