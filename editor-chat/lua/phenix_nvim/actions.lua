local agents = require("phenix_nvim.agents")
local clipboard = require("phenix_nvim.clipboard")
local compose = require("phenix_nvim.compose.buffer")
local compose_model = require("phenix_nvim.compose.model")
local context = require("phenix_nvim.context")
local image = require("phenix_nvim.image")
local logs = require("phenix_nvim.logs")
local reference = require("phenix_nvim.reference")
local runtime = require("phenix_nvim.runtime")
local sessions = require("phenix_nvim.sessions")
local sidebar = require("phenix_nvim.sidebar")
local state = require("phenix_nvim.state")
local transcript = require("phenix_nvim.transcript.buffer")
local waiting = require("phenix_nvim.waiting")
local util = require("phenix_nvim.util")
local auth_ui = require("phenix_nvim.ui.auth")

local M = {}
local submissions = setmetatable({}, { __mode = "k" })
local connection_generation = 0

-- A prompt completion belongs to one chat, session and transport generation.
-- The chat may be hidden behind another one of its window by then. It is never
-- permission to clear a reused compose buffer.
local function submission_current(pending)
  return submissions[pending.document] == pending
    and pending.generation == connection_generation
    and sidebar.surface_for_chat(pending.chat) ~= nil
    and pending.chat.session_id == pending.session_id
    and pending.chat.binding_generation == pending.binding_generation
end

local function target_surface(options)
  options = options or {}
  -- Explicit document ownership must never fall back to another sidebar.
  -- Old attachment callbacks may still carry a detached compose document.
  if options.document ~= nil then
    return sidebar.surface_for_document(options.document)
  end
  return sidebar.current_surface() or sidebar.open()
end

local function insert(item, options)
  local surface = target_surface(options)
  if surface == nil then
    local message = options and options.document ~= nil
      and "compose document is not attached to a Phenix chat window"
      or "could not open Phenix chat window"
    util.notify(message, vim.log.levels.ERROR)
    return nil
  end
  local document = options and options.document or surface.compose
  local win = sidebar.focus_compose(surface)
  document.last_reference = math.max(document.last_reference or 0,
    transcript.last_reference(surface.transcript_key))
  local stored = compose_model.add(document, item)
  local inserted, error = compose.insert(document, stored, win,
    { spaced = not (options and options.before) })
  if not inserted then
    compose_model.remove(document, stored.id)
    util.notify(error or "could not insert compose attachment", vim.log.levels.ERROR)
    return nil
  end
  return stored
end

-- Put a reference into the prompt and go on typing there. Insert mode also
-- keeps a second Enter from sending the prompt.
local function refer(new_item)
  if vim.fn.mode():find("^[vV\22]") then
    vim.api.nvim_feedkeys(vim.keycode("<Esc>"), "nx", false)
  end
  local item = insert(new_item)
  if item == nil then
    return
  end
  -- The marker and a space are left of the cursor, which cannot stand behind
  -- the last character before insert mode starts.
  local column = compose.end_of(sidebar.current_compose(), item.id)
  if column == nil or column + 1 >= #vim.api.nvim_get_current_line() then
    vim.cmd("startinsert!")
  else
    vim.cmd.startinsert()
  end
end

-- Show what a reference points to: a passage of this chat or a place in a file.
local function follow(target)
  local surface = sidebar.current_surface()
  if surface == nil then
    return
  end
  if target.kind == "quote" or target.kind == "image" then
    vim.api.nvim_set_current_win(surface.transcript_win)
    if not transcript.reveal(surface.transcript_win, target) then
      util.notify("This passage is not visible in the transcript", vim.log.levels.INFO)
    end
    return
  end
  if target.path:match("^[%a][%w+.-]+://") then
    vim.ui.open(target.path)
    return
  end
  local file = vim.fn.bufadd(vim.fn.fnamemodify(target.path, ":p"))
  vim.bo[file].buflisted = true
  local window
  for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    local shown = vim.api.nvim_win_get_buf(win)
    if vim.api.nvim_win_get_config(win).relative == "" and not sidebar.is_host(win)
      and (shown == file or window == nil and vim.bo[shown].buftype == "") then
      window = win
    end
  end
  if window ~= nil then
    vim.api.nvim_set_current_win(window)
  else
    vim.cmd.tabnew()
  end
  vim.api.nvim_win_set_buf(0, file)
  if target.first ~= nil then
    pcall(vim.api.nvim_win_set_cursor, 0, { target.first, 0 })
  end
end

function M.follow_item(item)
  -- A picture is shown right there.
  if item ~= nil and item.kind ~= "image" then
    follow(reference.from_item(item))
  end
end

function M.follow_marker(document)
  local item = compose.item_at_cursor(document)
  if item == nil then
    vim.cmd.normal({ bang = true, args = { "gd" } })
    return
  end
  M.follow_item(item)
end

function M.follow_transcript()
  local target = transcript.link(vim.api.nvim_get_current_win())
  if target == nil then
    vim.cmd.normal({ bang = true, args = { "gd" } })
    return
  end
  follow(target)
end

---Enter in the transcript. A selection becomes a reference, a tool call opens
---or closes, a reference leads to its source, and on other text the passage
---under the cursor becomes a reference.
function M.transcript_enter()
  local win = vim.api.nvim_get_current_win()
  if not vim.fn.mode():find("^[vV\22]") then
    local target, session_id = transcript.link(win)
    if target ~= nil then
      follow(target)
      return
    end
    if session_id ~= nil then
      M.load_session(session_id)
      return
    end
    if transcript.on_agents(win) then
      M.show_agents()
      return
    end
    if transcript.toggle_tool(win) then
      return
    end
  end
  local item = transcript.quote(win)
  if item ~= nil then
    refer(item)
  end
end

local function in_transcript()
  return vim.w.phenix_sidebar_role == "transcript"
end

function M.reference()
  if in_transcript() then
    local quote = transcript.quote(vim.api.nvim_get_current_win())
    if quote ~= nil then
      refer(quote)
    end
    return
  end
  local mode = vim.fn.mode(1)
  local item, error
  if mode == "v" or mode == "V" or mode == "\22" then
    item, error = context.visual_selection()
  else
    item = context.current_location()
  end
  if item == nil then
    util.notify(error, vim.log.levels.ERROR)
    return
  end
  refer(item)
