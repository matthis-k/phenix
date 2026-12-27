-- P1 implementation of the existing Neovim runtime interface.
-- State is a projection of ACP journal updates, never an agent state store.
local Client = require("phenix_client")
local ACP = require("phenix_client.acp")
local Config = require("phenix_nvim.config")
local waiting = require("phenix_nvim.waiting")
local LastModel = require("phenix_nvim.last_model")
local Transcript = require("phenix_client.transcript")
local auth_ui = require("phenix_nvim.ui.auth")
local reference = require("phenix_nvim.reference")
local session_title = require("phenix_nvim.session_title")

local M = {}
local state = {
  connection = "disconnected",
  client = nil,
  error = nil,
  active = nil,
  known = {},
  turns = {},
  permissions = {},
  -- Monotone local intent sequence: late session/new or session/load results
  -- may be observed but cannot replace a newer user-selected active session.
  active_revision = 0,
  replay_revision = {},
  -- Sessions whose replay was asked for and has not ended.
  loading = {},
  -- What this editor chose or was told per session: { label, selection? }.
  models = {},
  -- How many prompts of this editor wait for their response, per session.
  running = {},
  -- What a host with managed sessions says about each: phenix.Agent.
  agents = {},
  -- Prompts that wait until the session is free, per session, oldest first.
  queued = {},
  -- Per account: phenix.Usage, plus when to ask again.
  usage = {},
  -- Sessions whose last prompt failed because of a usage limit.
  refused = {},
  -- Sessions that work for another plugin and were not opened as a chat.
  background = {},
  -- Per session, the files that the user already refused to share with it.
  withheld = {},
  -- What each session did last: phenix.Step.
  steps = {},
  -- Started sessions that could not be followed. The user can still open them.
  refusing = {},
  listeners = {},
  projection = Transcript.new(),
  pending = {},
  waiting = {},
}

local function dismiss_permission(id)
  local entry = state.permissions[id]
  state.permissions[id] = nil
  if entry and entry.dialog and entry.dialog.close then entry.dialog.close() end
end

local function dismiss_session(session)
  for id, entry in pairs(state.permissions) do
    if not session or entry.session == session then dismiss_permission(id) end
  end
end

