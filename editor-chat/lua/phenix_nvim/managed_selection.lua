-- Accounts and their models for managed conversations. Each account or keyless
-- connection is a folder, in which the user signs in and out and chooses one
-- exact model. The editor stores no credentials and grants no model.
local colors = require("phenix_nvim.ui.colors")
local tree = require("phenix_nvim.ui.tree")
local usage = require("phenix_nvim.usage")

local M = {}

-- What each connection draws from, as its provider names it. Presentation
-- only. An unnamed connection shows its identifiers.
local names = {}

-- Catalogs stay valid for a runtime process, so a second picker opens at once.
local catalogs = setmetatable({}, { __mode = "k" })

---Learn the names from a provider list.
function M.learn(page)
  for _, provider in ipairs(page and page.providers or {}) do
    for _, connection in ipairs(provider.connections or {}) do
      if type(connection.label) == "string" and connection.label ~= "" then
        names[provider.id .. "/" .. connection.id] = connection.label
      end
    end
  end
end

function M.forget(client)
  catalogs[client] = nil
end

local function problem(kind, message)
  return { kind = kind, message = message }
end

local function connection_label(item)
  return names[item.provider_id .. "/" .. item.connection_id]
    or item.provider_id .. " / " .. item.connection_id
end

local function folder_id(account)
  return account.provider_id .. "/" .. account.connection_id .. "/" .. account.profile_id
end

---The name to show for a selection, such as "ChatGPT plan / GPT 6.1 Sol".
function M.describe(selection, label)
  return connection_label(selection) .. " / " .. (label or selection.model_id)
end

local function same_model(a, b)
  return a and b and a.provider_id == b.provider_id and a.connection_id == b.connection_id
    and a.profile_id == b.profile_id and a.protocol_id == b.protocol_id
    and a.model_id == b.model_id
end

-- `retry` is what the user does to try again.
local function explain(label, err, retry)
  retry = retry or "press r"
  if err.kind == "cancelled" then return "Sign-in cancelled." end
  if err.provider_code == "AuthenticationRequired" then
    return err.reason == "Rejected" and label .. " no longer accepts the saved sign-in. Sign in again."
      or "You are not signed in."
  end
  if err.reason == "Locked" then
    return "Your keyring is locked. Unlock it, then " .. retry .. "."
  elseif err.reason == "CredentialStore" then
    return "The saved sign-in cannot be read. Sign in again, or " .. retry .. "."
  elseif err.reason == "TokenRefresh" then
    return "The saved sign-in could not be renewed. Press r to retry, or sign in again."
  elseif err.reason == "Network" then
    return label .. " could not be reached. Check the connection, then " .. retry .. "."
  elseif err.reason == "Response" then
    return label .. " sent an answer that Phenix cannot read."
  elseif err.reason == "HttpStatus" then
    local detail = " (HTTP " .. tostring(err.status) .. ")."
    if err.status == 401 or err.status == 403 then
      return label .. " refused this account" .. detail
        .. "\nIts plan, workspace or region may not allow this use."
    elseif err.status == 429 then
      return label .. " reports a usage limit" .. detail .. " Try again later."
    end
    return label .. " is not available" .. detail .. " Wait a moment, then " .. retry .. "."
  end
  return err.message or vim.inspect(err)
end

---The same in a few words, for the table.
local function short_problem(err)
  if err.reason == "Rejected" then return "sign-in rejected" end
  if err.reason == "Locked" then return "keyring locked, Enter unlocks" end
  if err.reason == "CredentialStore" then return "saved sign-in unreadable" end
  if err.reason == "TokenRefresh" then return "sign-in expired" end
  if err.reason == "Network" then return "not reachable" end
  if err.reason == "HttpStatus" then
    if err.status == 429 then return "usage limit" end
    return (err.status == 401 or err.status == 403) and "account refused" or "HTTP " .. tostring(err.status)
  end
  return err.reason == "Response" and "unreadable answer" or "not available"
end

---Why a new API key was not saved.
function M.explain_key(account, err)
  local label = connection_label(account)
  if err.provider_code == "AuthenticationRequired" then
    return label .. " did not accept this key."
  end
  return explain(label, err, "try again")