end

function M.reference_range(start_line, end_line)
  local item
  if in_transcript() then
    item = transcript.quote(vim.api.nvim_get_current_win(), { start_line, end_line })
  else
    item = context.line_selection(start_line, end_line)
  end
  if item ~= nil then
    refer(item)
  end
end

function M.reference_at(value)
  local item, error = context.typed_reference(value)
  if item == nil then
    util.notify(error, vim.log.levels.ERROR)
    return
  end
  refer(item)
end

function M.reference_picker()
  context.pick_reference(function(item, error)
    if error ~= nil then
      util.notify(error.message or vim.inspect(error), vim.log.levels.ERROR)
      return
    end
    if item ~= nil then
      refer(item)
    end
  end)
end

local function attach_image_file(path, temporary, options)
  options = options or {}
  local item, error = image.from_file(path)
  if temporary then
    os.remove(path)
  end
  if item == nil then
    if not options.quiet then
      util.notify(error, vim.log.levels.ERROR)
    end
    return nil
  end
  if temporary then
    item.path = nil
  end
  return insert(item, options)
end

function M.attach_image(source, options)
  options = options or {}
  source = (source == nil or source == "") and "clipboard" or source
  if source == "clipboard" then
    local path, error = clipboard.temp_image_file()
    if path == nil then
      if not options.quiet then
        util.notify(error or "clipboard does not contain a supported image", vim.log.levels.ERROR)
      end
      return nil
    end
    return attach_image_file(path, true, options)
  end
  return attach_image_file(source, false, options)
end

---Attach a file: a picture as such, any other one with its content at the time
---the prompt is sent.
---@param path string
function M.attach_file(path, options)
  if image.mime_type(path) ~= nil then
    return attach_image_file(path, false, options)
  end
  return insert(context.typed_reference(path), options)
end

-- Attachment changes update document.revision; normal typing changes only
-- Neovim's buffer changedtick. A submitted prompt owns exactly this snapshot.
local function compose_snapshot(document)
  local buffer = compose.ensure(document)
  return tostring(document.revision) .. ":" .. tostring(vim.api.nvim_buf_get_changedtick(buffer))
end

local function submit(pending)
  if not submission_current(pending) then
    return
  end
  local surface = sidebar.surface_for_chat(pending.chat)
  if surface.deck.current == pending.chat then
    transcript.set_follow_tail(true, surface.transcript_win, pending.chat.transcript_key)
  end
  -- A host that queues prompts takes over at once: the prompt shows in the
  -- transcript and the next one can be written and sent.
  local saved
  if runtime.can_queue ~= nil and runtime.can_queue() then
    submissions[pending.document] = nil
    saved = compose.take(pending.document)
  end
  runtime.prompt(pending.session_id, reference.compile(context.read_files(pending.content)), function(_, error)
    if saved ~= nil then
      if error == nil then
        return
      end
      util.notify(error.message or vim.inspect(error), vim.log.levels.ERROR)
      if sidebar.surface_for_chat(pending.chat) ~= nil and pending.chat.session_id == pending.session_id
        and compose.is_empty(pending.document) then
        compose.put(pending.document, saved)
      end
      return
    end
    local current = submission_current(pending)
    if submissions[pending.document] == pending then
      submissions[pending.document] = nil
    end
    if not current then
      -- The runtime owns whether the old request was admitted or cancelled.
      -- A late callback must not mutate a replacement editor projection.
      return
    end
    if error ~= nil then
      util.notify(error.message or vim.inspect(error), vim.log.levels.ERROR)
      return
    end
    if compose_snapshot(pending.document) == pending.revision then
      compose.clear(pending.document)
    end
  end)
end

function M.send(options)
  local surface = target_surface(options)
  if surface == nil then
    return
  end
  local document = surface.compose
  local chat = surface.deck.current

  local content, error = compose.serialize(document)
  if content == nil then
    util.notify(error, vim.log.levels.ERROR)
    return
  end
  if #content == 0 or (#content == 1 and content[1].kind == "text" and content[1].text == "") then
    util.notify("compose buffer is empty", vim.log.levels.WARN)
    return
  end
  local active = submissions[document]
  if active ~= nil then
    if submission_current(active) then
      -- ACP v1 has one active prompt per session. Runtime-backed durable
      -- admission is separate; the editor cannot enqueue another prompt.
      util.notify("a compose submission is still in flight", vim.log.levels.WARN)
      return
    end
    -- An old session or disconnected client cannot hold this draft hostage.
    submissions[document] = nil
  end
  local pending = {
    document = document,
    chat = chat,
    session_id = chat.session_id,
    content = content,
    revision = compose_snapshot(document),
    generation = connection_generation,
    binding_generation = chat.binding_generation,
  }
  submissions[document] = pending

  if pending.session_id ~= nil then
    submit(pending)
    return
  end
  runtime.new_session(function(created, create_error)
    if not submission_current(pending) then
      return
    end
    if create_error ~= nil then
      submissions[document] = nil
      if create_error.kind ~= "cancelled" then
        util.notify(create_error.message or vim.inspect(create_error), vim.log.levels.ERROR)
      end
      return
    end
    local session_id = created and (created.session_id or created.id)
    if type(session_id) ~= "string" or session_id == "" then
      submissions[document] = nil
      util.notify("Phenix created a session without an id", vim.log.levels.ERROR)
      return
    end
    pending.session_id = session_id
    sidebar.bind_chat(chat, session_id)
    pending.binding_generation = chat.binding_generation
    submit(pending)
  end)
end

function M.toggle()
  sidebar.toggle()
end

function M.new(mode)
  local surface, error = sidebar.new(mode or "sidebar")
  if surface == nil and error ~= nil then
    util.notify(error, vim.log.levels.ERROR)
  end
  return surface
end


function M.logs(scope)
  logs.open(scope)
end

function M.cancel()
  local id = runtime.active_session()
  if waiting.waits(id and runtime.agent(id)) then
    waiting.choose(id)
  else
    runtime.cancel_active()
  end
end

-- A chat without a session and a draft: the next session can take its place.
local function is_blank(chat)
  return chat.session_id == nil and compose.is_empty(chat.compose)
end

