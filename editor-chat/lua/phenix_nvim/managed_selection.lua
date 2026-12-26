-- Accounts and their models for managed conversations. Each account or keyless
-- connection is a folder, in which the user signs in and out and chooses one
-- exact model. The editor stores no credentials and grants no model.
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
  if err.reason == "CredentialStore" then
    return "The saved sign-in cannot be read. Unlock your keyring, then " .. retry .. "."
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
local function fetch(client, account, callback)
  local models, revision, cursors = {}, nil, {}
  local function page(cursor)
    client:get_provider_models(account.provider_id, account.connection_id, {
      profile_id = account.profile_id, cursor = cursor, limit = 256,
    }, function(value, failure)
      if failure then callback(nil, failure); return end
      if type(value) ~= "table" or value.profile_id ~= account.profile_id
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
        callback({ models = models, revision = revision }, nil)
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

---Find a model chosen earlier in what the runtime offers now.
---@param anonymous? table[] keyless offers from the runtime
---@param wanted table its earlier selection
---@param callback fun(selection: table?) nil if the account cannot use it now
function M.renew(client, anonymous, wanted, callback)
  for _, offer in ipairs(anonymous or {}) do
    if same_model(offer, wanted) then callback(vim.deepcopy(offer)); return end
  end
  if type(wanted.profile_id) ~= "string" then callback(nil); return end
  local cached = catalogs[client] or {}
  catalogs[client] = cached
  local function find(catalog)
    for _, model in ipairs(catalog and catalog.models or {}) do
      if model.id == wanted.model_id and model.protocol_id == wanted.protocol_id then
        return vim.tbl_extend("force", wanted, { revision = catalog.revision })
      end
    end
  end
  local id = folder_id(wanted)
  if cached[id] then callback(find(cached[id])); return end
  fetch(client, wanted, function(catalog)
    cached[id] = catalog
    callback(find(catalog))
  end)
end

-- People write "ChatGPT/gpt6.3-sol" for what is listed as "ChatGPT plan / GPT-6.3 Sol".
local function plain(text)
  return (text:lower():gsub("[^%w]", ""))
end

---Find a model by the names that the list shows, or by identifiers.
---@param anonymous? table[] keyless offers from the runtime
---@param name string such as "ChatGPT/gpt6.3-sol"
---@param callback fun(found: { selection: table, label: string, images?: boolean }[], close: string[])
function M.find(client, anonymous, name, callback)
  local provider, model = name:match("^([^/]*)/(.*)$")
  if provider == nil then provider, model = "", name end
  provider, model = plain(provider), plain(model)
  local cached = catalogs[client] or {}
  catalogs[client] = cached
  local found, close = {}, {}
  local function fits(connection)
    for _, own in ipairs({ connection_label(connection), connection.provider_id, connection.connection_id }) do
      if vim.startswith(plain(own), provider) then return true end
    end
    return false
  end
  local function consider(selection, label, images)
    local names = { plain(selection.model_id), plain(label) }
    local full = M.describe(selection, label)
    if vim.list_contains(names, model) then
      found[#found + 1] = { selection = selection, label = full, images = images }
    elseif model ~= "" and (names[1]:find(model, 1, true) or names[2]:find(model, 1, true)
      or vim.startswith(names[1], model:sub(1, 4))) then
      close[#close + 1] = full
    end
  end
  client:credential_capabilities(function(grants)
    client:list_providers(function(page)
      M.learn(page)
      for _, offer in ipairs(anonymous or {}) do
        if fits(offer) then consider(vim.deepcopy(offer), offer.model_id) end
      end
      local accounts = type(grants) == "table" and type(grants.profiles) == "table" and grants.profiles or {}
      accounts = vim.tbl_filter(fits, accounts)
      local left = #accounts
      if left == 0 then callback(found, close); return end
      for _, account in ipairs(accounts) do
        local id = folder_id(account)
        local function use(catalog)
          cached[id] = catalog
          for _, item in ipairs(catalog and catalog.models or {}) do
            local images
            if type(item.images) == "boolean" then images = item.images end
            consider({ provider_id = account.provider_id, connection_id = account.connection_id,
              profile_id = account.profile_id, protocol_id = item.protocol_id, model_id = item.id,
              revision = catalog.revision }, item.label or item.id, images)
          end
          left = left - 1
          if left == 0 then callback(found, close) end
        end
        if cached[id] then use(cached[id]) else fetch(client, account, use) end
      end
    end)
  end)
end

local function count(entries)
  return #entries == 1 and "1 model" or #entries .. " models"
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
    folder.detail = count(folder.entries)
  end

  local function refresh() if view then view.refresh() end end

  -- What is left belongs to the account, so it stands beside it. `again` asks
  -- the provider even if the last report is recent.
  local function show_usage(account, again)
    local folder = account.folder
    choice.usage(account, again, function(report)
      if (folder.section or 1) ~= 1 then return end
      local now = os.time()
      local short = usage.short(report, now)
      folder.detail = count(folder.entries) .. (short and " · " .. short or "")
      folder.notes = report.reported and #report.windows > 0
        and usage.lines(report, folder.label .. " / ", now) or nil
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
        folder.detail = missing and "not ready" or count(folder.entries)
        folder.message = missing and type(readiness.message) == "string"
          and readiness.message or nil
        if type(readiness.draws_from) == "string" then
          names[folder.id] = readiness.draws_from
        end
        folder.label = connection_label(connection)
        folder.notes = nil
        refresh()
        if not missing then show_usage(connection, again) end
      end)
  end

  local load
  local function sign_in_entries(account)
    local entries = {}
    for _, method in ipairs(account.methods) do
      entries[#entries + 1] = {
        label = method.kind == "ApiKey" and "Enter an API key…" or method.label .. "…",
        run = function()
          choice.authenticate(method, function(_, failure)
            if not view or not view.valid() then return end
            if failure then
              account.folder.message = method.kind == "ApiKey"
                and M.explain_key(account, failure) or explain(account.folder.label, failure)
              refresh()
            else
              load(account, true)
            end
          end)
        end,
      }
    end
    return entries
  end

  local function show(account, catalog)
    local folder = account.folder
    folder.loading, folder.message, folder.entries, folder.section = false, nil, {}, 1
    folder.removable = account.revoke
    for _, model in ipairs(catalog.models) do
      local selection = {
        provider_id = account.provider_id, connection_id = account.connection_id,
        profile_id = account.profile_id, protocol_id = model.protocol_id,
        model_id = model.id, revision = catalog.revision,
      }
      local label = model.label or model.id
      local images
      if type(model.images) == "boolean" then images = model.images end
      folder.entries[#folder.entries + 1] = {
        label = label, detail = label ~= model.id and model.id or nil,
        value = { selection = selection, label = label, images = images },
        current = same_model(selection, choice.current),
      }
    end
    folder.detail = count(folder.entries)
    if #folder.entries == 0 then
      folder.message = folder.label .. " offers no models for this account."
    end
  end

  load = function(account, again)
    local folder = account.folder
    folder.loading, folder.message, folder.entries, folder.notes = true, nil, {}, nil
    refresh()
    fetch(client, account, function(catalog, failure)
      if catalog then
        cached[folder.id] = catalog
        show(account, catalog)
        show_usage(account, again)
      else
        cached[folder.id] = nil
        folder.loading, folder.message = false, explain(folder.label, failure)
        folder.section = 2
        -- Anything but "nobody is signed in" leaves something to sign out of.
        folder.removable = account.revoke and (failure.provider_code ~= "AuthenticationRequired"
          or failure.reason == "Rejected")
        folder.detail = failure.provider_code ~= "AuthenticationRequired" and "not available"
          or failure.reason == "Rejected" and "sign-in rejected" or "not signed in"
        folder.entries = sign_in_entries(account)
      end
      refresh()
    end)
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
        note = "This chat continues. A new provider gets its history."
      end
      note = choice.note or note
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
        sections = { "Ready to use", "Sign in to use" },
        title = choice.accounts and "Accounts and models"
          or choice.continues and "Change model" or "Choose a model",
        note = note, folders = folders, open = not choice.accounts and open or nil,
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
          callback(value.selection, nil, M.describe(value.selection, value.label), value.images)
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
