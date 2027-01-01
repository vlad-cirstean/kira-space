//! The roles every CLI provider fills the same way. The agent holds `cli: Cli` and
//! `installer`, has `headless_run` and `render`, and a module `hooks` whose `host` gives its
//! [`HookHost`](crate::hooks::HookHost).

/// `own` are the `Provider` methods that differ between agents.
macro_rules! cli_roles {
    (
        $agent:ty, product: $product:expr, missing: $missing:path,
        own: { $($own:tt)* }
    ) => {
        impl $crate::provider::Provider for $agent {
            fn id(&self) -> &'static str {
                facts::ID
            }

            fn label(&self) -> &'static str {
                facts::LABEL
            }

            fn command(&self) -> &'static str {
                facts::COMMAND
            }

            fn product_label(&self) -> &'static str {
                $product
            }

            fn models(&self) -> $crate::provider::Catalog {
                facts::catalog()
            }

            fn headless(&self) -> Option<&dyn $crate::headless::Headless> {
                Some(self)
            }

            fn settings_host(&self) -> Option<&dyn $crate::provider::SettingsHost> {
                Some(self)
            }

            fn hook_host(&self) -> Option<&dyn $crate::hooks::HookHost> {
                hooks::host()
            }

            fn hook_codec(&self) -> Option<&dyn $crate::provider::HookCodec> {
                hooks::host().map(|host| host as &dyn $crate::provider::HookCodec)
            }

            fn reports_hooks(&self) -> bool {
                true
            }

            $($own)*
        }

        impl $crate::provider::Locator for $agent {
            fn locate<'a>(
                &'a self,
                cancel: &'a tokio_util::sync::CancellationToken,
                bin: &'a str,
            ) -> futures_util::future::BoxFuture<
                'a,
                Result<std::path::PathBuf, $crate::error::AgentError>,
            > {
                Box::pin(self.cli.require(cancel, bin))
            }

            fn available(&self) -> Result<(), $crate::error::AgentError> {
                self.cli.find().path.map(drop).ok_or_else($missing)
            }
        }

        impl $crate::interactive::Interactive for $agent {
            fn interactive_command(
                &self,
                spec: &$crate::interactive::InteractiveSpec,
            ) -> $crate::interactive::Launch {
                args::interactive(spec)
            }

            fn with_prompt(&self, command: &str, prompt: &str) -> String {
                args::with_prompt(command, prompt)
            }
        }

        impl $crate::sandbox::Sandboxed for $agent {
            fn sandbox_needs(
                &self,
                home: &std::path::Path,
                bin: Option<&std::path::Path>,
            ) -> $crate::sandbox::SandboxNeeds {
                sandbox::needs(home, bin)
            }

            fn sandbox_denies(
                &self,
                input: &$crate::sandbox::SandboxDenyInput,
                spellings: $crate::sandbox::Spellings<'_>,
            ) -> Vec<String> {
                $crate::sandbox::sandbox_denies(input, spellings)
            }

            fn api_hosts(
                &self,
                getenv: &dyn Fn(&str) -> Option<String>,
            ) -> $crate::sandbox::ApiHosts {
                sandbox::api_hosts(getenv)
            }
        }

        impl $crate::mcp::McpHost for $agent {
            fn mcp_config(
                &self,
                servers: &[$crate::mcp::McpServer],
            ) -> Result<Vec<u8>, $crate::error::AgentError> {
                servers::mcp_config(servers)
            }

            /// Kira's vocabulary; a provider with other names translates in its run.
            fn mcp_tool_name(&self, tool: &$crate::mcp::McpTool) -> String {
                $crate::mcp::kira_tool_name(tool)
            }

            fn tool_args(&self, policy: &$crate::mcp::ToolPolicy) -> $crate::mcp::ToolArgs {
                $crate::mcp::tool_args(policy)
            }

            fn list_command(&self) -> &dyn $crate::mcp::ListCommand {
                &servers::ListServers
            }

            fn installer(&self) -> &dyn $crate::mcp::Installer {
                &self.installer
            }
        }

        impl $crate::provider::SettingsHost for $agent {
            fn settings_schema(&self) -> &'static str {
                settings::SCHEMA
            }

            fn render_settings(
                &self,
                settings: &$crate::provider::AgentSettings,
                kind: $crate::provider::LaunchKind,
            ) -> Result<$crate::provider::NativeConfig, $crate::error::AgentError> {
                self.render(settings, kind)
            }

            fn kira_adds(&self) -> Vec<String> {
                settings::kira_adds()
            }
        }

        impl $crate::headless::Headless for $agent {
            fn run_headless<'a>(
                &'a self,
                cancel: &'a tokio_util::sync::CancellationToken,
                spec: $crate::headless::HeadlessSpec,
                handler: std::sync::Arc<dyn $crate::headless::Handler>,
            ) -> futures_util::future::BoxFuture<
                'a,
                Result<$crate::headless::HeadlessExit, $crate::error::AgentError>,
            > {
                Box::pin(self.headless_run(cancel, spec, handler))
            }

            fn scrub_env(&self, environ: kira_process::run::Env) -> kira_process::run::Env {
                env::scrub(environ)
            }

            fn resume_lost(&self, line: &str) -> bool {
                stream::resume_lost(line)
            }
        }
    };
}

pub(crate) use cli_roles;
