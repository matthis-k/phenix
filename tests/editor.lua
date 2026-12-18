local installed = require("phenix_nvim.config").get()
assert(installed.command == vim.env.PHENIX_AUTH_BIN, "editor and root ACP launchers differ")
assert(vim.fn.exists(":Phenix") == 2, "installed client command missing")
