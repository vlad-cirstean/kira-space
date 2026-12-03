// Package azure is the githost provider for Azure Repos via the `az` CLI and its azure-devops extension. A
// githost.Repo is {Host: "dev.azure.com", Owner: "<org>/<project>", Name: "<repo>"}. Azure keeps no pull
// request update time, so sync orders by creation.
package azure
