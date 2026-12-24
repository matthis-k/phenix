-- Load with --cmd before the installed distribution initializes; its
-- auto-connect happens before the regular +lua product assertion.
local startup_jobs = {}
local jobstart = vim.fn.jobstart
vim.fn.jobstart = function(argv, opts)
  if type(argv) == "table" and type(argv[1]) == "string" and argv[1]:match("phenix.*%-acp$") then
    table.insert(startup_jobs, { argv = vim.deepcopy(argv), cwd = opts and opts.cwd })
  end
  return jobstart(argv, opts)
end

function _G.phenix_fbp_review_product(path)
  local runtime = require("phenix_nvim.runtime")
  assert(vim.fn.exists(":Phenix") == 2, "distribution did not load :Phenix")
  assert(vim.wait(15000, function() return runtime.status().connection == "ready" end, 15),
    "preview did not auto-connect: " .. vim.inspect(runtime.status()))
  vim.fn.jobstart = jobstart
  local launcher = require("phenix_nvim.config").get().command
  assert(launcher:match("/bin/phenix%-fbp%-review%-acp$"), "distribution selected the wrong ACP launcher")
  assert(vim.deep_equal(startup_jobs, { { argv = { launcher }, cwd = vim.fn.getcwd() } }),
    "normal startup must launch only the exact preview ACP: " .. vim.inspect(startup_jobs))

  -- Startup has been validated. Start the plugin's independent cold
  -- prompt/reconnect test with no existing ACP process to reuse.
  require("phenix_nvim").disconnect()
  dofile(path)
end