local function emit(kind, value)
  local callbacks = {}
  for _, fn in ipairs(state.listeners) do callbacks[#callbacks + 1] = fn end
  for _, fn in ipairs(callbacks) do
    local ok, err = pcall(fn, kind, value)
    if not ok then vim.schedule(function() vim.notify(tostring(err), vim.log.levels.ERROR) end) end
  end
end

local function unavailable(feature, callback)
  local err = { kind = "unsupported", message = "P1 does not expose " .. feature }
  if callback then callback(nil, err) end
end

local function flush_waiters(value, err)
  local waiting = state.waiting
  state.waiting = {}
  for _, fn in ipairs(waiting) do fn(value, err) end
end

-- Each asynchronous operation belongs to the client generation that
-- admitted it. A late reply from a retired connection must not mutate the
-- projection, active session or the new connection's visible state.
local function current_client(client)
  return state.client == client and state.connection == "ready"
end

local function retired_reply(client, callback)
  if current_client(client) then return false end
  if callback then
    callback(nil, { kind = "disconnected", message = "Phenix connection changed before the operation completed" })
  end
  return true
end

-- Whether the user already refused what the agent asks for. The question ends with
-- the path as the agent wrote it. Other files with the same name count, too; a name
-- that is not found, such as that of a link, leaves the question to the user.
local function withheld(event)
  local title = event.tool_call.title or ""
  local asked = title:match(".* · (.*)$") or title
  for _, path in ipairs(state.withheld[event.session_id] or {}) do
    if asked:find(vim.fs.basename(path), 1, true) then return true end
  end
  return false
end

local function connected(callback)
  if state.connection == "ready" and state.client then
    callback(state.client)
  else
    M.connect(function(_, err)
      if err then
        callback(nil, err)
      else
        callback(state.client)
      end
    end)
  end
end

local function resolved_config()
  -- Packaged commands are usable before explicit frontend setup. Use the
  -- same installed defaults as setup rather than an independent PATH fallback.
  return state.config or Config.get()
end

local function managed(client)
  return ((client and client:capabilities() or {}).session_operations or {}).managed == true
end

local function learn_agent(session_id, agent)
  local before = state.agents[session_id]
  state.agents[session_id] = agent
  if before and agent.model ~= before.model and (agent.instead_of or before.instead_of) then
    -- The runtime changed the model, not this editor.
    state.models[session_id] = nil
  end
  if agent.parent then session_title.name(session_id, agent.name) end
  if agent.model and not state.models[session_id] then
    state.models[session_id] = { label = agent.model }
  end
end

---@class phenix.Step
---@field began? integer when the turn began, in milliseconds since 1970
---@field last? integer when something happened last
---@field call? { id: string, title: string, input: any } the tool that runs now
---@field writing boolean whether the answer is coming

local function note_step(event)
  local update, time = event.update, event.time or not event.replay and os.time() * 1000 or nil
  local step = state.steps[event.session_id] or { writing = false }
  state.steps[event.session_id] = step
  step.last = time or step.last
  local kind = update.sessionUpdate
  if kind == "user_message_chunk" then
    step.began, step.call, step.writing = time, nil, false
  elseif kind == "agent_message_chunk" then
    step.writing = true
  elseif kind == "tool_call" then
    step.call, step.writing = { id = update.toolCallId, title = update.title, input = update.rawInput }, false
  elseif kind == "tool_call_update" and step.call and step.call.id == update.toolCallId then
    step.call = nil
  end
end

---What a session does now, as far as this editor follows it.
---@return phenix.Step?
function M.step(session_id)
  return state.steps[session_id]
end

local soon = false

-- For sessions that work behind a chat. Several of them can stream at once.
local function emit_soon()
  if soon then return end
  soon = true
  vim.defer_fn(function()
    soon = false
    emit("sessions")
    emit("status", M.status())
  end, 100)
end

local function unqueue(session_id, text)
  local waiting = state.queued[session_id] or {}
  for index, item in ipairs(waiting) do
    if item == text then
      table.remove(waiting, index)
      return
    end
  end
end

function M.active()
  return resolved_config().backend == "p1"
end

function M.configure(config)
  state.config = config
end

function M.on_event(callback)
  state.listeners[#state.listeners + 1] = callback
  return function()
    for i, fn in ipairs(state.listeners) do
      if fn == callback then table.remove(state.listeners, i); return end
    end
  end
end

function M.connect(callback)
  if state.connection == "ready" then
    if callback then callback(state.client, nil) end
    return
  end
  if state.connection == "failed" then
    -- Retire only callbacks from the failed generation. A retry callback
    -- belongs to the replacement connection, never to the old waiters.
    M.disconnect()
  end
  if callback then state.waiting[#state.waiting + 1] = callback end
  if state.connection == "connecting" then return end
  state.connection = "connecting"
  state.error = nil
  emit("status", M.status())
  local config = resolved_config()
  local client = Client.new(ACP.new({
    command = config.command,
    args = config.args or {},
    cwd = vim.fn.getcwd(),
  }))
  state.client = client
  client:on("connection.failed", function(event)
    if state.client ~= client then return end
    state.connection = "failed"
    dismiss_session()
    state.error = event.error or { kind = "transport", message = "Phenix disconnected" }
    emit("status", M.status())
  end)
  client:on("permission.cancelled", function(event)
    if state.client ~= client then return end
    dismiss_permission(event.request_id)
    emit("status", M.status())
  end)
  client:on("permission.requested", function(event)
    if state.client ~= client then return end
    if withheld(event) then
      local refusal
      for _, option in ipairs(event.options) do
        if option.kind == "reject_once" then refusal = option.optionId end
      end
      client:respond_permission(event.request_id, refusal)
      return
    end
    -- Neovim owns the dialog; the ACP response is restricted to the
    -- request and choices supplied by Phenix.
    local entry = { session = event.session_id }
    if event.session_id ~= state.active then
      event = vim.tbl_extend("force", event, { session_title = session_title.title(event.session_id) })
    end
    state.permissions[event.request_id] = entry
    emit("status", M.status())
    vim.schedule(function()
      if state.client ~= client or state.permissions[event.request_id] ~= entry then return end
      local function respond(option_id)
        if state.client ~= client or state.permissions[event.request_id] ~= entry then return end
        state.permissions[event.request_id] = nil
        emit("status", M.status())
        client:respond_permission(event.request_id, option_id, function(_, err)
          if err and err.kind ~= "not_found" then
            vim.notify(err.message or tostring(err), vim.log.levels.ERROR)
          end
        end)
      end
      local ok, dialog = pcall(require("phenix_nvim.interaction").acp_permission, event, respond)
      if not ok then respond(nil)
      elseif type(dialog) == "table" then entry.dialog = dialog end
    end)
  end)
  client:on("models.changed", function(event)
    if state.client ~= client then return end
    -- A catalog update is runtime state, not a locally accepted selection.
    -- Pass revocations through even when the affected session is not active.
    emit("models", {
      session_id = event.session_id,
      catalog = event.catalog and vim.deepcopy(event.catalog) or nil,
    })
    if event.session_id == state.active then emit("status", M.status()) end
  end)
  client:on("session.changed", function(event)
    if state.client ~= client then return end
    local before = state.agents[event.session_id]
    learn_agent(event.session_id, event.agent)
    waiting.tell(event.session_id, before, event.agent)
    -- A closed session is loaded again when it is needed.
    if event.agent.state == "stored" then state.known[event.session_id] = nil end
    if event.agent.state == "running" then M.follow_workers(event.agent.parent, { running = true }) end
    emit("status", M.status())
  end)
  client:on("session.updated", function(event)
    if state.client ~= client then return end
    local loading = state.loading[event.session_id]
    if loading then
      -- An update from before the replay is part of the replay too.
      if event.replay then
        loading.replayed = true
      elseif managed(client) and not loading.replayed then
        return
      end
    end
    local content = event.update.sessionUpdate == "user_message_chunk" and event.update.content
    if type(content) == "table" and content.type == "text" then
      session_title.name(event.session_id, (reference.parse(content.text)), true)
      if not event.replay then unqueue(event.session_id, content.text) end
    end
    if state.projection:apply(event) then
      note_step(event)
      if event.session_id ~= state.active and (state.agents[event.session_id] or {}).parent then
        emit_soon()
      else
        emit("sessions")
        emit("status", M.status())
      end
    end
  end)
  client:start(function(_, err)
    if state.client ~= client then return end
    if err then
      state.error = err
      state.connection = "failed"
      state.client = nil
      client:close()
      flush_waiters(nil, err)
    else
      state.connection = "ready"
      flush_waiters(client, nil)
    end
    emit("status", M.status())
  end)
end

function M.disconnect()
  local client = state.client
  state.client = nil
  state.connection = "disconnected"
  state.error = nil
  state.active = nil
  state.active_revision = state.active_revision + 1
  state.known = {}
  state.turns = {}
  state.models = {}
  state.running = {}
  state.agents = {}
  state.queued = {}
  state.loading = {}
  state.usage = {}
  state.refused = {}
  state.background = {}
  state.withheld = {}
  state.steps = {}
  state.refusing = {}
  dismiss_session()
  state.replay_revision = {}
  state.projection = Transcript.new()
  if client then client:close() end
  flush_waiters(nil, { kind = "disconnected", message = "Phenix connection closed" })
  emit("sessions")
  emit("status", M.status())
end

local function management_of(client)
  return (client and client:capabilities() or {}).management or {}
end

local USAGE_INTERVAL = 60

local function usage_key(account)
  return account.provider_id .. "/" .. account.connection_id .. "/" .. (account.profile_id or "")
end

-- The model of a session as the runtime takes it, if this editor chose it or the
-- runtime tells it.
local function selection_of(session_id)
  local model, agent = state.models[session_id], state.agents[session_id]
  return model and model.selection or agent and agent.selection
end

---What a session draws from, or what the next one will.
local function account_of(session_id)
  if session_id == nil then
    local last = LastModel.get()
    return last and last.selection
  end
  local agent = state.agents[session_id]
  return selection_of(session_id) or agent and agent.account
end

-- Ask after `delay` seconds how much an account has left. A later call replaces
-- a waiting one. Usage is information only: a failure keeps the last report and
-- never interrupts the user.
---@param done? fun(usage: phenix.Usage)
local function refresh_usage(client, account, delay, done)
  if account == nil or management_of(client).usage_reports ~= true then return end
  local key = usage_key(account)
  local entry = state.usage[key] or { windows = {} }
  state.usage[key] = entry
  entry.request = (entry.request or 0) + 1
  local request = entry.request
  local function current() return state.client == client and state.usage[key] == entry end
  local function ask()
    if not current() or entry.request ~= request then return end
    entry.asked_at = os.time()
    client:provider_usage(account, function(report)
      if not current() or not report then return end
      entry.reported, entry.observed_at = report.reported, report.observed_at
      entry.windows = report.windows
      emit("status", M.status())
      if done then done(vim.deepcopy(entry)) end
      -- The numbers change by themselves only at a reset.
      local now, reset = os.time(), nil
      for _, window in ipairs(entry.windows) do
        if window.resets_at and window.resets_at > now then
          reset = math.min(reset or window.resets_at, window.resets_at)
        end
      end
      local shown = account_of(state.active)
      if reset and shown and usage_key(shown) == key then
        refresh_usage(client, account, reset - now + 5)
      end
    end)
  end
  if delay > 0 then vim.defer_fn(ask, delay * 1000) else ask() end
end

-- Reading usage can start a process, so do it at most once a minute.
local function refresh_usage_soon(client, account, done)
  local entry = account and state.usage[usage_key(account)]
  local wait = entry and entry.asked_at
    and math.max(0, entry.asked_at + USAGE_INTERVAL - os.time()) or 0
  if wait > 0 and done and entry.reported ~= nil then done(vim.deepcopy(entry)); return end
  refresh_usage(client, account, done and 0 or wait, done)
end

-- Such a host binds an account and a model to each conversation. Its accounts
-- and models are one list.
local function selects_models(client)
  return management_of(client).managed_session_selection == true
end

---@param options? { accounts?: boolean, note?: string, remember?: boolean }
---@param callback fun(selection: table?, problem: table?, label: string?, images: boolean?)
local function choose_managed(client, session_id, options, callback)
  local management = management_of(client)
  local last = LastModel.get()
  local current = last and last.selection
  if session_id then current = selection_of(session_id) end
  require("phenix_nvim.managed_selection").choose(client, vim.tbl_extend("force", {
    anonymous = management.anonymous_models, project_reads_ask = management.project_reads_ask,
    continues = session_id ~= nil, current = current,
    authenticate = function(method, done)
      require("phenix_nvim.actions").authenticate_method(method, done)
    end,
    sign_out = function(account, label, done)
      require("phenix_nvim.actions").revoke_credential(account.provider_id, account.connection_id,
        account.profile_id, function(value, problem)
          if value then state.usage[usage_key(account)] = nil end
          done(value, problem)
        end, label)
    end,
    usage = function(account, again, done)
      if again then state.usage[usage_key(account)] = nil end
      refresh_usage_soon(client, account, done)
    end,
  }, options or {}), function(selection, problem, label, images)
    if selection and (options or {}).remember ~= false then
      LastModel.set({ label = label, selection = selection, images = images })
      emit("status", M.status())
    end
    callback(selection, problem, label, images)
  end)
end

---Whether accounts and models are chosen in one list. Known once connected.
function M.selects_models()
  return selects_models(state.client)
end

---What a chat without a session starts with, unless the user is asked for a
---model first: its name, and what is left of its account.
---@return { model_name?: string, usage?: phenix.Usage }
function M.next_message()
  local last = LastModel.get()
  if last == nil or state.connection == "ready" and not selects_models(state.client) then
    return {}
  end
  local entry = state.usage[usage_key(last.selection)]
  if (entry == nil or entry.asked_at == nil) and state.connection == "ready" then
    local client = state.client
    vim.schedule(function()
      local waiting = state.usage[usage_key(last.selection)]
      if current_client(client) and (waiting == nil or waiting.asked_at == nil) then
        refresh_usage(client, last.selection, 0)
      end
    end)
  end
  return { model_name = last.label, usage = vim.deepcopy(entry) }
end

-- Create a session with the model that the user chose last. Ask only if there
-- is none or its account cannot use it now.
---@param options { model?: string, ask?: boolean, remember?: boolean } `model` by name, or always `ask`
local function new_managed(client, options, superseded, settled)
  local selections = require("phenix_nvim.managed_selection")
  local function create(selection, label, images, refused)
    client:new_selected_session(selection, function(result, failure)
      if failure then
        selections.forget(client)
        if refused and failure.code == -32602 then refused(); return end
      elseif result then
        state.models[result.session_id] = { label = label, selection = selection, images = images }
      end
      settled(result, failure)
    end)
  end
  local function current()
    if not current_client(client) then settled(nil, nil); return false end
    if not superseded() then return true end
    settled(nil, { kind = "superseded", message = "A newer session selection replaced this one" })
    return false
  end
  local function ask(note)
    choose_managed(client, nil, { note = note, remember = options.remember }, function(selection, problem, label, images)
      if not current() then return end
      if problem then settled(nil, problem) else create(selection, label, images) end
    end)
  end
  if options.model then
    local name = options.model
    selections.find(client, management_of(client).anonymous_models, name, function(found, close)
      if not current() then return end
      local function gone() if current() then ask(name .. " is not available now. Choose another.") end end
      if #found == 1 then
        create(found[1].selection, found[1].label, found[1].images, gone)
      elseif #found > 1 then
        ask(("%d accounts have %s. Choose one."):format(#found, name))
      else
        table.sort(close)
        ask(("There is no model %s.%s"):format(name,
          #close > 0 and " Close to it: " .. table.concat(vim.list_slice(close, 1, 3), ", ") or " Choose another."))
      end
    end)
    return
  end
  local last = LastModel.get()
  if not last or options.ask then ask(); return end
  local function unavailable_now()
    if current() then ask(last.label .. " is not available now. Choose another.") end
  end
  selections.renew(client, management_of(client).anonymous_models, last.selection, function(selection)
    if not selection then unavailable_now()
    elseif current() then create(selection, last.label, last.images, unavailable_now) end
  end)
end

function M.new_session(callback)
  state.active_revision = state.active_revision + 1
  local revision = state.active_revision
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    local function settled(result, problem)
      if retired_reply(client, callback) then return end
      if not problem and result then
        if revision == state.active_revision then state.active = result.session_id end
        state.known[result.session_id] = true
        emit("status", M.status())
        refresh_usage_soon(client, account_of(result.session_id))
      end
      if callback then callback(result, problem) end
    end
    if selects_models(client) then
      new_managed(client, {}, function() return revision ~= state.active_revision end, settled)
    else
      client:new_session(settled)
    end
  end)
end

-- Stop presenting a session, for a chat that does not exist yet. Returns false
-- if this host creates sessions without a choice.
---Start a session for another plugin. The open chats stay as they are, and so
---does the model that new chats start with.
---@param options { model?: string, ask?: boolean, withheld?: string[] } like for a new chat, by
---name such as "ChatGPT/gpt6.3-sol", or always choose from the list; questions about `withheld` files are answered with no
---@param callback fun(session_id: string?, problem: table?, label: string?)
function M.start_background(options, callback)
  connected(function(client, err)
    if err then callback(nil, err); return end
    local function settled(result, problem)
      if retired_reply(client, function(_, failure) callback(nil, failure) end) then return end
      if not result then callback(nil, problem); return end
      local id = result.session_id
      state.known[id], state.background[id], state.withheld[id] = true, true, options.withheld
      emit("status", M.status())
      callback(id, nil, (state.models[id] or {}).label)
    end
    if selects_models(client) then
      -- A choice for this must not change new chats, but the first one is better
      -- than to ask again the next time.
      new_managed(client, { model = options.model, ask = options.ask, remember = LastModel.get() == nil },
        function() return false end, settled)
    elseif options.model then
      callback(nil, { kind = "unavailable", message = "This agent does not let the editor choose a model" })
    else
      client:new_session(settled)
    end
  end)
end

function M.is_background(session_id)
  return state.background[session_id] == true
end

---Close such a session once its work is done. It stays in the list of sessions.
function M.end_background(session_id)
  state.withheld[session_id] = nil
  local client = state.client
  if not client or not state.background[session_id] or state.active == session_id
    or (client:capabilities().session_operations or {}).close ~= true then return end
  client:close_session(session_id, function(closed)
    if state.client ~= client or not closed then return end
    state.known[session_id] = nil
    emit("status", M.status())
  end)
end

function M.leave_session(callback)
  connected(function(client, err)
    if err then callback(nil, err); return end
    if not selects_models(client) then
      callback(false, nil)
      return
    end
    state.active_revision = state.active_revision + 1
    state.active = nil
    emit("status", M.status())
    callback(true, nil)
  end)
end

-- Phenix replays the journal of a loaded session, so the previous
-- presentation is discarded first and restored if the load fails.
local function reload(client, session_id, revision, load, callback)
  local previous = state.projection:session(session_id)
  state.replay_revision[session_id] = (state.replay_revision[session_id] or 0) + 1
  local replay_revision = state.replay_revision[session_id]
  state.projection:clear(session_id)
  local loading = {}
  state.loading[session_id] = loading
  load(function(result, problem)
    if retired_reply(client, callback) then return end
    if state.loading[session_id] == loading then state.loading[session_id] = nil end
    if state.replay_revision[session_id] ~= replay_revision then
      if callback then callback(nil, {
        kind = "superseded", message = "A newer replay replaced this session load",
      }) end
      return
    end
    if problem then
      -- Only the latest load may restore a failed replay's projection.
      state.projection:restore(session_id, previous)
    else
      if revision == state.active_revision then state.active = session_id end
      state.known[session_id] = true
      state.turns[session_id] = nil
      state.refused[session_id] = nil
      refresh_usage_soon(client, account_of(session_id))
      M.follow_workers(session_id, { running = true })
    end
    emit("sessions")
    emit("status", M.status())
    if callback then callback(result, problem) end
  end)
end

---Keep the transcripts of the sessions that this one started, without showing
---them. Does nothing while the session itself is not open.
---@param options? { running?: boolean } only those that work now
---@param failed? fun(session_id: string, problem: table)
function M.follow_workers(parent, options, failed)
  local client = state.client
  if not client or not state.known[parent] then return end
  for id, agent in pairs(M.workers(parent)) do
    local wanted = not state.known[id] and not state.loading[id]
    if wanted and options and options.running then
      wanted = agent.state == "running" and not state.refusing[id]
    end
    if wanted then
      -- No revision matches, so the user stays in the session that is active.
      reload(client, id, -1, function(done) client:load_session(id, done) end, function(_, problem)
        if state.client ~= client or not problem or problem.kind == "superseded" then return end
        state.refusing[id] = true
        if failed then failed(id, problem) end
      end)
    end
  end
end

local function is_busy(session_id, finish)
  if M.status(session_id).execution_state ~= "running" then return false end
  finish(nil, { kind = "busy",
    message = "Wait for the answer, or stop it with :Phenix cancel, before changing the model" })
  return true
end

local function apply_model(client, session_id, model, callback)
  reload(client, session_id, state.active_revision, function(done)
    client:switch_session(session_id, model.selection, function(result, failure)
      if failure then
        require("phenix_nvim.managed_selection").forget(client)
      else
        state.models[session_id] = model
      end
      done(result, failure)
    end)
  end, function(value, failure)
    callback(value and { selected = model.label }, failure)
  end)
end

-- Keep the conversation and answer its next prompts with another model.
---@param options? { accounts?: boolean, note?: string }
local function switch_model(client, session_id, options, callback)
  local function finish(value, problem)
    if callback then callback(value, problem) end
  end
  -- Signing in or out does not have to wait for an answer.
  if not (options and options.accounts) and is_busy(session_id, finish) then return end
  choose_managed(client, session_id, options, function(selection, problem, label, images)
    if retired_reply(client, callback) then return end
    if problem then finish(nil, problem); return end
    if is_busy(session_id, finish) then return end
    apply_model(client, session_id, { label = label, selection = selection, images = images }, finish)
  end)
end

function M.resume_session(session_id, callback)
  state.background[session_id] = nil
  state.active_revision = state.active_revision + 1
  local revision = state.active_revision
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    reload(client, session_id, revision, function(done)
      client:load_session(session_id, done)
    end, function(value, problem)
      -- The host refuses a chat whose account signed out or whose model is
      -- gone. The conversation is still there and can go on with another one.
      if problem and problem.code == -32602 and not problem.in_use
        and revision == state.active_revision
        and selects_models(client) and management_of(client).session_model_switch == true
      then
        switch_model(client, session_id, {
          note = "This chat cannot use its model now. Choose one to go on.",
        }, function(switched, failure)
          if failure and failure.kind == "cancelled" then failure = problem end
          if callback then callback(switched, failure) end
        end)
        return
      end
      if callback then callback(value, problem) end
    end)
  end)
end

function M.activate_session(session_id, callback)
  if session_id ~= nil then state.background[session_id] = nil end
  if session_id == nil then
    state.active_revision = state.active_revision + 1
    state.active = nil
    emit("status", M.status())
    if callback then callback(nil, nil) end
  elseif state.known[session_id] then
    state.active_revision = state.active_revision + 1
    state.active = session_id
    emit("status", M.status())
    if state.client then refresh_usage_soon(state.client, account_of(session_id)) end
    if callback then callback(state.projection:session(session_id), nil) end
  else
    M.resume_session(session_id, callback)
  end
end

function M.list_sessions(callback)
  connected(function(client, err)
    if err then callback(nil, err); return end
    local capabilities = client:capabilities() or {}
    local sessions = {}
    if (capabilities.session_operations or {}).list ~= true then
      -- Older hosts only expose IDs seen on this connection.
      for id in pairs(state.known) do
        sessions[#sessions + 1] = { session_id = id, title = id }
      end
      table.sort(sessions, function(a, b) return a.session_id < b.session_id end)
      callback({ sessions = sessions, partial = true }, nil)
      return
    end
    local cursors, ids = {}, {}
    local function page(cursor)
      client:list_sessions(cursor, function(value, failure)
        if retired_reply(client, callback) then return end
        if failure then callback(nil, failure); return end
        for _, item in ipairs(value.sessions) do
          if ids[item.session_id] then
            callback(nil, { kind = "protocol", message = "Repeated session ID" }); return
          end
          ids[item.session_id] = true
          if item.agent then learn_agent(item.session_id, item.agent) end
          -- The host names a chat after its first prompt, else after its ID.
          if type(item.title) == "string" and not item.title:find(item.session_id, 1, true) then
            session_title.name(item.session_id, item.title, true)
          end
          if not state.models[item.session_id] and type(item.title) == "string" then
            local label = item.title:match("^(.+)  %(")
            if label then state.models[item.session_id] = { label = label } end
          end
          sessions[#sessions + 1] = item
        end
        if not value.next_cursor then
          callback({ sessions = sessions, partial = false }, nil)
        elseif cursors[value.next_cursor] then
          callback(nil, { kind = "protocol", message = "Repeated session cursor" })
        else
          cursors[value.next_cursor] = true
          page(value.next_cursor)
        end
      end)
    end
    page(nil)
  end)
end

---Whether the transcript of this session is complete and kept up to date.
function M.is_open(session_id)
  return state.known[session_id] == true
end

---@class phenix.Agent
---@field parent? string the session that started this one
---@field name? string
---@field state? "stored"|"idle"|"waiting"|"running"|"stopping"|"blocked"|"switching"|"failed"|"stopped" older hosts say the last two
---@field blocked? "sign-in"|"usage-limit"|"review"
---@field last? "complete"|"stopped"|"failed" how its last turn ended
---@field asking boolean whether it waits for the user to allow a tool
---@field model? string
---@field problem? string why it is blocked or its last turn failed
---@field retry_at? integer when it tries again after a usage limit, in milliseconds since 1970
---@field instead_of? string the model whose usage limit made it go on with another one
---@field queued integer
---@field published? table<string, any> what plugins of the host tell about it, by key

---@return phenix.Agent?
function M.agent(session_id)
  return state.agents[session_id]
end

---Every session that the host told about.
---@return table<string, phenix.Agent>
function M.agents()
  return state.agents
end

---Go to the open question of this session.
---@return boolean whether there is one
function M.focus_permission(session_id)
  for _, entry in pairs(state.permissions) do
    local buffer = entry.session == session_id and entry.dialog and entry.dialog.buffer
    local win = buffer and vim.fn.win_findbuf(buffer)[1]
    if win ~= nil then
      vim.api.nvim_set_current_win(win)
      return true
    end
  end
  return false
end

---The sessions that this one started.
---@return table<string, phenix.Agent>
function M.workers(session_id)
  local workers = {}
  for id, agent in pairs(state.agents) do
    if session_id ~= nil and agent.parent == session_id then workers[id] = agent end
  end
  return workers
end

---Whether a session takes another prompt while it still answers.
function M.can_queue()
  return managed(state.client)
end

---@return string[]
function M.queued(session_id)
  return state.queued[session_id] or {}
end

-- A runtime holds a limited number of open sessions. Up to this many stay open
-- without a chat, so that they open again at once.
local KEEP_OPEN = 32

---A session has no chat any more. Close it in the runtime if many are open and
---nothing of it is still going on.
function M.release_session(session_id)
  local client = state.client
  if not client or not state.known[session_id]
    or (client:capabilities().session_operations or {}).close ~= true
  then
    return
  end
  local open = vim.tbl_count(state.known)
  local own = state.agents[session_id] or {}
  if own.parent then return end
  for id, agent in pairs(state.agents) do
    if not state.known[id] and agent.state ~= "stored" then open = open + 1 end
  end
  local family = M.workers(session_id)
  family[session_id] = own
  for id, agent in pairs(family) do
    -- Only some hosts tell the state.
    local current = agent.state or M.status(id).execution_state
    if current == "running" or agent.state and current ~= "idle" and current ~= "stored" then
      return
    end
  end
  if open <= KEEP_OPEN then return end
  client:close_session(session_id, function(closed)
    if state.client ~= client or not closed then return end
    for id in pairs(family) do state.known[id] = nil end
    emit("status", M.status())
  end)
end

function M.active_session()
  return state.active
end

function M.active_session_object()
  return nil
end

local function blocks(segments, session_id)
  local result = {}
  local operations = (state.client and state.client:capabilities() or {}).session_operations or {}
  for _, item in ipairs(segments or {}) do
    if item.kind == "text" and type(item.text) == "string" then
      result[#result + 1] = { type = "text", text = item.text }
    elseif item.kind == "resource" and type(item.source) == "table"
      and type(item.source.uri) == "string"
    then
      result[#result + 1] = {
        type = "resource_link",
        name = item.source.label or item.source.name or item.source.uri,
        uri = item.source.uri,
      }
      if type(item.snapshot) == "string" and item.snapshot ~= "" then
        result[#result + 1] = { type = "text", text = item.snapshot }
      end
    elseif item.kind == "image" and type(item.bytes) == "string" then
      local model = state.models[session_id] or {}
      if operations.images ~= true or model.images == false then
        return nil, { kind = "unsupported", message = model.images == false
          and string.format("%s cannot see images. Choose another model with :Phenix model.",
            model.label or "This model")
          or "This Phenix agent does not accept images" }
      end
      result[#result + 1] = { type = "image", mimeType = item.mime_type,
        data = vim.base64.encode(item.bytes) }
    else
      return nil, { kind = "unsupported",
        message = "P1 supports only text, image and resource-link inputs" }
    end
  end
  return result
end

function M.prompt(session_id, segments, callback)
  if type(session_id) ~= "string" or not state.known[session_id] then
    if callback then callback(nil, { kind = "not_found", message = "Unknown P1 session" }) end
    return
  end
  local content, err = blocks(segments, session_id)
  if err then if callback then callback(nil, err) end; return end
  if #content == 0 then
    if callback then callback(nil, { kind = "invalid_input", message = "Empty prompt" }) end
    return
  end
  connected(function(client, problem)
    if problem then if callback then callback(nil, problem) end; return end
    local before = state.projection:sequence(session_id)
    local revision = state.replay_revision[session_id]
    local queues = managed(client)
    local text = content[1].type == "text" and content[1].text or ""
    if queues and M.status(session_id).execution_state == "running" then
      state.queued[session_id] = state.queued[session_id] or {}
      table.insert(state.queued[session_id], text)
    end
    state.running[session_id] = (state.running[session_id] or 0) + 1
    emit("status", M.status())
    local account = account_of(session_id)
    client:send_content(session_id, content, function(result, send_error)
      if retired_reply(client, callback) then return end
      local left = state.running[session_id] - 1
      state.running[session_id] = left > 0 and left or nil
      unqueue(session_id, text)
      local refused = send_error ~= nil and send_error.usage_limit == true
      if refused or (result and result.stop_reason == "end_turn") then
        state.refused[session_id] = refused or nil
        if account then
          local key = usage_key(account)
          state.usage[key] = state.usage[key] or { windows = {} }
          state.usage[key].refused = refused or nil
        end
      end
      dismiss_session(session_id)
      emit("status", M.status())
      if send_error then
        refresh_usage(client, account, 0)
      else
        refresh_usage_soon(client, account)
      end
      if state.replay_revision[session_id] == revision and result and result.stop_reason == "end_turn" then
        state.turns[session_id] = vim.deepcopy(result.turn)
      end
      local notice
      if send_error then
        notice = send_error.provider_code == "Unavailable" and "Provider unavailable. Turn interrupted."
          or "Turn failed."
      elseif result and result.stop_reason == "cancelled" then
        notice = "Turn cancelled."
      end
      if notice and state.replay_revision[session_id] == revision
        and state.projection:interrupt(session_id, before, notice, not queues) then
        emit("sessions")
      end
      if callback then callback(result, send_error) end
    end)
  end)
end

function M.cancel_active()
  M.cancel(state.active)
end

---Stop the turn of a session, and drop what waits for it.
function M.cancel(session_id)
  if not session_id or not state.client then return end
  dismiss_session(session_id)
  state.client:cancel(session_id, function(_, err)
    if err then vim.notify(err.message or tostring(err), vim.log.levels.ERROR) end
  end)
end

---Let another model write the state of a session that waits for usage.
---@param stop boolean whether the session stops waiting after that
function M.summarize(session_id, stop, callback)
  connected(function(client, problem)
    if problem then callback(nil, problem); return end
    client:summarize(session_id, stop, callback)
  end)
end

---Choose a model that may go on when the current one reaches its usage limit, or one
---that writes summaries.
---@param options { draft?: boolean, summary?: boolean }
---@param callback fun(label: string?, problem: table?)
function M.choose_alternative(options, callback)
  connected(function(client, problem)
    if problem then callback(nil, problem); return end
    if not selects_models(client) then
      callback(nil, { kind = "unsupported", message = "This Phenix runtime offers no choice of models" })
      return
    end
    local last, current, label = LastModel.get(), nil, nil
    if not options.summary then
      local id = not options.draft and state.active or nil
      if id then current, label = selection_of(id), (state.models[id] or {}).label
      elseif last then current, label = last.selection, last.label end
      if not current then
        callback(nil, { kind = "unsupported", message = "Choose a model first with :Phenix model" })
        return
      end
    end
    local note = options.summary and "This model writes summaries while a chat waits for usage"
      or "This model goes on when " .. (label or current.model_id) .. " reaches its usage limit"
    choose_managed(client, nil, { note = note, remember = false }, function(selection, failure, chosen)
      if not selection then callback(nil, failure); return end
      local refused = require("phenix_nvim.alternatives").add(selection, current)
      callback(not refused and chosen or nil, refused and { kind = "invalid", message = refused } or nil)
    end)
  end)
end

-- Choose the model of the active session, or the one that the next session
-- starts with. Only a host that binds a model to each conversation can do the
-- latter; the others keep their models per session and need one first.
---@param options? { draft?: boolean, accounts?: boolean } `draft` if the chat has no session yet
function M.choose_model(callback, options)
  options = options or {}
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    local management = (client:capabilities() or {}).management or {}
    local fixed = management.managed_session_selection == true and not management.models
    local session_id = not options.draft and state.active or nil
    if fixed and session_id and management.session_model_switch == true then
      switch_model(client, session_id, { accounts = options.accounts }, callback)
      return
    end
    if fixed and (session_id == nil or options.accounts) then
      choose_managed(client, nil, { accounts = options.accounts }, function(_, problem, label)
        if retired_reply(client, callback) then return end
        if callback then callback(not problem and { selected = label } or nil, problem) end
      end)
      return
    end
    if session_id == nil then
      if callback then callback(nil, management.models and {
        kind = "session_required", message = "This Phenix runtime lists models per session",
      } or {
        kind = "unsupported", message = "This Phenix runtime offers no choice of models",
      }) end
      return
    end
    if fixed then
      if callback then callback(nil, {
        kind = "unsupported",
        message = "This conversation keeps its model. Use :Phenix session new to start one with another model",
      }) end
      return
    end
    require("phenix_client.nvim").choose_model(client, state.active, function(value, problem)
      if retired_reply(client, callback) then return end
      if callback then callback(value, problem) end
    end, auth_ui.select)
  end)
end

---Change how much the model of the active session thinks, or the model that the next
---session starts with.
---@param options? { draft?: boolean, level?: string } without `level` the user chooses; "default" leaves it to the model
---@param callback fun(value: { selected: string }?, problem: table?)
function M.choose_effort(options, callback)
  options = options or {}
  connected(function(client, err)
    if err then callback(nil, err); return end
    local session_id = not options.draft and state.active or nil
    if not selects_models(client)
      or session_id and management_of(client).session_model_switch ~= true
    then
      callback(nil, { kind = "unsupported", message = "This Phenix runtime offers no choice of effort here" })
      return
    end
    local last = LastModel.get()
    local wanted = last and last.selection
    if session_id then wanted = selection_of(session_id) end
    if not wanted then
      callback(nil, { kind = "unsupported", message = "Choose a model first with :Phenix model" }); return
    end
    if session_id and is_busy(session_id, callback) then return end
    local selections = require("phenix_nvim.managed_selection")
    selections.efforts(client, wanted, function(efforts, problem, label, selection)
      if retired_reply(client, callback) then return end
      if problem then callback(nil, problem); return end
      local function apply(level)
        if retired_reply(client, callback) then return end
        if session_id and is_busy(session_id, callback) then return end
        local images
        if session_id then images = (state.models[session_id] or {}).images else images = last.images end
        local model = { images = images }
        model.selection, model.label = selections.with_effort(selection, label, level)
        if session_id then
          apply_model(client, session_id, model, function(value, failure)
            if value then LastModel.set(model) end
            callback(value, failure)
          end)
        else
          LastModel.set(model)
          emit("status", M.status())
          callback({ selected = model.label })
        end
      end
      if options.level == "default" then apply(nil)
      elseif options.level == nil then
        local names = vim.list_extend({ "default" }, efforts)
        vim.ui.select(names, { prompt = "Effort of " .. label, format_item = function(level)
          return level .. (level == (wanted.effort or "default") and "  ✓" or "")
        end }, function(level)
          if level == nil then callback(nil, { kind = "cancelled", message = "Effort unchanged" })
          else apply(level ~= "default" and level or nil) end
        end)
      elseif vim.list_contains(efforts, options.level) then apply(options.level)
      else
        callback(nil, { kind = "invalid", message = ("%s has no effort %s, but default, %s"):format(
          label, options.level, table.concat(efforts, ", ")) })
      end
    end)
  end)
end

---The levels to complete, as far as they are known already.
---@param draft? boolean
function M.known_efforts(draft)
  local last = LastModel.get()
  local wanted = last and last.selection
  if not draft and state.active then wanted = selection_of(state.active) end
  local known = wanted and require("phenix_nvim.managed_selection").known_efforts(state.client, wanted) or {}
  return vim.list_extend({ "default" }, known)
end

-- Introspect only capabilities advertised by the connected runtime.
-- This is display data; authorization is still checked on each operation.
function M.capabilities(callback)
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    local offered = client:capabilities() or {}
    local view = {
      backend = "p1",
      transport = "acp-v1",
      last_turn = vim.deepcopy(state.turns[state.active]),
      session_id = state.active,
      session_operations = vim.deepcopy(offered.session_operations or {}),
      management = vim.deepcopy(offered.management or {}),
    }
    if state.active == nil or not view.management.models then
      if callback then callback(view, nil) end
      return
    end
    client:list_models(state.active, function(catalog, failure)
      if retired_reply(client, callback) then return end
      if not failure and catalog then
        view.selected_model = catalog.selected
        view.models = vim.deepcopy(catalog.models)
      else
        view.model_catalog_error = failure
      end
      if callback then callback(view, nil) end
    end)
  end)
end

-- Report the limits of the active session's account, asking again first.
function M.usage(callback)
  connected(function(client, err)
    if err then callback(nil, err); return end
    local id = state.active
    local function report()
      local status = M.status(id)
      callback({ usage = status.usage, model_name = status.model_name,
        last_turn = vim.deepcopy(state.turns[id]) }, nil)
    end
    local account = account_of(id)
    if not account or management_of(client).usage_reports ~= true then report(); return end
    client:provider_usage(account, function(value)
      if retired_reply(client, callback) then return end
      if value then
        local key = usage_key(account)
        local entry = state.usage[key] or {}
        state.usage[key] = entry
        entry.reported, entry.observed_at = value.reported, value.observed_at
        entry.windows, entry.asked_at = value.windows, os.time()
        emit("status", M.status())
      end
      report()
    end)
  end)
end

function M.list_selections(callback)
  -- ACP model menus belong to one existing session. In particular the
  -- provider-first auth picker must not submit a nil session ID while the
  -- user is still onboarding an authorized credential profile.
  if not state.active then
    if callback then callback(nil, {
      kind = "not_found",
      message = "Create a Phenix session with :Phenix session new before choosing a model",
    }) end
    return
  end
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    client:list_models(state.active, function(catalog, problem)
      if retired_reply(client, callback) then return end
      if problem then if callback then callback(nil, problem) end; return end
      local available = {}
      for _, item in ipairs(catalog.models) do
        available[#available + 1] = {
          id = item.id, presentation = { kind = "model" },
          model = item.name, provider = item.provider, authorized = item.authorized,
        }
      end
      if callback then callback({ available = available, selected = catalog.selected }, nil) end
    end)
  end)
end

function M.select(_, callback)
  unavailable("model selection", callback)
end

-- Read-only provider registrations are runtime-authorized per request. They
-- cannot be used as proof of a credential, selectable model, or account grant.
function M.list_providers(callback)
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    client:list_providers(function(page, problem)
      if retired_reply(client, callback) then return end
      if callback then callback(page, problem) end
    end)
  end)
end

-- A launcher may authorize multiple independent credential roots. These are
-- already-selected exact-resource grants, not capabilities created by ACP
-- account selectors. Keep the legacy one-account shape for older runtimes.
local function granted_accounts(capabilities)
  if type(capabilities) ~= "table" then return {} end
  if type(capabilities.profiles) == "table" then return capabilities.profiles end
  return { capabilities }
end

-- A provider without a name of its own leaves it to its connections.
local function provider_name(provider, connection)
  if provider.label and provider.label ~= provider.id then return provider.label end
  return connection.label and (connection.label:gsub(" API$", "")) or provider.id
end

-- Provider registration is not authentication; combine the installed
-- catalog with the exact admitted credential identities. No provider is
-- inferred to be usable simply because its name is in the catalog.
function M.list_authentication_methods(callback)
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    -- Declared methods are a read-only catalog. A provider must remain
    -- discoverable when credential capabilities are unavailable, malformed
    -- or denied; such responses never grant an API-key import identity.
    client:list_providers(function(page, problem)
      if retired_reply(client, callback) then return end
      if problem then if callback then callback(nil, problem) end; return end
      require("phenix_nvim.managed_selection").learn(page)
      client:credential_capabilities(function(granted, denial)
        if retired_reply(client, callback) then return end
        -- A failed capability query is *no* API-key authority, not a failed
        -- provider catalog. OAuth still requires the separate begin grant.
        local accounts = denial and {} or granted_accounts(granted)
        local methods, seen = {}, {}
        for _, account in ipairs(accounts) do
          for _, provider in ipairs(page.providers or {}) do
            if (account.import == true or account.bind_environment == true)
              and provider.id == account.provider_id then
              for _, connection in ipairs(provider.connections or {}) do
                if connection.id == account.connection_id then
                  for _, method in ipairs(connection.auth_methods or {}) do
                    if string.lower(tostring(method.kind)) == "apikey" then
                      local key = provider.id .. "/" .. connection.id .. "/"
                        .. tostring(account.profile_id) .. "/" .. tostring(method.id)
                      if not seen[key] then
                        seen[key] = true
                        methods[#methods + 1] = {
                          provider_id = provider.id, provider_name = provider_name(provider, connection),
                          connection_id = connection.id, connection_name = connection.label,
                          method_id = method.id, label = method.label, kind = method.kind,
                          environment_variable = method.environment_variable,
                          profile_id = account.profile_id,
                          can_import = account.import == true,
                          -- Old ACP runtimes advertised only "import"; keep
                          -- their environment chooser until the new exact
                          -- operation flag is available.
                          can_bind_environment = account.bind_environment == true
                            or (account.bind_environment == nil and account.import == true),
                          authenticated = false, profiles = {},
                        }
                      end
                    end
                  end
                end
              end
            end
          end
        end
        -- OAuth methods are admitted by ProviderAuth::begin, never by
        -- API-key import grants. Registration only offers a method;
        -- clicking it must still pass the runtime's exact authority check.
        for _, provider in ipairs(page.providers or {}) do
          for _, connection in ipairs(provider.connections or {}) do
            for _, method in ipairs(connection.auth_methods or {}) do
              local kind = string.lower(tostring(method.kind))
              if kind == "oauthauthorizationcode" or kind == "oauthdevicecode" then
                local key = provider.id .. "/" .. connection.id .. "/" .. method.id
                if not seen[key] then
                  seen[key] = true
                  methods[#methods + 1] = {
                    provider_id = provider.id, provider_name = provider_name(provider, connection),
                    connection_id = connection.id, connection_name = connection.label,
                    method_id = method.id, label = method.label, kind = method.kind,
                    authenticated = false, profiles = {},
                  }
                end
              end
            end
          end
        end
        if #methods == 0 then
          if callback then callback(nil, { kind = "unsupported",
            message = "No installed actionable provider authentication methods" }) end
          return
        end

        -- Check current provider-owned status independently for every
        -- connection. A stored credential is not authentication, and an
        -- authenticated sibling account must never validate this profile.
        local groups, ordered = {}, {}
        for _, method in ipairs(methods) do
          local key = method.provider_id .. "/" .. method.connection_id
          if not groups[key] then
            groups[key] = {}
            ordered[#ordered + 1] = { key = key,
              provider_id = method.provider_id, connection_id = method.connection_id }
          end
          groups[key][#groups[key] + 1] = method
        end
        local function read_status(index)
          if retired_reply(client, callback) then return end
          local group = ordered[index]
          if not group then
            if callback then callback({ methods = methods }, nil) end
            return
          end
          client:get_provider_auth_status(group.provider_id, group.connection_id,
            function(status, status_error)
              if retired_reply(client, callback) then return end
              if not status_error and status
                and status.provider_id == group.provider_id
                and status.connection_id == group.connection_id
              then
                for _, method in ipairs(groups[group.key]) do
                  local matches, authenticated, duplicate = 0, 0, false
                  local seen_profiles = {}
                  for _, profile in ipairs(status.profiles or {}) do
                    if type(profile.id) == "string" and profile.id ~= ""
                      and profile.method_id == method.method_id
                      -- API-key grant is one exact profile; OAuth methods
                      -- have no preexisting profile and may legitimately
                      -- return several separately verified accounts.
                      and (method.profile_id == nil
                        or profile.id == method.profile_id)
                    then
                      matches = matches + 1
                      if seen_profiles[profile.id] then
                        duplicate = true
                      else
                        seen_profiles[profile.id] = true
                        method.profiles[#method.profiles + 1] = vim.deepcopy(profile)
                      end
                      if profile.status == "Authenticated" then
                        authenticated = authenticated + 1
                      end
                    end
                  end
                  if method.profile_id == nil then
                    -- Summary only: at least one verified OAuth account on
                    -- this connection, never proof for an arbitrary profile
                    -- or a grant to submit a model with that account.
                    method.authenticated = not duplicate and authenticated > 0
                  else
                    method.authenticated = not duplicate
                      and matches == 1 and authenticated == 1
                  end
                end
              end
              read_status(index + 1)
            end)
        end
        read_status(1)
      end)
    end)
  end)
end

-- The management host can store a key only for a launcher-authorized
-- credential identity. Storage success is not validated provider login.
function M.authenticate(identity, secret, callback)
  if type(identity) ~= "table" then
    if callback then callback(nil, { kind = "invalid_input",
      message = "Authentication identity is required" }) end
    return
  end
  local kind = string.lower(tostring(identity.kind or ""))
  local oauth = kind == "oauthauthorizationcode" or kind == "oauthdevicecode"
    or kind == "oauth" or kind == "oauth_authorization_code"
    or kind == "oauth_device_code"
  local api_key = kind == "apikey" or kind == "api_key" or kind == "api_token"
  if not oauth and not api_key then
    unavailable("this authentication method", callback)
    return
  end
  if oauth then
    if type(identity.provider_id) ~= "string" or identity.provider_id == ""
      or type(identity.connection_id) ~= "string" or identity.connection_id == ""
      or type(identity.method_id) ~= "string" or identity.method_id == ""
    then
      if callback then callback(nil, { kind = "invalid_input",
        message = "A provider, connection and OAuth method are required" }) end
      return
    end
    connected(function(client, err)
      if err then if callback then callback(nil, err) end; return end
      client:begin_provider_auth(identity.provider_id, identity.connection_id,
        identity.method_id, function(challenge, problem)
          if retired_reply(client, callback) then return end
          if problem then if callback then callback(nil, problem) end; return end
          local variant = type(challenge) == "table"
            and (challenge.OpenBrowser or challenge.DeviceAuthorization) or nil
          if not variant or type(variant.attempt_id) ~= "string"
            or variant.attempt_id == "" then
            if callback then callback(nil, { kind = "protocol",
              message = "OAuth adapter did not return a browser or device challenge" }) end
            return
          end
          local device = challenge.DeviceAuthorization ~= nil
          if callback then callback({
            kind = device and "deviceauthorization" or "openbrowser",
            url = device and variant.verification_url or variant.url,
            user_code = device and variant.user_code or nil,
            attempt_id = variant.attempt_id,
            provider_id = identity.provider_id,
            connection_id = identity.connection_id,
            method_id = identity.method_id,
          }, nil) end
        end)
    end)
    return
  end
  if type(identity.provider_id) ~= "string" or identity.provider_id == ""
    or type(identity.connection_id) ~= "string" or identity.connection_id == ""
    or type(identity.profile_id) ~= "string" or identity.profile_id == ""
  then
    if callback then callback(nil, { kind = "invalid_input",
      message = "An explicit provider, connection and credential profile are required" }) end
    return
  end
  if type(secret) ~= "string" or secret == "" then
    if callback then callback(nil, { kind = "invalid_input",
      message = "An API key is required" }) end
    return
  end
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    client:credential_capabilities(function(granted, problem)
      if retired_reply(client, callback) then return end
      if problem then if callback then callback(nil, problem) end; return end
      local admitted = false
      for _, account in ipairs(granted_accounts(granted)) do
        if account.import == true
          and account.provider_id == identity.provider_id
          and account.connection_id == identity.connection_id
          and account.profile_id == identity.profile_id
        then
          admitted = true
          break
        end
      end
      if not admitted then
        if callback then callback(nil, { kind = "denied",
          message = "Credential profile is not authorized by the Phenix launcher" }) end
        return
      end
      client:import_credential(identity.provider_id, identity.connection_id,
        identity.profile_id, secret, function(stored, import_problem)
          if retired_reply(client, callback) then return end
          if import_problem then
            import_problem.message =
              require("phenix_nvim.managed_selection").explain_key(identity, import_problem)
            if callback then callback(nil, import_problem) end
            return
          end
          if not stored or stored.stored ~= true then
            if callback then callback(nil, { kind = "protocol",
              message = "Phenix did not confirm credential storage" }) end
            return
          end
          -- Storage alone is not authentication. Ask the current provider
          -- to verify this exact credential profile before enabling its UI.
          client:get_provider_auth_status(identity.provider_id, identity.connection_id,
            function(status, status_error)
              if retired_reply(client, callback) then return end
              local verified = false
              if not status_error and status
                and status.provider_id == identity.provider_id
                and status.connection_id == identity.connection_id
              then
                local matches = 0
                for _, profile in ipairs(status.profiles or {}) do
                  if profile.id == identity.profile_id
                    and (identity.method_id == nil
                      or profile.method_id == identity.method_id)
                    and profile.status == "Authenticated"
                  then
                    matches = matches + 1
                  end
                end
                verified = matches == 1
              end
              if callback then callback({
                kind = verified and "authenticated" or "stored",
                verified = verified, authenticated = verified,
                provider_id = identity.provider_id,
                connection_id = identity.connection_id,
                profile_id = identity.profile_id,
              }, nil) end
            end)
        end)
    end)
  end)
end

-- The user supplies only a variable NAME; neither the environment value
-- nor key bytes cross ACP. Runtime verifies the exact account after binding.
function M.bind_auth_environment(identity, name, callback)
  if type(identity) ~= "table"
    or type(identity.provider_id) ~= "string" or identity.provider_id == ""
    or type(identity.connection_id) ~= "string" or identity.connection_id == ""
    or type(identity.profile_id) ~= "string" or identity.profile_id == ""
    or type(name) ~= "string" or #name > 128
    or not name:match("^[A-Z_][A-Z0-9_]*$")
  then
    if callback then callback(nil, { kind = "invalid_input",
      message = "Invalid exact account or variable name" }) end
    return
  end
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    client:credential_capabilities(function(granted, problem)
      if retired_reply(client, callback) then return end
      if problem then if callback then callback(nil, problem) end; return end
      local admitted = false
      for _, account in ipairs(granted_accounts(granted)) do
        if (account.bind_environment == true
            or (account.bind_environment == nil and account.import == true))
          and account.provider_id == identity.provider_id
          and account.connection_id == identity.connection_id
          and account.profile_id == identity.profile_id then
          admitted = true
          break
        end
      end
      if not admitted then
        if callback then callback(nil, { kind = "denied",
          message = "Credential profile is not launcher-authorized" }) end
        return
      end
      client:bind_credential_environment(identity.provider_id, identity.connection_id,
        identity.profile_id, name, function(stored, issue)
          if retired_reply(client, callback) then return end
          if issue then if callback then callback(nil, issue) end; return end
          if not stored or stored.stored ~= true then
            if callback then callback(nil, { kind = "protocol",
              message = "Environment variable name was not saved" }) end
            return
          end
          client:get_provider_auth_status(identity.provider_id, identity.connection_id,
            function(status, status_error)
              if retired_reply(client, callback) then return end
              local matches = 0
              if not status_error and status
                and status.provider_id == identity.provider_id
                and status.connection_id == identity.connection_id
              then
                for _, profile in ipairs(status.profiles or {}) do
                  if profile.id == identity.profile_id
                    and (identity.method_id == nil
                      or profile.method_id == identity.method_id)
                    and profile.status == "Authenticated" then
                    matches = matches + 1
                  end
                end
              end
              local verified = matches == 1
              if callback then callback({
                kind = verified and "authenticated" or "stored",
                verified = verified, authenticated = verified,
                provider_id = identity.provider_id,
                connection_id = identity.connection_id,
                profile_id = identity.profile_id,
              }, nil) end
            end)
        end)
    end)
  end)
end

-- Poll exactly the challenge returned by the authorized provider.
-- Never restart begin(), infer completion from a browser opening, or retain
-- OAuth bearer tokens in the Neovim frontend.
function M.poll_authentication(identity, attempt_id, callback)
  if type(identity) ~= "table" or type(attempt_id) ~= "string"
    or attempt_id == "" then
    if callback then callback(nil, { kind = "invalid_input",
      message = "An authorized authentication attempt is required" }) end
    return
  end
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    client:poll_provider_auth(identity.provider_id, identity.connection_id,
      attempt_id, function(state, problem)
        if retired_reply(client, callback) then return end
        if problem then if callback then callback(nil, problem) end; return end
        local completed = type(state) == "table" and state.Completed or nil
        local awaiting = type(state) == "table" and state.AwaitingInput or nil
        if completed then
          local profile = completed.profile
          if type(profile) ~= "table" or type(profile.id) ~= "string"
            or profile.id == "" or type(profile.method_id) ~= "string"
            or profile.method_id == ""
            or (identity.method_id ~= nil and identity.method_id ~= profile.method_id)
          then
            if callback then callback(nil, { kind = "protocol",
              message = "Provider returned a mismatched OAuth account or method" }) end
            return
          end
          if callback then callback({
            kind = "authenticated", verified = true,
            profile_id = profile.id,
            provider_id = identity.provider_id,
            connection_id = identity.connection_id,
          }, nil) end
        elseif awaiting then
          -- The M1 auth state can reissue a browser/device challenge while
          -- the attempt remains active. The runtime owns its identity.
          local challenge = awaiting.challenge
          local variant = type(challenge) == "table"
            and (challenge.OpenBrowser or challenge.DeviceAuthorization) or nil
          if type(variant) ~= "table" or variant.attempt_id ~= attempt_id then
            if callback then callback(nil, { kind = "protocol",
              message = "Provider returned an invalid OAuth input challenge" }) end
            return
          end
          local device = challenge.DeviceAuthorization ~= nil
          if callback then callback({
            kind = "awaiting_input", attempt_id = attempt_id,
            url = device and variant.verification_url or variant.url,
            user_code = device and variant.user_code or nil,
            provider_id = identity.provider_id,
            connection_id = identity.connection_id,
            method_id = identity.method_id,
          }, nil) end
        elseif state == "Pending" then
          if callback then callback({ kind = "pending" }, nil) end
        elseif state == "Expired" or state == "Cancelled" then
          if callback then callback({ kind = string.lower(state) }, nil) end
        elseif type(state) == "table" and state.Failed then
          if callback then callback(nil, { kind = "authentication_failed",
            message = state.Failed.reason and state.Failed.reason.message
              or "Provider rejected authentication" }) end
        else
          if callback then callback(nil, { kind = "protocol",
            message = "Unknown provider OAuth attempt state" }) end
        end
      end)
  end)
end

-- Cancel the exact provider-owned OAuth attempt, never the active Model
-- prompt. Returning to Normal mode or closing an auth float must not leave
-- an interactive authorization attempt running in the runtime.
function M.cancel_authentication(identity, attempt_id, callback)
  if type(identity) ~= "table"
    or type(identity.provider_id) ~= "string" or identity.provider_id == ""
    or type(identity.connection_id) ~= "string" or identity.connection_id == ""
    or type(attempt_id) ~= "string" or attempt_id == ""
  then
    if callback then callback(nil, {
      kind = "invalid_input", message = "An exact provider OAuth attempt is required",
    }) end
    return
  end
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    client:cancel_provider_auth(identity.provider_id, identity.connection_id,
      attempt_id, function(state, problem)
        if retired_reply(client, callback) then return end
        if problem then
          if callback then callback(nil, problem) end
          return
        end
        if state ~= "Cancelled" and state ~= "Expired" then
          if callback then callback(nil, {
            kind = "protocol", message = "Provider did not confirm auth cancellation",
          }) end
          return
        end
        if callback then callback({ kind = string.lower(state) }, nil) end
      end)
  end)
end

-- Revocation is a separately authorized host operation. Identifiers are
-- selectors, never authority tokens; the installed credential plugin decides.
function M.revoke_credential(provider_id, connection_id, profile_id, callback)
  connected(function(client, err)
    if err then if callback then callback(nil, err) end; return end
    client:revoke_credential(provider_id, connection_id, profile_id,
      function(value, problem)
        if retired_reply(client, callback) then return end
        if callback then callback(value, problem) end
      end)
  end)
end

function M.decide_review(_, _, callback)
  unavailable("permission decisions", callback)
end

function M.logs(_, callback)
  unavailable("logs", callback)
end

function M.log_reference(_, callback)
  unavailable("log references", callback)
end

function M.refresh_client_tools(callback)
  -- The Basic ACP host may already have its own authorized tools, but it has
  -- not admitted any templates registered in this Neovim process. Reporting a
  -- successful refresh would falsely claim model-visible client capabilities.
  -- A future negotiated native binding must replace this explicit boundary.
  unavailable("client-tool registration", callback)
end

function M.refresh_session_state(callback)
  local projection = state.active and state.projection:session(state.active)
  if callback then callback(projection, nil) end
  emit("sessions")
end

function M.tick() end

function M.status(session_id)
  local id = session_id or state.active
  local model = id and state.models[id]
  local agent = id and state.agents[id]
  -- The prompt of a turn that waits for usage is still open.
  local running = id and state.running[id] ~= nil and not waiting.waits(agent)
    or agent and agent.state == "running"
  local account = id and account_of(id)
  local usage = account and vim.deepcopy(state.usage[usage_key(account)]) or nil
  local refused = id and state.refused[id] or agent and agent.blocked == "usage-limit" or false
  if refused then
    usage = usage or { windows = {} }
    usage.refused = true
  end
  local asks = agent ~= nil and agent.asking
  for _, entry in pairs(state.permissions) do
    asks = asks or id ~= nil and entry.session == id
  end
  return {
    connection = state.connection,
    error = state.error,
    session_id = id,
    model_name = model and model.label or nil,
    usage = usage,
    refused = refused,
    execution_state = running and "running"
      or agent and (agent.state == "failed" or agent.state == "stopped") and agent.state or nil,
    agent = agent,
    asks = asks,
    queued = id and #M.queued(id) or 0,
  }
end

---The updates of one session. Only for reading, before the next event.
function M.session_projection(session_id)
  return state.projection:peek(session_id)
end

function M.session_state()
  return state.projection:session_state()
end

return M