local function create_session(surface, callback)
  local chat = surface and surface.deck.current
  sessions.new(function(value, error)
    local session_id = value and (value.session_id or value.id)
    if error == nil and chat ~= nil and session_id ~= nil then
      if chat.session_id ~= nil then
        sidebar.add_chat(surface, session_id)
      else
        sidebar.bind_chat(chat, session_id)
      end
    end
    if callback ~= nil then
      util.safe_call(callback, value, error)
    elseif error ~= nil and error.kind ~= "cancelled" then
      util.notify(error.message or vim.inspect(error), vim.log.levels.ERROR)
    end
  end)
end

function M.new_session(callback)
  create_session(target_surface(), callback)
end

---Show an empty chat next to the open ones. This asks nothing: a host that
---binds a model to each conversation creates it on the first send.
function M.empty_session()
  local surface = target_surface()
  runtime.leave_session(function(left, problem)
    if problem ~= nil then
      util.notify(problem.message or vim.inspect(problem), vim.log.levels.ERROR)
    elseif not left then
      create_session(surface)
    elseif surface ~= nil then
      if not is_blank(surface.deck.current) then
        sidebar.add_chat(surface)
      end
      sidebar.focus_compose(surface)
    end
  end)
end

---Take the chat out of its window. The session stays saved and, where the
---runtime keeps sessions running, goes on: `:Phenix session select` reopens it.
function M.close_session()
  local surface = sidebar.current_surface()
  if surface == nil then
    util.notify("no Phenix chat window is open", vim.log.levels.WARN)
    return
  end
  local chat = surface.deck.current
  local function remove()
    sidebar.remove_chat(chat, surface)
    compose.clear(chat.compose)
    if chat.session_id and runtime.release_session and not sidebar.has_chat(chat.session_id) then
      runtime.release_session(chat.session_id)
    end
  end
  if compose.is_empty(chat.compose) then return remove() end
  local keep, discard = "Keep the chat open", "Close it and discard the prompt"
  vim.ui.select({ keep, discard }, { prompt = "You did not send this prompt" }, function(choice)
    if choice == discard and sidebar.surface_for_chat(chat) == surface then remove() end
  end)
end

---Show a session in this window: the chat that already has it, else the empty
---one, else a new one.
function M.open_session(session_id, surface)
  surface = surface or target_surface()
  if surface == nil then
    return
  end
  for _, chat in ipairs(surface.deck.chats) do
    if chat.session_id == session_id then
      sidebar.show_chat(chat, surface)
      sidebar.focus_compose(surface)
      return
    end
  end
  if is_blank(surface.deck.current) then
    sidebar.bind_chat(surface.deck.current, session_id)
  else
    sidebar.add_chat(surface, session_id)
  end
  sidebar.focus_compose(surface)
end

---Open a session that may not be loaded yet, such as one that another started.
---@param opened? fun()
function M.load_session(session_id, opened)
  local surface = target_surface()
  local open = runtime.is_open(session_id)
  local load = open and runtime.activate_session or runtime.resume_session
  load(session_id, function(_, error)
    if error ~= nil then
      util.notify(error.message or vim.inspect(error), vim.log.levels.ERROR)
    else
      M.open_session(session_id, surface)
      if opened ~= nil then opened() end
    end
  end)
end

-- The orchestrator of the chat that is shown, or of the one shown last.
local function family()
  local surface = target_surface()
  return agents.root(surface and surface.session_id or runtime.active_session())
end

---The sessions that this one or its orchestrator started, with what they do.
function M.show_agents()
  local root = family()
  if root == nil or next(runtime.workers(root)) == nil then
    util.notify("This session has started no others", vim.log.levels.INFO)
    return
  end
  require("phenix_nvim.agent_list").open(root)
end

---Everything that a session and those it started said and did, by time.
function M.show_timeline()
  local root = family()
  if root == nil then
    util.notify("There is no session yet", vim.log.levels.INFO)
    return
  end
  require("phenix_nvim.timeline").open(root)
end

function M.choose_session()
  local surface = target_surface()
  sessions.choose(function(session_id, error)
    if error ~= nil then
      util.notify(error.message or vim.inspect(error), vim.log.levels.ERROR)
      return
    end
    if surface ~= nil and session_id ~= nil then
      M.open_session(session_id, surface)
    end
  end)
end

function M.cycle_session(offset)
  sidebar.cycle_chat(offset)
end

local function presentation_kind(item)
  local presentation = item and item.presentation
  if type(presentation) == "table" then
    return string.lower(tostring(presentation.kind or ""))
  end
  return string.lower(tostring(presentation or ""))
end

local function choice_label(item, selected)
  local name = item.name or item.id or "unknown"
  local id = item.id
  local marker = id ~= nil and id == selected and "✓ " or "  "
  local kind = presentation_kind(item)
  local glyph = kind == "router" and "󰒍" or "󰧑"
  local tag = kind == "router" and "router" or "model"
  local label = marker .. glyph .. " [" .. tag .. "] " .. name
  if item.description ~= nil and item.description ~= "" then
    label = label .. "  ·  " .. item.description
  end
  if kind == "router" and id ~= nil and id ~= name then
    label = label .. "  ·  " .. id
  end
  return label
end

local function open_external_auth(result)
  local uri = result and (result.url or result.uri)
  -- Browser authentication is provider-approved, but plugin output is not
  -- inherently a safe URI for opening on the user's machine. Do not invoke
  -- OS handlers for file:, javascript:, shell-like or plaintext remote links.
  if type(uri) ~= "string" or #uri > 4096
    or not uri:match("^https://[^/%?#]+")
    or uri:find("[%c%s\\]")
  then
    return false
  end
  local authority = uri:match("^https://([^/%?#]+)")
  if authority:find("@", 1, true) then
    return false
  end
  local instructions = result.instructions or result.prompt
  if result.user_code ~= nil then
    instructions = "Enter authorization code " .. tostring(result.user_code)
      .. " in your browser."
  end
  if instructions ~= nil and instructions ~= "" then
    util.notify(instructions, vim.log.levels.INFO)
  end
  if type(vim.ui.open) == "function" then
    local call_ok, handle, open_error = pcall(vim.ui.open, uri)
    if call_ok and open_error == nil then
      return true
    end
    local failure = call_ok and open_error or handle
    if failure ~= nil then
      util.notify(tostring(failure), vim.log.levels.WARN)
    end
  end
  util.notify("Open this URL to finish Phenix authentication: " .. uri, vim.log.levels.INFO)
  return true