end

-- Read every page before offering a catalog. A revision change means that the
-- offered models no longer belong together.
---@param unlock? boolean let the desktop ask for the password of a locked keyring
---@param name? string a model to add that the connection does not list
local function fetch(client, account, callback, unlock, name)
  local models, revision, cursors = {}, nil, {}
  local function page(cursor)
    client:get_provider_models(account.provider_id, account.connection_id, {
      profile_id = account.profile_id, cursor = cursor, limit = 256,
      unlock = cursor == nil and unlock or nil, name = name,
    }, function(value, failure)
      if failure then callback(nil, failure); return end
      if type(value) ~= "table" or (value.profile_id or vim.NIL) ~= (account.profile_id or vim.NIL)
        or type(value.revision) ~= "number"
        or (revision ~= nil and revision ~= value.revision)
      then
        callback(nil, problem("conflict", "The model list changed. Press r to reload.")); return
      end
      revision = value.revision
      for _, model in ipairs(value.models or {}) do
        if model.selectable == true and model.connection_id == account.connection_id
          and type(model.protocol_id) == "string" and model.protocol_id ~= ""
          and type(model.id) == "string" and model.id ~= ""
        then
          models[#models + 1] = model
        end
      end
      local next_cursor = value.next_cursor
      if type(next_cursor) ~= "string" or next_cursor == "" then
        callback({ models = models, revision = revision, example = value.unlisted_example }, nil)
      elseif cursors[next_cursor] then
        callback(nil, problem("protocol", "Repeated model catalog cursor"))
      else
        cursors[next_cursor] = true
        page(next_cursor)
      end
    end)
  end
  page(nil)
end

-- A connection without an account in Phenix, such as Claude Code. Its models
-- replace the few that the runtime always offers.
local function keyless_selection(connection, model)
  return { anonymous = true, provider_id = connection.provider_id,
    connection_id = connection.connection_id, protocol_id = model.protocol_id,
    model_id = model.id }
end

local function efforts_of(model)
  return type(model.efforts) == "table" and #model.efforts > 0 and model.efforts or nil
end

---The same model with another effort.
---@param level? string nil for the model's default
---@return table selection, string label
function M.with_effort(selection, label, level)
  selection = vim.deepcopy(selection)
  selection.effort = level
  return selection, level and label .. ", " .. level or label
end

-- The catalog of an account or of a connection without one.
local function catalog_of(client, account, callback)
  local cached = catalogs[client] or {}
  catalogs[client] = cached
  local id = account.profile_id and folder_id(account)
    or account.provider_id .. "/" .. account.connection_id
  if cached[id] then callback(cached[id]); return end
  fetch(client, account, function(catalog, failure)
    cached[id] = catalog
    callback(catalog, failure)
  end)
end

local function listed_model(catalog, wanted)
  for _, model in ipairs(catalog and catalog.models or {}) do
    if model.id == wanted.model_id and model.protocol_id == wanted.protocol_id then return model end
  end
end

---How much a model can think, as its provider reports it.
---@param wanted table the selection of the model
---@param callback fun(efforts: string[]?, problem: table?, label: string?, selection: table?)
---the selection is the same model as offered now, with its default effort
function M.efforts(client, wanted, callback)
  catalog_of(client, wanted, function(catalog, failure)
    if failure then
      callback(nil, problem("unavailable", explain(connection_label(wanted), failure, "try again"))); return
    end
    local model = listed_model(catalog, wanted)
    local label = M.describe(wanted, model and (model.label or model.id))
    local levels = model and efforts_of(model)
    if not levels then
      callback(nil, problem("unsupported", label .. " reports no levels of effort")); return
    end
    local selection = vim.deepcopy(wanted)
    selection.effort = nil
    if wanted.anonymous ~= true then selection.revision = catalog.revision end
    callback(levels, nil, label, selection)
  end)
end

---The levels that are known without asking the provider, for a completion.
function M.known_efforts(client, wanted)
  local cached = client and catalogs[client] or {}
  local id = wanted.profile_id and folder_id(wanted) or wanted.provider_id .. "/" .. wanted.connection_id
  local model = listed_model(cached[id], wanted)
  return model and efforts_of(model) or {}
end

---Find a model chosen earlier in what the runtime offers now.
---@param anonymous? table[] keyless offers from the runtime
---@param wanted table its earlier selection
---@param callback fun(selection: table?) nil if the account cannot use it now
function M.renew(client, anonymous, wanted, callback)
  for _, offer in ipairs(anonymous or {}) do
    if same_model(offer, wanted) then callback(M.with_effort(offer, "", wanted.effort), nil); return end
  end
  local keyless = wanted.anonymous == true
  if keyless and not vim.iter(anonymous or {}):any(function(offer)
    return offer.provider_id == wanted.provider_id and offer.connection_id == wanted.connection_id
  end) then callback(nil); return end
  if not keyless and type(wanted.profile_id) ~= "string" then callback(nil); return end
  catalog_of(client, wanted, function(catalog)
    if not listed_model(catalog, wanted) then callback(nil)
    elseif keyless then callback(vim.deepcopy(wanted))
    else callback(vim.tbl_extend("force", wanted, { revision = catalog.revision })) end
  end)
end

-- People write "ChatGPT/gpt6.3-sol" for what is listed as "ChatGPT plan / GPT-6.3 Sol".
local function plain(text)
  return (text:lower():gsub("[^%w]", ""))
end

---Find a model by the names that the list shows, or by identifiers. A level of effort can
---follow the name, such as "ChatGPT/gpt6.3-sol high".
---@param anonymous? table[] keyless offers from the runtime
---@param name string such as "ChatGPT/gpt6.3-sol"
---@param callback fun(found: { selection: table, label: string, images?: boolean }[], close: string[])
function M.find(client, anonymous, name, callback)
  local provider, model = name:match("^([^/]*)/(.*)$")
  if provider == nil then provider, model = "", name end
  provider, model = plain(provider), plain(model)
  -- A model with exactly this name comes before one with a level behind its name.
  local found, leveled, close = {}, {}, {}
  local function finish() callback(#found > 0 and found or leveled, vim.tbl_values(close)) end
  local function fits(connection)
    for _, own in ipairs({ connection_label(connection), connection.provider_id, connection.connection_id }) do
      if vim.startswith(plain(own), provider) then return true end
    end
    return false
  end
  local function consider(selection, label, images, efforts)
    local names = { plain(selection.model_id), plain(label) }
    local full = M.describe(selection, label)
    for _, level in ipairs(efforts or {}) do
      if names[1] .. plain(level) == model or names[2] .. plain(level) == model then
        local chosen, title = M.with_effort(selection, full, level)
        leveled[#leveled + 1] = { selection = chosen, label = title, images = images }
        break
      end
    end
    if vim.list_contains(names, model) then
      found[#found + 1] = { selection = selection, label = full, images = images }
    elseif model ~= "" and (names[1]:find(model, 1, true) or names[2]:find(model, 1, true)
      or vim.startswith(names[1], model:sub(1, 4))) then
      close[selection.provider_id .. "/" .. (selection.profile_id or "") .. "/" .. selection.model_id] = full
    end
  end
  client:credential_capabilities(function(grants)
    client:list_providers(function(page)
      M.learn(page)
      -- A connection without an account may list more than the runtime offers.
      local keyless, listed = {}, {}
      for _, offer in ipairs(anonymous or {}) do
        if fits(offer) then
          local id = offer.provider_id .. "/" .. offer.connection_id
          if not keyless[id] then
            keyless[id] = true
            listed[#listed + 1] = { provider_id = offer.provider_id, connection_id = offer.connection_id }
          end
          consider(vim.deepcopy(offer), offer.model_id)
        end
      end
      if #found > 0 then listed = {} end
      local accounts = type(grants) == "table" and type(grants.profiles) == "table" and grants.profiles or {}
      accounts = vim.list_extend(vim.tbl_filter(fits, accounts), listed)
      local left = #accounts
      if left == 0 then finish(); return end
      for _, account in ipairs(accounts) do
        catalog_of(client, account, function(catalog)
          for _, item in ipairs(catalog and catalog.models or {}) do
            local images
            if type(item.images) == "boolean" then images = item.images end
            local selection = account.profile_id == nil and keyless_selection(account, item)
              or { provider_id = account.provider_id, connection_id = account.connection_id,
                profile_id = account.profile_id, protocol_id = item.protocol_id, model_id = item.id,
                revision = catalog.revision }
            consider(selection, item.label or item.id, images, efforts_of(item))
          end
          left = left - 1
          if left == 0 then finish() end
        end)
      end
    end)
  end)
end

-- States by shape and color. The text beside them says the same.
local USABLE, SIGNED_OUT = { "●", "DiagnosticOk" }, { "○", colors.MUTED }
local FAILED = { "×", "DiagnosticError" }

local METHODS = { ApiKey = "󰌆 API key", OAuthAuthorizationCode = "󰖟 OAuth" }

local function model_count(folder)
  return #vim.tbl_filter(function(entry) return entry.value ~= nil end, folder.entries)
end

local function count(number)
  return number == 1 and "1 model" or number .. " models"
end

---@class PhenixManagedChoice
---@field anonymous? table[] keyless offers from the runtime
---@field project_reads_ask? boolean whether chats can ask to read the project
---@field continues? boolean whether an existing conversation gets the model
---@field current? table the selection in use, if known
---@field accounts? boolean start with the accounts instead of the current model
---@field note? string why the user has to choose
---@field usage fun(account: table, again: boolean, callback: fun(usage: phenix.Usage))
---@field sign_out fun(account: table, label: string, callback: fun(value: any, problem: any))
---@field authenticate fun(method: table, callback: fun(value: any, problem: any))

---`images` tells whether the model reads images; nil if its provider does not say.
---@param callback fun(selection: table?, problem: table?, label: string?, images: boolean?)
function M.choose(client, choice, callback)
  local cached = catalogs[client] or {}
  catalogs[client] = cached
  local folders, accounts, by_folder, keyless = {}, {}, {}, {}
  local view

  -- The effort of each model that has one, so that loading again keeps it.
  local levels = {}
  local function level_key(selection)
    return table.concat({ selection.provider_id, selection.connection_id, selection.profile_id or "",
      selection.protocol_id, selection.model_id }, "\0")
  end
  if choice.current then levels[level_key(choice.current)] = choice.current.effort end

  -- `model` is what the provider says about it.
  local function model_entry(selection, model)
    local label = model.label or model.id
    local images
    if type(model.images) == "boolean" then images = model.images end
    local entry = { label = label, detail = label ~= model.id and model.id or nil,
      value = { selection = selection, label = label, images = images },
      current = same_model(selection, choice.current) }
    local key, efforts = level_key(selection), efforts_of(model)
    entry.setting = levels[key] and levels[key] .. " effort"
    if efforts then
      -- From the default to each level and back.
      function entry.adjust()
        local at = 0
        for index, level in ipairs(efforts) do if level == levels[key] then at = index end end
        levels[key] = efforts[at + 1]
        entry.setting = (levels[key] or "default") .. " effort"
      end
    end
    return entry
  end

  for _, offer in ipairs(choice.anonymous or {}) do
    local id = offer.provider_id .. "/" .. offer.connection_id
    local folder = by_folder[id]
    if not folder then
      folder = { id = id, entries = {} }
      by_folder[id] = folder
      keyless[#keyless + 1] = { folder = folder, entries = folder.entries,
        provider_id = offer.provider_id, connection_id = offer.connection_id }
      folders[#folders + 1] = folder
    end
    folder.entries[#folder.entries + 1] = {
      label = offer.model_id, value = { selection = vim.deepcopy(offer), label = offer.model_id },
      current = same_model(offer, choice.current),
    }
    folder.icon, folder.cells = USABLE, { { { count(model_count(folder)) } } }
  end

  local function refresh() if view then view.refresh() end end

  -- What is left belongs to the account, so it stands beside it. `again` asks
  -- the provider even if the last report is recent.
  local function show_usage(account, again)
    local folder = account.folder
    choice.usage(account, again, function(report)
      if (folder.section or 1) ~= 1 then return end
      local now = os.time()
      local limit = usage.summary(report, nil, now)
      local cell
      if limit then
        cell = usage.meter(limit, 8)
        if #cell > 0 then cell[#cell + 1] = { " " } end
        cell[#cell + 1] = { usage.short(report, now),
          limit.level ~= "ok" and usage.LEVELS[limit.level] or nil }
      elseif report.reported then
        cell = { { "no limits", colors.MUTED } }
      else
        cell = { { account.profile_id and "not reported" or "no sign-in needed", colors.MUTED } }
      end
      -- The dot says that the account works. How much is left has its own color.
      folder.icon = USABLE
      folder.cells = { { { count(model_count(folder)) } }, cell }
      local bar = report.reported and usage.bar(report, now) or {}
      folder.bar = #bar > 0 and bar or nil
      refresh()
    end)
  end

  -- The listed model that the user means by its name or its identifier.
  local function listed(connection, name)
    local wanted, found = plain(name), nil
    for _, entry in ipairs(connection.entries) do
      if entry.value then
        if entry.value.selection.model_id == name then return entry.value end
        if plain(entry.label) == wanted or plain(entry.value.selection.model_id) == wanted then
          found = found or entry.value
        end
      end
    end
    return found
  end

  local show_reported
  -- The connection decides whether it runs a model that it does not list. The
  -- runtime remembers the ones that it does.
  local function add_model(connection, example)
    local folder = connection.folder
    local function say(message)
      if not view.valid() then return end
      folder.message = message
      refresh()
    end
    vim.ui.input({ prompt = "Model of " .. folder.label .. ", such as " .. example .. ": " }, function(name)
      name = vim.trim(name or "")
      if name == "" or not view.valid() then return end
      local present = listed(connection, name)
      if present then view.choose(present) return end
      say("Checking " .. name .. "…")
      fetch(client, connection, function(catalog, failure)
        if failure then say(name .. ": " .. failure.message) return end
        local known, added = {}, nil
        for _, entry in ipairs(connection.entries) do
          if entry.value then known[entry.value.selection.model_id] = true end
        end
        for _, model in ipairs(catalog.models) do
          if not known[model.id] then added = model end
        end
        cached[folder.id] = catalog
        folder.message = nil
        if added then
          view.choose(model_entry(keyless_selection(connection, added), added).value)
          return
        end
        show_reported(connection, catalog)
        present = listed(connection, name)
        if present then view.choose(present) return end
        say(name .. " is in the list already.")
      end, nil, name)
    end)
  end

  -- What the connection itself reports: every model, with its version. Without
  -- a report, the ones that the runtime always offers stay.
  show_reported = function(connection, catalog)
    if #catalog.models == 0 then return end
    local entries, models = {}, #catalog.models
    for _, model in ipairs(catalog.models) do
      entries[#entries + 1] = model_entry(keyless_selection(connection, model), model)
    end
    if type(catalog.example) == "string" then
      entries[#entries + 1] = { label = "Another version…",
        run = function() add_model(connection, catalog.example) end }
    end
    connection.entries = entries
    local folder = connection.folder
    if (folder.section or 1) ~= 1 then return end
    folder.entries = entries
    folder.cells[1] = { { count(models) } }
  end

  local function name_models(connection)
    fetch(client, connection, function(catalog)
      if not catalog then return end
      cached[connection.folder.id] = catalog
      show_reported(connection, catalog)
      refresh()
    end)
  end

  -- A keyless connection can sign in elsewhere, as Claude Code does. Only its
  -- provider knows. A failed check is unknown, so the models stay offered.
  local function check(connection, again)
    client:get_provider_auth_status(connection.provider_id, connection.connection_id,
      function(status)
        local readiness = type(status) == "table" and status.readiness
        if type(readiness) ~= "table" then
          show_usage(connection, again)
          return
        end
        local folder = connection.folder
        local missing = readiness.ready == false
        folder.section = missing and 2 or 1
        folder.entries = missing and {} or connection.entries
        folder.icon = missing and SIGNED_OUT or USABLE
        folder.cells = missing and { { { "󰆍 its own app" } }, { { "not ready", "DiagnosticWarn" } } }
          or { { { count(model_count(folder)) } } }
        folder.message = missing and type(readiness.message) == "string"
          and readiness.message or nil
        if type(readiness.draws_from) == "string" then
          names[folder.id] = readiness.draws_from
        end
        folder.label = connection_label(connection)
        folder.bar = nil
        refresh()
        if missing then return end
        show_usage(connection, again)
        if again then cached[folder.id] = nil end
        if not cached[folder.id] then name_models(connection) end
      end)
  end

  local load
  -- Signing in from the table continues in the folder: with its models, or with
  -- what went wrong.
  local function sign_in(account, method)
    local folder = account.folder
    choice.authenticate(method, function(_, failure)
      if not view or not view.valid() then return end
      if failure then
        folder.message = method.kind == "ApiKey" and M.explain_key(account, failure)
          or explain(folder.label, failure)
        if failure.kind == "cancelled" then refresh() else view.enter(folder.id) end
        return
      end
      load(account, true)
      if not choice.accounts then view.enter(folder.id) end
    end)
  end

  -- One keyring holds every account, so opening it helps all of them.
  local function unlock(account)
    load(account, true, function()
      for _, other in ipairs(accounts) do
        if other ~= account and other.locked then load(other, true) end
      end
    end)
  end

  local function show_problem(account, failure)
    local folder = account.folder
    local signed_out = failure.provider_code == "AuthenticationRequired"
      and failure.reason ~= "Rejected"
    account.locked = failure.reason == "Locked"
    folder.loading, folder.message = false, explain(folder.label, failure)
    folder.section, folder.icon, folder.bar = 2, signed_out and SIGNED_OUT or FAILED, nil
    -- Anything but "nobody is signed in" leaves something to sign out of.
    folder.removable = account.revoke and not signed_out
    folder.entries, folder.routes = {}, {}
    local problem = not signed_out and { { short_problem(failure), "DiagnosticWarn" } } or nil
    if account.locked then
      local function run() unlock(account) end
      folder.entries[1] = { label = "Unlock the keyring…", run = run }
      folder.routes[1] = { cells = { { { "󰌾 saved" } }, problem }, run = run }
    end
    for _, method in ipairs(account.methods) do
      local function run() sign_in(account, method) end
      folder.entries[#folder.entries + 1] = {
        label = method.kind == "ApiKey" and "Enter an API key…" or method.label .. "…", run = run,
      }
      if not account.locked then
        folder.routes[#folder.routes + 1] = {
          cells = { { { METHODS[method.kind] or method.label } }, problem },
          run = signed_out and run or nil,
        }
      end
    end
    if #folder.routes == 0 then
      folder.routes[1] = { cells = { { { "none", colors.MUTED } }, problem } }
    end
  end

  local function show(account, catalog)
    local folder = account.folder
    folder.loading, folder.message, folder.entries, folder.section = false, nil, {}, 1
    folder.routes, folder.icon, account.locked = nil, USABLE, false
    folder.removable = account.revoke
    for _, model in ipairs(catalog.models) do
      local selection = {
        provider_id = account.provider_id, connection_id = account.connection_id,
        profile_id = account.profile_id, protocol_id = model.protocol_id,
        model_id = model.id, revision = catalog.revision,
      }
      folder.entries[#folder.entries + 1] = model_entry(selection, model)
    end
    folder.cells = { { { count(model_count(folder)) } } }
    if #folder.entries == 0 then
      folder.message = folder.label .. " offers no models for this account."
    end
  end

  ---@param opened? fun() unlock the keyring first, and call this once it is open
  load = function(account, again, opened)
    local folder = account.folder
    folder.loading, folder.message, folder.entries, folder.bar = true, nil, {}, nil
    refresh()
    fetch(client, account, function(catalog, failure)
      if opened and not (failure and failure.reason == "Locked") then opened() end
      if catalog then
        cached[folder.id] = catalog
        show(account, catalog)
        show_usage(account, again)
      else
        cached[folder.id] = nil
        show_problem(account, failure)
      end
      refresh()
    end, opened ~= nil)
  end

  client:credential_capabilities(function(grants, failure)
    if failure then callback(nil, failure); return end
    client:list_providers(function(page, list_failure)
      if list_failure then callback(nil, list_failure); return end
      M.learn(page)
      for _, connection in ipairs(keyless) do
        connection.folder.label = connection_label(connection)
      end
      local methods = {}
      for _, provider in ipairs(page.providers or {}) do
        for _, connection in ipairs(provider.connections or {}) do
          methods[provider.id .. "/" .. connection.id] = connection.auth_methods or {}
        end
      end
      for _, grant in ipairs(type(grants.profiles) == "table" and grants.profiles or {}) do
        local connection = grant.provider_id .. "/" .. grant.connection_id
        local account = {
          provider_id = grant.provider_id, connection_id = grant.connection_id,
          profile_id = grant.profile_id, methods = {}, revoke = grant.revoke == true,
          folder = { id = folder_id(grant),
            label = connection_label(grant), entries = {} },
        }
        for _, method in ipairs(methods[connection] or {}) do
          account.methods[#account.methods + 1] = {
            provider_id = grant.provider_id, connection_id = grant.connection_id,
            method_id = method.id, kind = method.kind, label = method.label or method.id,
            -- The prompt reads "OpenAI API key".
            provider_name = (account.folder.label:gsub(" API$", "")),
            profile_id = method.kind == "ApiKey" and grant.profile_id or nil,
            can_import = grant.import == true,
            can_bind_environment = grant.bind_environment == true,
          }
        end
        accounts[#accounts + 1] = account
        folders[#folders + 1] = account.folder
      end
      table.sort(folders, function(a, b)
        if a.label ~= b.label then return a.label:lower() < b.label:lower() end
        return a.id < b.id
      end)

      local note = choice.project_reads_ask and "Project reads ask first" or nil
      if choice.continues then
        note = "A new provider gets this chat's history"
      end
      for _, connection in ipairs(keyless) do
        local catalog = cached[connection.folder.id]
        if catalog then show_reported(connection, catalog) end
      end
      local open
      for _, folder in ipairs(folders) do
        for _, entry in ipairs(folder.entries) do
          if entry.current then open = folder.id end
        end
      end
      for _, account in ipairs(accounts) do
        local catalog = cached[account.folder.id]
        if catalog then
          show(account, catalog)
        else
          account.folder.loading = true
        end
        if choice.current and choice.current.profile_id ~= nil
          and choice.current.profile_id == account.profile_id then
          open = account.folder.id
        end
      end
      view = tree.open({
        sections = {
          { title = "Authenticated", columns = { "Models", "Usage" } },
          { title = "Supported", columns = { "Sign in with", "" } },
        },
        title = choice.accounts and "Accounts and models"
          or choice.continues and "Change model" or "Choose a model",
        note = note, warning = choice.note, folders = folders, open = not choice.accounts and open or nil,
        adjust = "effort",
        remove = {
          label = "sign out",
          run = function(folder)
            for _, account in ipairs(accounts) do
              if account.folder == folder then
                choice.sign_out(account, folder.label, function(_, failure)
                  if failure and failure.kind == "cancelled" then return end
                  cached[folder.id] = nil
                  if view.valid() then load(account) end
                end)
              end
            end
          end,
        },
        on_choose = function(value)
          local selection, label = M.with_effort(value.selection,
            M.describe(value.selection, value.label), levels[level_key(value.selection)])
          callback(selection, nil, label, value.images)
        end,
        on_cancel = function() callback(nil, problem("cancelled", "Model selection cancelled")) end,
        on_reload = function(folder)
          for _, connection in ipairs(keyless) do
            if not folder or connection.folder == folder then check(connection, true) end
          end
          for _, account in ipairs(accounts) do
            if not folder or account.folder == folder then load(account, true) end
          end
        end,
      })
      for _, connection in ipairs(keyless) do check(connection) end
      for _, account in ipairs(accounts) do
        if account.folder.loading then load(account) else show_usage(account) end
      end
    end)
  end)
end

return M
