//! The commands Settings shows the user to copy. Kira runs none of them.

use kira_wire::clisetup::{Setup, Step};

pub(super) fn setup() -> Setup {
    let steps = [
        ("install", "brew install azure-cli"),
        ("extension", "az extension add --name azure-devops"),
        ("login", "az login"),
        (
            "loginToken",
            "az devops login --organization https://dev.azure.com/<your-org>",
        ),
        (
            "defaults",
            "az devops configure --defaults organization=https://dev.azure.com/<your-org> project=<your-project>",
        ),
        ("check", "az devops project list --top 1"),
    ];
    Setup {
        docs_url: "https://learn.microsoft.com/azure/devops/cli/".into(),
        steps: steps
            .map(|(purpose, command)| Step {
                purpose: purpose.into(),
                command: command.into(),
                os: String::new(),
            })
            .into(),
    }
}
