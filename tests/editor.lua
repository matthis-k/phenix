local installed = require("phenix_nvim.config").get()
assert(installed.command == vim.env.PHENIX_AUTH_BIN, "editor does not use its pinned ACP launcher")
assert(vim.fn.exists(":Phenix") == 2, "installed client command missing")