end

local auth_generation = 0
local selection_generation = 0
local auth_progress
local oauth_attempt

local function close_auth_progress()
  local view = auth_progress
  auth_progress = nil
  if view then view.close() end
end

local function cancel_active_oauth(report_error)
  local pending = oauth_attempt
  oauth_attempt = nil
  close_auth_progress()
  if pending and type(runtime.cancel_authentication) == "function" then
    runtime.cancel_authentication(pending.identity, pending.attempt_id, function(_, problem)
      if report_error and problem and problem.kind ~= "unsupported" then
        util.notify(problem.message or "Could not cancel provider authorization",
          vim.log.levels.WARN)
      end
    end)
  end
end
local connection_state = runtime.status().connection
runtime.on_event(function(kind, status)
  if kind == "models" then
    -- An open picker was built from an older runtime catalog. Retire its
    -- callbacks; the user can reopen it against current advertised choices.
    selection_generation = selection_generation + 1
    return
  end
  if kind ~= "status" then
    return
  end
  local next_state = status.connection
  if connection_state == "ready" and next_state ~= "ready" then
    auth_generation = auth_generation + 1
    cancel_active_oauth()
    selection_generation = selection_generation + 1
    connection_generation = connection_generation + 1
    -- Pending editor callbacks from the old connection are no longer
    -- authorized to clear drafts. Phenix decides request admission itself.
    for document in pairs(submissions) do
      submissions[document] = nil
    end
  end
  connection_state = next_state
end)

local function authentication_kind(result)
  return result and string.lower(tostring(result.kind or "")) or ""
end

local function finish_authentication(callback, value, problem)
  if callback ~= nil then
    util.safe_call(callback, value, problem)
  elseif problem ~= nil then
    util.notify(problem.message or vim.inspect(problem),
      problem.kind == "pending" and vim.log.levels.INFO
        or (problem.kind == "remote_revocation_unconfirmed"
          and vim.log.levels.WARN or vim.log.levels.ERROR))
  end
end

-- A method ID is only unique within its provider and connection. Preserve
-- all three authoritative identities instead of submitting its UI label.
local function authentication_provider_id(method)
  return method.provider_id or method.provider
end

local function authentication_identity(method)
  local provider_id = authentication_provider_id(method)
  local connection_id = method.connection_id or method.connection
  local method_id = method.method_id or method.id
  if type(provider_id) ~= "string" or provider_id == ""
    or type(connection_id) ~= "string" or connection_id == ""
    or type(method_id) ~= "string" or method_id == ""
  then
    return nil
  end
  return {
    provider_id = provider_id,
    connection_id = connection_id,
    method_id = method_id,
    kind = method.kind,
    profile_id = method.profile_id,
  }
end

local function start_authentication(method, secret, callback)
  local identity = authentication_identity(method)
  local shown = method.provider_name or authentication_provider_id(method)
  if identity == nil then
    finish_authentication(callback, nil, {
      kind = "invalid_input",
      message = "Phenix advertised authentication without provider/connection/method identity",
    })
    return
  end
  auth_generation = auth_generation + 1
  local generation = auth_generation
  local function complete(value, problem)
    if generation ~= auth_generation then return end
    if oauth_attempt and oauth_attempt.generation == generation
      and problem and problem.kind ~= "expired" and problem.kind ~= "cancelled"
    then
      cancel_active_oauth()
    else
      if oauth_attempt and oauth_attempt.generation == generation then
        oauth_attempt = nil
      end
      close_auth_progress()
    end
    finish_authentication(callback, value, problem)
  end
  runtime.authenticate(identity, secret, function(result, problem)
    if generation ~= auth_generation then
      return
    end
    if problem ~= nil then
      complete(nil, problem)
      return
    end
    local kind = authentication_kind(result)
    if kind == "authenticated" then
      util.notify(shown .. " authentication completed", vim.log.levels.INFO)
      complete(result, nil)
      return
    end
    if kind == "stored" and result.verified == false then
      util.notify(shown .. " API key stored for profile "
        .. tostring(result.profile_id) .. "; authentication not yet verified",
        vim.log.levels.INFO)
      complete(result, nil)
      return
    end
    if kind ~= "external" and kind ~= "openbrowser" and kind ~= "deviceauthorization" then
      complete(nil, {
        kind = "protocol", message = "Phenix returned an unknown authentication state",
      })
      return
    end
    if not open_external_auth(result) then
      complete(nil, {
        kind = "protocol", message = "Phenix authentication did not provide an authorization URL",
      })
      return
    end
    if type(result.attempt_id) ~= "string"
      or type(runtime.poll_authentication) ~= "function" then
      complete(nil, {
        kind = "protocol",
        message = "The runtime cannot poll this authorization challenge",
      })
      return
    end
    oauth_attempt = { identity = result, attempt_id = result.attempt_id,
      generation = generation }
    auth_progress = auth_ui.pending("Phenix / " .. shown, function()
      if generation ~= auth_generation then return end
      -- Disarm the local callback generation first: an in-flight poll may
      -- return Completed while cancellation is racing with the runtime.
      auth_generation = auth_generation + 1
      cancel_active_oauth(true)
    end)
    -- Poll precisely this provider-owned attempt. Do not call begin() again,
    -- and never mark a browser-open action as successful authentication.
    local checks = 0
    local last_challenge = tostring(result.url) .. "\0"
      .. tostring(result.user_code or "")
    local function poll()
      if generation ~= auth_generation then return end
      checks = checks + 1
      if checks > 600 then
        complete(nil, {
          kind = "expired", message = "Authorization did not complete",
        })
        return
      end
      runtime.poll_authentication(result, result.attempt_id,
        function(status, problem)
          if generation ~= auth_generation then return end
          if problem then
            complete(nil, problem)
            return
          end
          local state = authentication_kind(status)
          if state == "authenticated" then
            util.notify(shown .. " authentication completed",
              vim.log.levels.INFO)
            complete(status, nil)
          elseif state == "pending" then
            vim.defer_fn(poll, 1000)
          elseif state == "awaiting_input" then
            local challenge = tostring(status.url) .. "\0"
              .. tostring(status.user_code or "")
            if challenge ~= last_challenge then
              if not open_external_auth(status) then
                complete(nil, {
                  kind = "protocol",
                  message = "Provider returned an unsafe authorization URL",
                })
                return
              end
              last_challenge = challenge
            end
            vim.defer_fn(poll, 1000)
          else
            complete(nil, {
              kind = state,
              message = "Provider authorization " .. state,
            })
          end
        end)
    end
    vim.defer_fn(poll, 1000)
  end)
end

function M.authenticate_method(method, callback)
  if authentication_identity(method) == nil then
    finish_authentication(callback, nil, {
      kind = "invalid_input",
      message = "Authentication method has no complete provider/connection identity",
    })
    return
  end
  local kind = string.lower(tostring(method.kind or ""))
  local api_key = kind == "apikey" or kind == "api_key" or kind == "api_token"
  local oauth = kind == "oauth" or kind == "oauthauthorizationcode"
    or kind == "oauthdevicecode" or kind == "oauth_authorization_code"
    or kind == "oauth_device_code"
  if not api_key and not oauth then
    finish_authentication(callback, nil, {
      kind = "unsupported",
      message = "Phenix advertised an unrecognized authentication kind",
    })
    return
  end
  if oauth then
    start_authentication(method, nil, callback)
    return
  end
  local generation = auth_generation
  local provider = method.provider_name or authentication_provider_id(method) or method.name or "provider"
  local function request_secret(named)
    util.input_secret(provider .. " API key: ", function(secret, input_error)
      if generation ~= auth_generation then return end
      if input_error ~= nil then
        finish_authentication(callback, nil, input_error)
        return
      end
      if secret == nil or secret == "" then
        finish_authentication(callback, nil, {
          kind = "cancelled", message = "authentication cancelled",
        })
        return
      end
      if type(secret) ~= "string" or secret:match("%S") == nil then
        finish_authentication(callback, nil, { message = "API key must not be empty" })
        return
      end
      local scoped = vim.deepcopy(method)
      if named then scoped.profile_id = named end
      start_authentication(scoped, secret, callback)
    end)
  end
  local function request_source(named)
    -- Only display operations admitted for the selected profile. Older
    -- runtimes supply neither flag; do not infer a missing individual grant
    -- when the other flag is present.
    local legacy = method.can_import == nil and method.can_bind_environment == nil
    local options = {}
    if legacy or method.can_import == true then
      options[#options + 1] = "Enter API key"
    end
    if legacy or method.can_bind_environment == true then
      options[#options + 1] = "Read from environment variable"
    end
    if #options == 0 then
      finish_authentication(callback, nil, {
        kind = "denied", message = "No credential source is authorized for this profile",
      })
      return
    end
    -- A question with one answer only costs a key press.
    if #options == 1 and options[1] == "Enter API key" then
      request_secret(named)
      return
    end
    auth_ui.select(options, { prompt = provider .. " API key source" }, function(choice)
      if generation ~= auth_generation then return end
      if choice == nil then
        finish_authentication(callback, nil, {
          kind = "cancelled", message = "authentication cancelled",
        })
        return
      end
      if choice == "Enter API key" then
        request_secret(named)
        return
      end
      if choice ~= "Read from environment variable" then
        finish_authentication(callback, nil, {
          kind = "invalid_input", message = "Unsupported API-key source choice",
        })
        return
      end
      if type(runtime.bind_auth_environment) ~= "function" then
        finish_authentication(callback, nil, {
          kind = "unsupported", message = "Environment source binding is unavailable",
        })
        return
      end
      -- The authentication strategy can advertise a provider-specific
      -- variable hint. Never assume OpenAI's variable for other providers.
      local suggested = method.environment_variable
      if type(suggested) ~= "string" or #suggested > 128
        or not suggested:match("^[A-Z_][A-Z0-9_]*$") then
        suggested = ""
      end
      vim.ui.input({
        prompt = "Environment variable name: ",
        default = suggested,
      }, function(name)
        if generation ~= auth_generation then return end
        if name == nil then
          finish_authentication(callback, nil, {
            kind = "cancelled", message = "authentication cancelled",
          })
          return
        end
        if type(name) ~= "string" or #name > 128
          or not name:match("^[A-Z_][A-Z0-9_]*$") then
          finish_authentication(callback, nil, {
            kind = "invalid_input", message = "Invalid environment variable name",
          })
          return
        end
        local scoped = vim.deepcopy(method)
        if named then scoped.profile_id = named end
        runtime.bind_auth_environment(authentication_identity(scoped), name,
          function(value, problem)
            if generation ~= auth_generation then return end
            if problem then
              finish_authentication(callback, nil, problem)
              return
            end
            if value and value.kind == "authenticated" and value.verified == true then
              util.notify(provider .. " authentication completed", vim.log.levels.INFO)
            elseif value and value.kind == "stored" then
              util.notify("Environment source stored; account not yet verified",
                vim.log.levels.WARN)
            end
            finish_authentication(callback, value, nil)
          end)
      end)
    end)
  end
  -- P1's credential store is scoped to one explicit named account. Never
  -- silently pick a profile, especially when multiple accounts share a method.
  if runtime.p1_active() and method.profile_id ~= nil then
    -- The exact profile was authorized by the native ACP host. Do not
    -- invite the editor to request a different account.
    request_source(method.profile_id)
  elseif runtime.p1_active() then
    vim.ui.input({
      prompt = "Credential profile ID (letters, digits, _ or -): ",
      default = method.profile_id or "personal",
    }, function(profile_id)
      if generation ~= auth_generation then return end
      if profile_id == nil then
        finish_authentication(callback, nil, {
          kind = "cancelled", message = "authentication cancelled",
        })
      elseif type(profile_id) ~= "string" or profile_id == ""
        or #profile_id > 64 or profile_id:find("[^%w_-]")
      then
        finish_authentication(callback, nil, {
          kind = "invalid_input", message = "Invalid credential profile ID",
        })
      else
        request_source(profile_id)
      end
    end)
  else
    request_source(method.profile_id)
  end
end

local function authentication_label(method)
  local provider = method.provider_name or authentication_provider_id(method) or "provider"
  local connection = method.connection_name or method.connection_label
    or method.connection_id or method.connection
  local name = method.label or method.name or method.method_id or method.id or "authentication"
  local label = provider
  if type(connection) == "string" and connection ~= "" then
    -- Do not repeat a provider that is named by its connection.
    label = vim.startswith(connection, provider) and connection
      or label .. " / " .. connection
  end
  label = label .. " / " .. name
  -- A generated identifier tells the user nothing.
  if type(method.profile_id) == "string" and method.profile_id ~= ""
    and not method.profile_id:match("^%x+%-%x+%-%x+%-%x+%-%x+$")
  then
    label = label .. " [" .. method.profile_id .. "]"
  end
  if method.description ~= nil and method.description ~= "" then
    label = label .. "  ·  " .. method.description
  end
  return label
end

local function choose_authentication_method(methods, prompt, callback)
  if #methods == 0 then
    finish_authentication(callback, nil, { message = "No Phenix authentication method is available" })
    return
  end
  if #methods == 1 then
    M.authenticate_method(methods[1], callback)
    return
  end
  local picker_generation = auth_generation
  auth_ui.select(methods, {
    prompt = prompt,
    format_item = authentication_label,
  }, function(method)
    if picker_generation ~= auth_generation or method == nil then
      return
    end
    M.authenticate_method(method, callback)
  end)
end

-- A provider without a name of its own is known by what its connections draw
-- from, for example "OpenAI API, ChatGPT plan".
local function provider_title(provider)
  if provider.label and provider.label ~= provider.id then return provider.label end
  local names = {}
  for _, connection in ipairs(provider.connections or {}) do
    if type(connection.label) == "string" and connection.label ~= connection.id then
      names[#names + 1] = connection.label
    end
  end
  return #names > 0 and table.concat(names, ", ") or provider.id
end

-- Sign in, sign out or choose a model: one list, the same as for `:Phenix model`.
local function open_accounts()
  M.choose_selection({ accounts = true })
end

function M.providers()
  runtime.list_providers(function(result, problem)
    if problem then
      if problem.kind ~= "cancelled" then
        util.notify(problem.message or vim.inspect(problem), vim.log.levels.WARN)
      end
      return
    end
    if runtime.selects_models() then open_accounts(); return end
    local providers = result and result.providers or {}
    if #providers == 0 then
      util.notify("No installed Phenix provider registrations", vim.log.levels.INFO)
      return
    end
    auth_ui.select(providers, {
      prompt = "Installed Phenix providers (not authenticated)",
      format_item = provider_title,
    }, function(provider)
      if not provider then return end
      local connections = {}
      for _, connection in ipairs(provider.connections or {}) do
        local methods = {}
        for _, method in ipairs(connection.auth_methods or {}) do
          methods[#methods + 1] = method.label or method.id
        end
        connections[#connections + 1] = (connection.label or connection.id)
          .. " (" .. (#methods == 0 and "no auth" or table.concat(methods, ", ")) .. ")"
      end
      util.notify(provider_title(provider)
        .. " — registered, not authenticated: " .. table.concat(connections, "; "),
        vim.log.levels.INFO)
    end)
  end)
end

-- Never infer the account from an authentication method or model name.
-- Revocation requires the exact connection/profile and an explicit confirmation.
---@param label? string the account as the user knows it
function M.revoke_credential(provider_id, connection_id, profile_id, callback, label)
  local ids = { provider_id, connection_id, profile_id }
  for _, value in ipairs(ids) do
    if type(value) ~= "string" or value == ""
      or #value > 64 or value:find("[^%w_-]")
    then
      finish_authentication(callback, nil, {
        kind = "invalid_input", message = "Invalid provider/connection/profile identity",
      })
      return
    end
  end
  -- Signing out cannot be undone, and chats belong to one sign-in.
  local prompt = label and "Sign out of " .. label .. "? Its chats then need another model."
    or "Revoke " .. provider_id .. " / " .. connection_id .. " / " .. profile_id .. " credential?"
  local confirm = label and "Sign out" or "Revoke"
  auth_ui.select({ "Cancel", confirm }, { prompt = prompt }, function(choice)
    if choice ~= confirm then
      if callback then util.safe_call(callback, nil, {
        kind = "cancelled", message = "Credential revocation cancelled",
      }) end
      return
    end
    runtime.revoke_credential(provider_id, connection_id, profile_id,
      function(value, problem)
        if problem then
          if connection_id == "chatgpt"
            and problem.provider_code == "RemoteRevocationUnconfirmed"
          then
            finish_authentication(callback, nil, {
              kind = "remote_revocation_unconfirmed",
              provider_code = "RemoteRevocationUnconfirmed",
              message = "ChatGPT credentials were removed locally, but remote sign-out "
                .. "could not be confirmed. Disconnect the session in ChatGPT settings.",
            })
          else
            finish_authentication(callback, nil, problem)
          end
          return
        end
        if not value or value.revoked ~= true then
          finish_authentication(callback, nil, { kind = "protocol",
            message = "Phenix did not confirm credential revocation" })
          return
        end
        util.notify(label and "Signed out of " .. label or "Credential revoked: " .. provider_id
          .. " / " .. connection_id .. " / " .. profile_id, vim.log.levels.INFO)
        finish_authentication(callback, value, nil)
      end)
  end)
end

function M.authenticate()
  if type(runtime.list_providers) ~= "function"
    or type(runtime.list_authentication_methods) ~= "function"
    or type(runtime.authenticate) ~= "function"
  then
    util.notify("The installed Phenix runtime does not expose application authentication yet",
      vim.log.levels.WARN)
    return
  end
  auth_generation = auth_generation + 1
  cancel_active_oauth()
  local generation = auth_generation
  -- Discovery must precede credential capabilities and account status.
  -- An unconfigured account must never prevent the declared provider picker.
  runtime.list_providers(function(result, problem)
    if generation ~= auth_generation then return end
    if problem then
      util.notify(problem.message or vim.inspect(problem),
        problem.kind == "unsupported" and vim.log.levels.WARN or vim.log.levels.ERROR)
      return
    end
    if runtime.selects_models() then open_accounts(); return end
    local providers = {}
    for _, provider in ipairs(result and result.providers or {}) do
      if type(provider) == "table" and type(provider.id) == "string"
        and provider.id ~= "" and type(provider.connections) == "table"
      then
        providers[#providers + 1] = provider
      end
    end
    if #providers == 0 then
      util.notify("No declared Phenix providers are installed", vim.log.levels.WARN)
      return
    end
    -- Keep the catalog visible, but put declared sign-in methods within
    -- reach of the native picker's number keys. This grants no authority.
    local function has_method(provider)
      for _, connection in ipairs(provider.connections) do
        if type(connection) == "table" and type(connection.auth_methods) == "table"
          and #connection.auth_methods > 0 then return true end
      end
      return false
    end
    table.sort(providers, function(a, b)
      local first, second = has_method(a), has_method(b)
      if first ~= second then return first end
      return a.id < b.id
    end)
    -- Always show the catalog, even for a single provider or with no
    -- authenticated accounts. This is a provider *selection*, not login.
    auth_ui.select(providers, {
      prompt = "Phenix provider (declared, not authenticated)",
      format_item = function(item)
        local label = provider_title(item)
        if not has_method(item) and #item.connections > 0 then
          return label .. "  (no sign-in method)"
        end
        return label
      end,
    }, function(provider)
      if generation ~= auth_generation or not provider then return end
      -- Only after the user selects a provider do we discover admitted
      -- auth methods. Credential capability errors cannot hide the catalog.
      runtime.list_authentication_methods(function(methods_page, method_problem)
        if generation ~= auth_generation then return end
        if method_problem then
          util.notify(method_problem.message or vim.inspect(method_problem),
            method_problem.kind == "unsupported" and vim.log.levels.WARN
              or vim.log.levels.ERROR)
          return
        end
        local offered = {}
        for _, method in ipairs(methods_page and methods_page.methods or {}) do
          if authentication_provider_id(method) == provider.id then
            offered[#offered + 1] = method
          end
        end
        if #offered == 0 then
          util.notify(provider_title(provider)
            .. " is declared, but has no authorized authentication method",
            vim.log.levels.WARN)
          return
        end
        choose_authentication_method(offered,
          "Authenticate " .. provider_title(provider))
      end)
    end)
  end)
end

local function model_selections(result)
  local models = {}
  local seen = {}
  for _, item in ipairs(result and result.available or {}) do
    if presentation_kind(item) == "model"
      and type(item.provider) == "string"
      and item.provider ~= ""
      and type(item.model) == "string"
      and item.model ~= ""
      and type(item.id) == "string"
      and item.id ~= ""
      -- Runtime management must explicitly affirm each entitlement.
      -- Missing fields are not proof of authorization or credential readiness.
      and item.authorized == true
      and item.selectable == true
      and item.authenticated == true
    then
      -- Same display names from distinct connections/accounts remain separate.
      -- No fallback-derived identity may ever be submitted as a model choice.
      if not seen[item.id] then
        seen[item.id] = true
        table.insert(models, item)
      end
    end
  end
  table.sort(models, function(left, right)
    if left.provider ~= right.provider then
      return left.provider < right.provider
    end
    if left.model ~= right.model then
      return left.model < right.model
    end
    return tostring(left.thinking or "") < tostring(right.thinking or "")
  end)
  return models
end

local function distinct(models, field)
  local values = {}
  local seen = {}
  for _, item in ipairs(models) do
    local value = item[field]
    local key = value == nil and "\0" or tostring(value)
    if not seen[key] then
      seen[key] = true
      table.insert(values, value)
    end
  end
  table.sort(values, function(left, right)
    return tostring(left or "") < tostring(right or "")
  end)
  return values
end

local function filter_models(models, field, value)
  local filtered = {}
  for _, item in ipairs(models) do
    if item[field] == value then
      table.insert(filtered, item)
    end
  end
  return filtered
end

local function selected_marker(result, candidates)
  for _, item in ipairs(candidates) do
    if item.id == result.selected then
      return "✓ "
    end
  end
  return "  "
end

-- The model list has already been filtered using runtime-provided readiness.
-- A failed or revoked selection is rejected by Phenix; the frontend cannot
-- authenticate an unrelated connection and retry a stale model identity.
local function apply_model_selection(item, provider_name)
  runtime.select(item.id, function(result, error)
    if error ~= nil then
      util.notify(error.message or vim.inspect(error), vim.log.levels.ERROR)
      return
    end
    local label = (provider_name or item.provider) .. " / " .. item.model
    if item.thinking ~= nil and item.thinking ~= "" then
      label = label .. " / " .. item.thinking
    end
    util.notify(label, vim.log.levels.INFO)
  end)
end

local function choose_thinking(result, models, provider, provider_name, model, generation)
  local variants = filter_models(filter_models(models, "provider", provider), "model", model)
  if #variants == 1 then
    apply_model_selection(variants[1], provider_name)
    return
  end
  vim.ui.select(variants, {
    prompt = "Thinking for " .. model,
    format_item = function(item)
      local label = item.thinking or "default"
      local account = item.profile_name or item.profile_id
      local connection = item.connection_name or item.connection_id
      if type(connection) == "string" and connection ~= "" then
        label = label .. " / " .. connection
      end
      if type(account) == "string" and account ~= "" then
        label = label .. " / " .. account
      end
      return (item.id == result.selected and "✓ " or "  ") .. label
    end,
  }, function(item)
    if generation ~= selection_generation then
      return
    end
    if item ~= nil then
      apply_model_selection(item, provider_name)
    end
  end)
end

local function choose_model(result, models, provider, provider_name, generation)
  local provider_models = filter_models(models, "provider", provider)
  local names = distinct(provider_models, "model")
  vim.ui.select(names, {
    prompt = "Model for " .. provider_name,
    format_item = function(model)
      local variants = filter_models(provider_models, "model", model)
      return selected_marker(result, variants) .. model
    end,
  }, function(model)
    if generation ~= selection_generation then
      return
    end
    if model ~= nil then
      choose_thinking(result, models, provider, provider_name, model, generation)
    end
  end)
end

local function provider_authentication_methods(methods, provider)
  local matches = {}
  for _, method in ipairs(methods or {}) do
    if authentication_provider_id(method) == provider then
      table.insert(matches, method)
    end
  end
  return matches
end

local function provider_display_name(methods, models, provider)
  for _, item in ipairs(models or {}) do
    if item.provider == provider
      and type(item.provider_name) == "string"
      and item.provider_name ~= ""
    then
      return item.provider_name
    end
  end
  for _, method in ipairs(methods or {}) do
    if authentication_provider_id(method) == provider
      and type(method.provider_name) == "string"
      and method.provider_name ~= ""
    then
      return method.provider_name
    end
  end
  return provider
end

local function provider_choices(models, methods)
  local providers = distinct(models, "provider")
  local seen = {}
  for _, provider in ipairs(providers) do
    seen[provider] = true
  end
  for _, method in ipairs(methods or {}) do
    local provider = authentication_provider_id(method)
    if type(provider) == "string" and provider ~= "" and not seen[provider] then
      seen[provider] = true
      table.insert(providers, provider)
    end
  end
  table.sort(providers)
  return providers
end

local function provider_needs_authentication(methods)
  if #methods == 0 then
    return false
  end
  for _, method in ipairs(methods) do
    if method.authenticated == true then
      return false
    end
  end
  return true
end

local function continue_provider_selection(provider, provider_name, generation)
  runtime.list_selections(function(result, error)
    if generation ~= selection_generation then
      return
    end
    if error ~= nil then
      util.notify(error.message or vim.inspect(error), vim.log.levels.ERROR)
      return
    end
    local models = filter_models(model_selections(result), "provider", provider)
    if #models == 0 then
      util.notify("Phenix did not discover any models for " .. provider_name, vim.log.levels.WARN)
      return
    end
    choose_model(result, models, provider, provider_name, generation)
  end)
end

-- Never the model of another chat than the one that is shown.
local function shows_draft()
  local surface = sidebar.current_surface()
  return surface ~= nil and surface.session_id == nil
end

---@param action? "summary"|"edit" choose a model for summaries, or open the lists
function M.choose_alternative(action)
  if action == "edit" then
    vim.cmd.edit(vim.fn.fnameescape(require("phenix_nvim.alternatives").path()))
    return
  end
  runtime.choose_alternative({ summary = action == "summary", draft = shows_draft() }, function(label, problem)
    if label then
      util.notify((action == "summary" and "%s writes summaries at a usage limit. "
        or "%s goes on at a usage limit. "):format(label) .. ":Phenix alternatives edit shows the lists")
    elseif problem and problem.kind ~= "cancelled" then
      util.notify(problem.message or vim.inspect(problem), vim.log.levels.WARN)
    end
  end)
end

---@param level? string without it the user chooses
function M.choose_effort(level)
  runtime.choose_effort({ level = level, draft = shows_draft() }, function(selection, problem)
    if selection then
      util.notify("Phenix model: " .. selection.selected, vim.log.levels.INFO)
    elseif problem.kind ~= "cancelled" then
      util.notify(problem.message or vim.inspect(problem), vim.log.levels.WARN)
    end
  end)
end

function M.known_efforts()
  return runtime.known_efforts(shows_draft())
end

---@param options? { accounts?: boolean, created?: boolean } `created` if this made the session
function M.choose_selection(options)
  selection_generation = selection_generation + 1
  local generation = selection_generation

  -- The P1 ACP catalog exposes opaque, session-scoped model IDs and
  -- display names, not application-scoped provider/account/readiness fields.
  -- Never fabricate those fields from labels or infer authorization from an
  -- authentication method. Use ACP's validated session/set_config_option
  -- picker for every P1 configuration (including the combined auth preset).
  if runtime.p1_active() then
    local surface = sidebar.current_surface()
    runtime.choose_model(function(selection, problem)
      if generation ~= selection_generation then return end
      if problem and problem.kind == "session_required" and not (options and options.created) then
        create_session(surface or target_surface(), function(_, failure)
          if failure == nil then
            M.choose_selection({ created = true })
          elseif failure.kind ~= "cancelled" then
            util.notify(failure.message or vim.inspect(failure), vim.log.levels.ERROR)
          end
        end)
      elseif problem then
        if problem.kind ~= "cancelled" then
          util.notify(problem.message or vim.inspect(problem), vim.log.levels.WARN)
        end
      elseif selection then
        util.notify("Phenix model: " .. tostring(selection.selected), vim.log.levels.INFO)
      end
    end, {
      -- Never the model of another chat than the one that is shown.
      draft = surface ~= nil and surface.session_id == nil,
      accounts = options ~= nil and options.accounts,
    })
    return
  end
  runtime.list_authentication_methods(function(auth_result, auth_error)
    if generation ~= selection_generation then
      return
    end
    if auth_error ~= nil then
      util.notify(auth_error.message or vim.inspect(auth_error), vim.log.levels.ERROR)
      return
    end

    runtime.list_selections(function(result, error)
      if generation ~= selection_generation then
        return
      end
      if error ~= nil then
        util.notify(error.message or vim.inspect(error), vim.log.levels.ERROR)
        return
      end

      local models = model_selections(result)
      local methods = auth_result and auth_result.methods or {}
      local providers = provider_choices(models, methods)
      if #providers == 0 then
        util.notify("No Phenix model providers are available", vim.log.levels.WARN)
        return
      end

      vim.ui.select(providers, {
        prompt = "Phenix provider",
        format_item = function(provider)
          local candidates = filter_models(models, "provider", provider)
          local auth_methods = provider_authentication_methods(methods, provider)
          local requires_auth = provider_needs_authentication(auth_methods)
          local suffix = requires_auth and "  ·  authentication required" or ""
          return selected_marker(result, candidates)
            .. provider_display_name(auth_methods, candidates, provider) .. suffix
        end,
      }, function(provider)
        if generation ~= selection_generation or provider == nil then
          return
        end
        local candidates = filter_models(models, "provider", provider)
        local auth_methods = provider_authentication_methods(methods, provider)
        local provider_name = provider_display_name(auth_methods, candidates, provider)
        if provider_needs_authentication(auth_methods) then
          choose_authentication_method(
            auth_methods, "Authenticate " .. provider_name, function(_, auth_problem)
              if generation ~= selection_generation then
                return
              end
              if auth_problem ~= nil then
                if auth_problem.kind ~= "cancelled" and auth_problem.kind ~= "pending" then
                  util.notify(auth_problem.message or vim.inspect(auth_problem), vim.log.levels.ERROR)
                end
                return
              end
              continue_provider_selection(provider, provider_name, generation)
            end
          )
          return
        end
        if #candidates == 0 then
          util.notify("Phenix did not discover any models for " .. provider_name, vim.log.levels.WARN)
          return
        end
        choose_model(result, models, provider, provider_name, generation)
      end)
    end)
  end)
end
return M
